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
    lease_pool: ResourcePool,
    active_tokens: Arc<Mutex<HashMap<String, CancellationToken>>>,
}

impl JobWorker {
    pub fn new(
        pool: crate::DbPool,
        handler_registry: Arc<Mutex<HandlerRegistry>>,
        resource_limits: crate::resource::limits::ResourceLimits,
        resource_snapshot: ResourceSnapshot,
        lease_pool: ResourcePool,
        active_tokens: Arc<Mutex<HashMap<String, CancellationToken>>>,
    ) -> Self {
        Self {
            pool,
            handler_registry,
            resource_limits,
            resource_snapshot,
            lease_pool,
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

            // Reserve resources atomically before dispatching
            let lease = if requires_gpu {
                match self.lease_pool.reserve_gpu() {
                    Ok(lease) => lease,
                    Err(_) => {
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
                }
            } else {
                match self.lease_pool.reserve_cpu() {
                    Ok(lease) => lease,
                    Err(_) => {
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
                }
            };

            // Clone handles for the spawned task
            let handler_registry = self.handler_registry.clone();
            let pool = self.pool.clone();
            let active_tokens = self.active_tokens.clone();
            let job_id = job.id.clone();
            let job_type_clone = job_type.clone();
            let lease = lease.clone();

            tokio::spawn(async move {
                let result =
                    JobWorker::run_job(handler_registry, pool, job, active_tokens, lease).await;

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
        lease: ResourceLease,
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
        let result = handler.run(&job, token_clone, lease.clone()).await;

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
}

/// Mode of a resource reservation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReservationMode {
    Gpu,
    Cpu,
}

impl std::fmt::Display for ReservationMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReservationMode::Gpu => write!(f, "gpu"),
            ReservationMode::Cpu => write!(f, "cpu"),
        }
    }
}

/// Guard that owns a resource reservation. Dropping the guard releases the
/// reservation back to the pool. No hardcoded panics — underflow conditions
/// are returned as errors from [`release`] and ignored during drop.
#[derive(Debug)]
pub struct LeaseGuard {
    pub pool: Arc<std::sync::Mutex<ResourcePoolInner>>,
    pub reservation_id: u64,
    pub released: std::sync::atomic::AtomicBool,
}

impl LeaseGuard {
    /// Release this reservation explicitly. Returns Ok if the reservation was
    /// found and released, Err if it was already released, not found, or if
    /// the counter underflows (an accounting inconsistency).
    ///
    /// On error the pool accounting state is left unchanged — counter
    /// validity is checked before the reservation is removed.
    pub fn release(&self) -> Result<(), String> {
        if self.released.load(std::sync::atomic::Ordering::SeqCst) {
            return Err("lease already released".to_string());
        }
        let mut inner = self.pool.lock().unwrap_or_else(|e| e.into_inner());
        let mode = match inner.reservations.get(&self.reservation_id) {
            Some(mode) => *mode,
            None => return Err(format!("reservation {} not found", self.reservation_id)),
        };
        // Validate counter validity BEFORE mutating any state.
        match mode {
            ReservationMode::Gpu => {
                if inner.gpu_tasks == 0 {
                    return Err(format!(
                        "GPU counter underflow for reservation {}",
                        self.reservation_id
                    ));
                }
            }
            ReservationMode::Cpu => {
                if inner.cpu_tasks == 0 {
                    return Err(format!(
                        "CPU counter underflow for reservation {}",
                        self.reservation_id
                    ));
                }
            }
        }
        // Now mutate: mark released, remove reservation, decrement counter.
        self.released
            .store(true, std::sync::atomic::Ordering::SeqCst);
        inner.reservations.remove(&self.reservation_id);
        match mode {
            ReservationMode::Gpu => {
                inner.gpu_tasks -= 1;
            }
            ReservationMode::Cpu => {
                inner.cpu_tasks -= 1;
            }
        }
        Ok(())
    }

    /// Transfer this reservation from GPU to CPU mode.
    ///
    /// Returns an error if the lease is released, the reservation is missing
    /// or not GPU-mode, CPU capacity is full, or the GPU counter underflows.
    pub fn transfer_gpu_to_cpu(&self) -> Result<(), String> {
        if self.released.load(std::sync::atomic::Ordering::SeqCst) {
            return Err("lease already released".to_string());
        }
        let mut inner = self.pool.lock().unwrap_or_else(|e| e.into_inner());
        let mode = match inner.reservations.get(&self.reservation_id) {
            Some(mode) => *mode,
            None => return Err(format!("reservation {} not found", self.reservation_id)),
        };
        if mode != ReservationMode::Gpu {
            return Err(format!("reservation {} is not GPU", self.reservation_id));
        }
        if inner.cpu_tasks >= inner.max_cpu {
            return Err(format!(
                "CPU capacity full: {} of {}",
                inner.cpu_tasks, inner.max_cpu
            ));
        }
        inner.cpu_tasks += 1;
        inner.gpu_tasks = inner.gpu_tasks.checked_sub(1).ok_or_else(|| {
            format!(
                "GPU counter underflow during GPU->CPU transfer for reservation {}",
                self.reservation_id
            )
        })?;
        inner
            .reservations
            .insert(self.reservation_id, ReservationMode::Cpu);
        Ok(())
    }

    /// Returns the current reservation mode.
    pub fn mode(&self) -> ReservationMode {
        let inner = self.pool.lock().unwrap_or_else(|e| e.into_inner());
        inner
            .reservations
            .get(&self.reservation_id)
            .copied()
            .unwrap_or(ReservationMode::Cpu)
    }
}

impl Drop for LeaseGuard {
    fn drop(&mut self) {
        // Best-effort release; never panic during drop. Accounting
        // inconsistencies are silently ignored here since we cannot report
        // errors from a destructor.
        let _ = self.release();
    }
}

/// ResourcePool tracks GPU/CPU reservations across the application.
/// It is shared between JobWorker (dispatcher) and JobHandlers (executors).
#[derive(Debug)]
pub struct ResourcePoolInner {
    pub gpu_tasks: usize,
    pub cpu_tasks: usize,
    pub max_gpu: usize,
    pub max_cpu: usize,
    pub reservations: HashMap<u64, ReservationMode>,
    pub next_reservation_id: u64,
}

pub struct ResourcePool {
    inner: Arc<std::sync::Mutex<ResourcePoolInner>>,
}

impl Clone for ResourcePool {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl ResourcePool {
    pub fn new(max_gpu: usize, max_cpu: usize) -> Self {
        Self {
            inner: Arc::new(std::sync::Mutex::new(ResourcePoolInner {
                gpu_tasks: 0,
                cpu_tasks: 0,
                max_gpu,
                max_cpu,
                reservations: HashMap::new(),
                next_reservation_id: 0,
            })),
        }
    }

    pub fn reserve_gpu(&self) -> Result<ResourceLease, String> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if inner.gpu_tasks >= inner.max_gpu {
            return Err(format!(
                "GPU capacity full: {} of {}",
                inner.gpu_tasks, inner.max_gpu
            ));
        }
        let id = inner.next_reservation_id;
        inner.next_reservation_id = id
            .checked_add(1)
            .ok_or_else(|| "Reservation ID overflow".to_string())?;
        inner.gpu_tasks += 1;
        inner.reservations.insert(id, ReservationMode::Gpu);
        Ok(ResourceLease {
            inner: Arc::new(LeaseGuard {
                pool: Arc::clone(&self.inner),
                reservation_id: id,
                released: std::sync::atomic::AtomicBool::new(false),
            }),
        })
    }

    pub fn reserve_cpu(&self) -> Result<ResourceLease, String> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if inner.cpu_tasks >= inner.max_cpu {
            return Err(format!(
                "CPU capacity full: {} of {}",
                inner.cpu_tasks, inner.max_cpu
            ));
        }
        let id = inner
            .next_reservation_id
            .checked_add(1)
            .ok_or_else(|| "Reservation ID overflow".to_string())?;
        inner.next_reservation_id = id;
        inner.cpu_tasks += 1;
        inner.reservations.insert(id, ReservationMode::Cpu);
        Ok(ResourceLease {
            inner: Arc::new(LeaseGuard {
                pool: Arc::clone(&self.inner),
                reservation_id: id,
                released: std::sync::atomic::AtomicBool::new(false),
            }),
        })
    }

    pub fn transfer_gpu_to_cpu(&self, reservation_id: u64) -> Result<(), String> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mode = match inner.reservations.get(&reservation_id) {
            Some(mode) => *mode,
            None => return Err(format!("Reservation {} not found", reservation_id)),
        };
        if mode != ReservationMode::Gpu {
            return Err(format!("Reservation {} is not GPU", reservation_id));
        }
        if inner.cpu_tasks >= inner.max_cpu {
            return Err(format!(
                "CPU capacity full: {} of {}",
                inner.cpu_tasks, inner.max_cpu
            ));
        }
        inner.cpu_tasks += 1;
        inner.gpu_tasks = inner
            .gpu_tasks
            .checked_sub(1)
            .ok_or_else(|| format!("GPU counter underflow for reservation {}", reservation_id))?;
        inner
            .reservations
            .insert(reservation_id, ReservationMode::Cpu);
        Ok(())
    }
}

