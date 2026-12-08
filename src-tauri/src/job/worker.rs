use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

use crate::job::HandlerRegistry;
use crate::job::repository::JobRepository;
use crate::job::service::JobService;
use crate::resource::detector::ResourceSnapshot;

/// Background job worker.
///
/// Polls the database for queued jobs, claims them atomically, dispatches
/// to registered handlers, and observes cancellation tokens.
pub struct JobWorker {
    pool: crate::DbPool,
    handler_registry: Arc<Mutex<HandlerRegistry>>,
    resource_limits: crate::resource::limits::ResourceLimits,
    resource_snapshot: ResourceSnapshot,
    running_gpu_tasks: Arc<Mutex<usize>>,
    running_cpu_tasks: Arc<Mutex<usize>>,
    active_tokens: Arc<Mutex<HashMap<String, CancellationToken>>>,
}

impl JobWorker {
    pub fn new(
        pool: crate::DbPool,
        handler_registry: Arc<Mutex<HandlerRegistry>>,
        resource_limits: crate::resource::limits::ResourceLimits,
        resource_snapshot: ResourceSnapshot,
        active_tokens: Arc<Mutex<HashMap<String, CancellationToken>>>,
    ) -> Self {
        Self {
            pool,
            handler_registry,
            resource_limits,
            resource_snapshot,
            running_gpu_tasks: Arc::new(Mutex::new(0)),
            running_cpu_tasks: Arc::new(Mutex::new(0)),
            active_tokens,
        }
    }

    /// Start the worker loop.
    ///
    /// First recovers any running jobs from a previous run by
    /// transitioning them back to queued.
    /// Then polls for queued jobs and dispatches them to handlers.
    pub async fn run(self) -> Result<(), sqlx::Error> {
        self.recover().await?;

        loop {
            // Check for queued jobs
            let repo = JobRepository::new(self.pool.clone());
            let queued_count = repo.count_queued().await.unwrap_or(0);

            if queued_count == 0 {
                tokio::time::sleep(Duration::from_secs(2)).await;
                continue;
            }

            // Claim the next job atomically
            let job = match repo.claim_next().await {
                Ok(Some(job)) => job,
                Ok(None) => {
                    // Another worker claimed it; continue polling
                    tokio::time::sleep(Duration::from_millis(500)).await;
                    continue;
                }
                Err(e) => {
                    tracing::error!("Failed to claim job: {e}");
                    tokio::time::sleep(Duration::from_secs(2)).await;
                    continue;
                }
            };

            // Check resource limits before dispatching
            let job_type = job.job_type.clone();
            let requires_gpu = self.job_requires_gpu(&job_type);

            let can_dispatch = self.can_dispatch(requires_gpu).await;

            if !can_dispatch {
                // Put the job back to queued
                sqlx::query(
                    r#"UPDATE jobs SET status = 'queued', started_at = NULL, updated_at = ?1 WHERE id = ?2 AND status = 'running'"#,
                )
                .bind(chrono::Utc::now().to_rfc3339())
                .bind(&job.id)
                .execute(&self.pool)
                .await
                .ok();

                tokio::time::sleep(Duration::from_secs(2)).await;
                continue;
            }

            // Increment the appropriate counter
            if requires_gpu {
                let mut gpu_tasks = self.running_gpu_tasks.lock().await;
                *gpu_tasks += 1;
            } else {
                let mut cpu_tasks = self.running_cpu_tasks.lock().await;
                *cpu_tasks += 1;
            }

            // Clone handles for the spawned task
            let handler_registry = self.handler_registry.clone();
            let pool = self.pool.clone();
            let active_tokens = self.active_tokens.clone();
            let running_gpu_tasks = self.running_gpu_tasks.clone();
            let running_cpu_tasks = self.running_cpu_tasks.clone();
            let requires_gpu_flag = requires_gpu;
            let job_id = job.id.clone();
            let job_type_clone = job_type.clone();

            tokio::spawn(async move {
                let result = JobWorker::run_job(handler_registry, pool, job, active_tokens).await;

                // Decrement the appropriate counter
                if requires_gpu_flag {
                    let mut gpu_tasks = running_gpu_tasks.lock().await;
                    *gpu_tasks = gpu_tasks.saturating_sub(1);
                } else {
                    let mut cpu_tasks = running_cpu_tasks.lock().await;
                    *cpu_tasks = cpu_tasks.saturating_sub(1);
                }

                // Log the result
                match result {
                    Ok(()) => {
                        tracing::info!(
                            "Job {} ({}) completed successfully",
                            job_id,
                            job_type_clone
                        );
                    }
                    Err(e) => {
                        tracing::error!("Job {} ({}) failed: {}", job_id, job_type_clone, e);
                    }
                }
            });
        }
    }