/// A handle to a reserved resource (GPU or CPU slot).
#[derive(Debug, Clone)]
pub struct ResourceLease {
    inner: Arc<LeaseGuard>,
}

impl ResourceLease {
    pub fn transfer_gpu_to_cpu(&self) -> Result<(), String> {
        self.inner.transfer_gpu_to_cpu()
    }

    /// Returns the current reservation mode.
    pub fn mode(&self) -> ReservationMode {
        self.inner.mode()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::job::handler::test_handlers::{FailingHandler, SlowHandler, TestHandler};
    use crate::job::models::{JobInput, JobType};
    use crate::transcription::worker::TranscriptionWorker;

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
        let lease_pool = ResourcePool::new(0, 1);
        let lease = lease_pool.reserve_cpu().unwrap();
        JobWorker::run_job(registry, pool.clone(), claimed, tokens, lease)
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
        let lease_pool = ResourcePool::new(0, 1);
        let lease = lease_pool.reserve_cpu().unwrap();
        JobWorker::run_job(registry, pool.clone(), claimed, tokens, lease)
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

        let handle = tokio::spawn(async move {
            let lease_pool = ResourcePool::new(0, 1);
            let lease = lease_pool.reserve_cpu().unwrap();
            JobWorker::run_job(registry_c, pool_c, claimed, tokens_c, lease).await
        });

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
        let lease_pool = ResourcePool::new(0, 1);
        let lease = lease_pool.reserve_cpu().unwrap();
        JobWorker::run_job(registry, pool.clone(), claimed, tokens, lease)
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
            ResourcePool::new(0, 1),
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
        let pool = ResourcePool::new(1, 1);
        // Reserve the only GPU slot and hold it.
        let _held = pool.reserve_gpu().unwrap();
        // Cannot reserve another GPU slot.
        assert!(pool.reserve_gpu().is_err());
        // CPU slot is independent.
        assert!(pool.reserve_cpu().is_ok());
    }