    /// Recover jobs that were running when the application crashed.
    /// Transitions them back to `queued` so they can be retried.
    async fn recover(&self) -> Result<(), sqlx::Error> {
        let repo = JobRepository::new(self.pool.clone());
        let running_count = repo.count_running().await.unwrap_or(0);

        if running_count == 0 {
            return Ok(());
        }

        tracing::info!(
            "Recovering {} running jobs from previous run",
            running_count
        );

        sqlx::query(
            r#"
            UPDATE jobs
            SET status = 'queued', started_at = NULL, updated_at = ?1
            WHERE status = 'running'
            "#,
        )
        .bind(chrono::Utc::now().to_rfc3339())
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    /// Run a single job through its handler.
    async fn run_job(
        handler_registry: Arc<Mutex<HandlerRegistry>>,
        pool: crate::DbPool,
        job: crate::job::models::Job,
        active_tokens: Arc<Mutex<HashMap<String, CancellationToken>>>,
    ) -> Result<(), String> {
        let job_id = job.id.clone();
        let job_type = job.job_type.clone();

        // Get the handler (release the registry lock before running).
        let handler = {
            let registry = handler_registry.lock().await;
            registry.get(&job_type).cloned()
        };

        let Some(handler) = handler else {
            // No handler registered for this job type — mark it failed.
            let service = JobService::new(pool);
            service
                .fail(&job_id, "no_handler", "no handler registered for job type")
                .await?;
            return Ok(());
        };

        // Create a cancellation token for this job
        let token = CancellationToken::new();
        let token_clone = token.clone();

        // Store the token so cancel_job can cancel it
        {
            let mut tokens = active_tokens.lock().await;
            tokens.insert(job_id.clone(), token);
        }

        // Update job status to running (already done by claim_next)
        // but update the started_at timestamp
        {
            let repo = JobRepository::new(pool.clone());
            let _ = repo.update(&job).await;
        }

        // Run the handler
        let result = handler.run(&job, token_clone).await;

        // Remove the token from the map
        {
            let mut tokens = active_tokens.lock().await;
            tokens.remove(&job_id);
        }

        // Update job based on result
        let service = JobService::new(pool);
        match result {
            Ok(result) => {
                service.complete(&job_id, result.payload).await?;
            }
            Err(e) => {
                if e.code == "cancelled" {
                    // Handler observed cancellation — transition running → cancelled.
                    let _ = service.mark_cancelled(&job_id).await;
                } else {
                    service.fail(&job_id, &e.code, &e.message).await?;
                }
            }
        }

        Ok(())
    }

    /// Check if a job type requires GPU resources.
    fn job_requires_gpu(&self, job_type: &str) -> bool {
        matches!(
            job_type,
            "transcription" | "diarization" | "detection" | "rendering"
        )
    }

    /// Check if a job can be dispatched given current resource usage.
    async fn can_dispatch(&self, requires_gpu: bool) -> bool {
        if requires_gpu {
            let gpu_tasks = self.running_gpu_tasks.lock().await;
            *gpu_tasks < self.resource_limits.max_concurrent_gpu_tasks
                && self
                    .resource_limits
                    .can_schedule_gpu(&self.resource_snapshot)
        } else {
            let cpu_tasks = self.running_cpu_tasks.lock().await;
            *cpu_tasks < self.resource_limits.max_concurrent_cpu_tasks
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::job::handler::test_handlers::{FailingHandler, SlowHandler, TestHandler};
    use crate::job::models::{JobInput, JobType};

    async fn test_pool() -> crate::DbPool {
        let tmp = std::env::temp_dir().join(format!("clipper_worker_{}.db", uuid::Uuid::new_v4()));
        crate::db::init_database(&tmp).await.expect("init database")
    }

    fn make_registry() -> Arc<Mutex<HandlerRegistry>> {
        let mut reg = HandlerRegistry::new();
        reg.register(Arc::new(TestHandler));
        reg.register(Arc::new(SlowHandler));
        reg.register(Arc::new(FailingHandler));
        Arc::new(Mutex::new(reg))
    }

    fn job_input(project_id: &str, job_type: &str) -> JobInput {
        JobInput {
            project_id: project_id.to_string(),
            job_type: JobType::Other(job_type.to_string()),
            max_retries: 2,
            resource_requirements: None,
            payload: None,
        }
    }

    fn resource_snapshot() -> ResourceSnapshot {
        ResourceSnapshot::default()
    }

    async fn create_test_project(pool: &crate::DbPool) -> String {
        let id = uuid::Uuid::new_v4().to_string();
        let now = chrono::Utc::now().to_rfc3339();
        sqlx::query(
            "INSERT INTO projects (id, name, description, created_at, updated_at, rights_confirmed) VALUES (?1, ?2, NULL, ?3, ?4, 0)",
        )
        .bind(&id)
        .bind("Test Project")
        .bind(&now)
        .bind(&now)
        .execute(pool)
        .await
        .expect("insert project");
        id
    }

    #[tokio::test]
    async fn test_worker_dispatches_to_handler() {
        let pool = test_pool().await;
        let pid = create_test_project(&pool).await;
        let service = JobService::new(pool.clone());
        let registry = make_registry();
        let job = service.create(job_input(&pid, "test")).await.unwrap();

        // Claim the job atomically (simulating the worker loop).
        let repo = JobRepository::new(pool.clone());
        let claimed = repo.claim_next().await.unwrap().unwrap();
        assert_eq!(claimed.id, job.id);

        // Run it through the dispatch path.
        let tokens = Arc::new(Mutex::new(HashMap::new()));
        JobWorker::run_job(registry, pool.clone(), claimed, tokens)
            .await
            .unwrap();

        let finished = service.get(&job.id).await.unwrap().unwrap();
        assert_eq!(finished.status, "completed");
        assert_eq!(finished.progress, 100);
    }

    #[tokio::test]
    async fn test_worker_no_handler_marks_failed() {
        let pool = test_pool().await;
        let pid = create_test_project(&pool).await;
        let service = JobService::new(pool.clone());
        let registry = make_registry();
        // "transcription" has no registered handler in Phase 3.
        let job = service
            .create(job_input(&pid, "transcription"))
            .await
            .unwrap();

        let repo = JobRepository::new(pool.clone());
        let claimed = repo.claim_next().await.unwrap().unwrap();
        assert_eq!(claimed.id, job.id);

        let tokens = Arc::new(Mutex::new(HashMap::new()));
        JobWorker::run_job(registry, pool.clone(), claimed, tokens)
            .await
            .unwrap();

        let finished = service.get(&job.id).await.unwrap().unwrap();
        assert_eq!(finished.status, "failed");
        assert!(
            finished
                .error
                .as_deref()
                .unwrap_or("")
                .contains("no handler registered")
        );
    }

    #[tokio::test]
    async fn test_worker_observes_cancellation() {
        let pool = test_pool().await;
        let pid = create_test_project(&pool).await;
        let service = JobService::new(pool.clone());
        let registry = make_registry();
        let job = service.create(job_input(&pid, "slow")).await.unwrap();
        let _job = job; // asserted indirectly via final status below

        let repo = JobRepository::new(pool.clone());
        let claimed = repo.claim_next().await.unwrap().unwrap();

        // Build the worker to drive cancellation through its token map.
        let tokens: Arc<Mutex<HashMap<String, CancellationToken>>> =
            Arc::new(Mutex::new(HashMap::new()));

        let registry_c = registry.clone();
        let pool_c = pool.clone();
        let tokens_c = tokens.clone();
        let job_id = claimed.id.clone();

        let handle =
            tokio::spawn(
                async move { JobWorker::run_job(registry_c, pool_c, claimed, tokens_c).await },
            );

        // Give the handler time to start, then request cancellation.
        tokio::time::sleep(Duration::from_millis(120)).await;
        {
            let map = tokens.lock().await;
            if let Some(token) = map.get(&job_id) {
                token.cancel();
            }
        }

        let _ = handle.await;

        let finished = service.get(&job_id).await.unwrap().unwrap();
        assert_eq!(finished.status, "cancelled");
        assert_eq!(finished.cancellation_requested, 1);
    }

    #[tokio::test]
    async fn test_worker_failing_handler_marks_failed() {
        let pool = test_pool().await;
        let pid = create_test_project(&pool).await;
        let service = JobService::new(pool.clone());
        let registry = make_registry();
        let job = service.create(job_input(&pid, "failing")).await.unwrap();

        let repo = JobRepository::new(pool.clone());
        let claimed = repo.claim_next().await.unwrap().unwrap();

        let tokens = Arc::new(Mutex::new(HashMap::new()));
        JobWorker::run_job(registry, pool.clone(), claimed, tokens)
            .await
            .unwrap();

        let finished = service.get(&job.id).await.unwrap().unwrap();
        assert_eq!(finished.status, "failed");
        assert!(
            finished
                .error
                .as_deref()
                .unwrap_or("")
                .contains("test_error")
        );
    }

    #[tokio::test]
    async fn test_claim_next_is_atomic() {
        let pool = test_pool().await;
        let pid = create_test_project(&pool).await;
        let service = JobService::new(pool.clone());
        let repo = JobRepository::new(pool.clone());

        let a = service.create(job_input(&pid, "test")).await.unwrap();
        let b = service.create(job_input(&pid, "test")).await.unwrap();

        let first = repo.claim_next().await.unwrap().unwrap();
        let second = repo.claim_next().await.unwrap().unwrap();

        // Two distinct jobs claimed â€” no double-claim of the same job.
        assert_ne!(first.id, second.id);
        assert!(first.id == a.id || first.id == b.id);
        assert!(second.id == a.id || second.id == b.id);
        // Both are now running.
        assert_eq!(first.status, "running");
        assert_eq!(second.status, "running");
    }

    #[tokio::test]
    async fn test_recovery_requeues_running_jobs() {
        let pool = test_pool().await;
        let pid = create_test_project(&pool).await;
        let service = JobService::new(pool.clone());
        let job = service.create(job_input(&pid, "test")).await.unwrap();

        // Simulate an interrupted job stuck in running state.
        sqlx::query("UPDATE jobs SET status = 'running', started_at = ?1 WHERE id = ?2")
            .bind(chrono::Utc::now().to_rfc3339())
            .bind(&job.id)
            .execute(&pool)
            .await
            .unwrap();

        let worker = JobWorker::new(
            pool.clone(),
            make_registry(),
            crate::resource::limits::ResourceLimits::default(),
            resource_snapshot(),
            Arc::new(Mutex::new(HashMap::new())),
        );
        worker.recover().await.unwrap();

        let fetched = service.get(&job.id).await.unwrap().unwrap();
        assert_eq!(fetched.status, "queued");
    }

    #[test]
    fn test_worker_skips_running_jobs_when_limit_reached() {
        // Verifies the scheduler gate: at max GPU concurrency the worker
        // must not dispatch another GPU job.
        let limits = crate::resource::limits::ResourceLimits {
            max_concurrent_gpu_tasks: 1,
            ..Default::default()
        };
        let mut snapshot = resource_snapshot();
        snapshot.gpu = Some(crate::resource::detector::GpuInfo {
            name: "RTX 4050".to_string(),
            vram_total_mb: 6144,
            vram_used_mb: 1000,
        });

        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            let pool = test_pool().await;
            let worker = JobWorker::new(
                pool,
                make_registry(),
                limits,
                snapshot,
                Arc::new(Mutex::new(HashMap::new())),
            );
            // 1 running GPU task â†’ cannot dispatch another GPU job.
            *worker.running_gpu_tasks.lock().await = 1;
            assert!(!worker.can_dispatch(true).await);
            // CPU tasks are independent of GPU limit.
            assert!(worker.can_dispatch(false).await);
        });
    }
}