    /// Check if a usable Python interpreter is available on PATH.
    fn python_available() -> bool {
        for cmd in ["python3", "python"] {
            if let Ok(output) = std::process::Command::new(cmd).arg("--version").output() {
                let stdout = String::from_utf8_lossy(&output.stdout);
                let stderr = String::from_utf8_lossy(&output.stderr);
                if output.status.success()
                    && (stdout.starts_with("Python ") || stderr.starts_with("Python "))
                {
                    return true;
                }
            }
        }
        false
    }

    #[tokio::test]
    async fn test_worker_spawn_and_close() {
        if !python_available() {
            eprintln!("skipping test_worker_spawn_and_close: python3/python not found on PATH");
            return;
        }
        let mut worker = TranscriptionWorker::spawn()
            .await
            .expect("worker should spawn");
        worker.close().await.expect("worker should close cleanly");
    }

    #[tokio::test]
    async fn test_worker_spawn_and_terminate() {
        if !python_available() {
            eprintln!("skipping test_worker_spawn_and_terminate: python3/python not found on PATH");
            return;
        }
        let mut worker = TranscriptionWorker::spawn()
            .await
            .expect("worker should spawn");
        worker
            .terminate_and_wait()
            .await
            .expect("worker should terminate cleanly");
    }

    #[tokio::test]
    async fn test_worker_transcribe_returns_unknown_request() {
        if !python_available() {
            eprintln!(
                "skipping test_worker_transcribe_returns_unknown_request: python3/python not found on PATH"
            );
            return;
        }
        use crate::transcription::ipc::*;
        let mut worker = TranscriptionWorker::spawn()
            .await
            .expect("worker should spawn");

        let response = worker
            .send_transcribe_request_with_progress(
                IpcRequest::Transcribe(TranscribeRequest {
                    job_id: "test-job".to_string(),
                    audio_path: "/tmp/nonexistent.wav".to_string(),
                    language: None,
                    model: None,
                    execution_mode: "gpu".to_string(),
                }),
                Box::new(|_| Box::pin(async { Ok(()) })),
            )
            .await
            .expect("send_transcribe_request_with_progress should return");

        // The Python worker now handles Transcribe requests, so it attempts
        // to transcribe the (nonexistent) file and returns a transcription
        // error rather than "unknown_request".
        match response {
            IpcResponse::Error(err) => {
                assert_eq!(err.code, "transcription_failed");
            }
            other => panic!("expected error response, got {other:?}"),
        }

        worker.close().await.expect("worker should close cleanly");
    }

    #[test]
    fn test_lease_release_decrements_counter() {
        let pool = ResourcePool::new(1, 1);
        let lease = pool.reserve_gpu().unwrap();
        assert_eq!(lease.mode(), ReservationMode::Gpu);
        assert!(pool.reserve_gpu().is_err()); // capacity full

        lease.inner.release().unwrap();
        assert_eq!(lease.mode(), ReservationMode::Cpu); // reservation removed, defaults to Cpu

        // Capacity should be available again after release.
        assert!(pool.reserve_gpu().is_ok());
    }

    #[test]
    fn test_lease_release_underflow_leaves_state_unchanged() {
        // Corrupt the pool by setting gpu_tasks to 0 while a reservation exists,
        // simulating an accounting inconsistency.
        let pool = ResourcePool::new(1, 1);
        let lease = pool.reserve_gpu().unwrap();

        // Directly corrupt the counter to 0 to force underflow on release.
        {
            let mut inner = pool.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.gpu_tasks = 0;
        }

        // Release must fail AND leave state unchanged.
        let result = lease.inner.release();
        assert!(result.is_err());

        // Reservation must still exist and counter must still be 0.
        {
            let inner = pool.inner.lock().unwrap_or_else(|e| e.into_inner());
            assert!(inner.reservations.contains_key(&lease.inner.reservation_id));
            assert_eq!(inner.gpu_tasks, 0);
        }
    }

    #[test]
    fn test_lease_double_release_returns_error() {
        let pool = ResourcePool::new(1, 1);
        let lease = pool.reserve_gpu().unwrap();

        assert!(lease.inner.release().is_ok());
        assert!(lease.inner.release().is_err()); // already released
    }

    #[test]
    fn test_lease_release_nonexistent_reservation() {
        let pool = ResourcePool::new(1, 1);
        let lease = pool.reserve_gpu().unwrap();

        // Manually remove the reservation to simulate it being gone.
        {
            let mut inner = pool.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.reservations.remove(&lease.inner.reservation_id);
        }

        assert!(lease.inner.release().is_err());
        // Counter must remain unchanged.
        {
            let inner = pool.inner.lock().unwrap_or_else(|e| e.into_inner());
            assert_eq!(inner.gpu_tasks, 1);
        }
    }
}
