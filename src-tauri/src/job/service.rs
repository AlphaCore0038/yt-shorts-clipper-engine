use crate::DbPool;
use crate::job::models::{Job, JobInput, JobStatus, JobSummary};
use crate::job::repository::JobRepository;
use chrono::Utc;
use serde_json;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

/// Service layer for job business logic.
///
/// Enforces valid state transitions and ensures that terminal states
/// (completed, failed, cancelled) are never overwritten.
pub struct JobService {
    pool: DbPool,
    active_tokens: Arc<Mutex<HashMap<String, CancellationToken>>>,
}

impl JobService {
    /// Create a new job service with an empty (unshared) token map.
    /// Suitable for tests and stand-alone use where cancellation tokens
    /// are managed externally.
    pub fn new(pool: DbPool) -> Self {
        Self {
            pool,
            active_tokens: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Create a new job service that shares `active_tokens` with a
    /// `JobWorker`, so that `cancel()` can cancel a running handler's
    /// `CancellationToken` immediately.
    pub fn new_with_tokens(
        pool: DbPool,
        active_tokens: Arc<Mutex<HashMap<String, CancellationToken>>>,
    ) -> Self {
        Self {
            pool,
            active_tokens,
        }
    }

    /// Create a new job.
    pub async fn create(&self, input: JobInput) -> Result<Job, String> {
        let repo = JobRepository::new(self.pool.clone());
        repo.create(input).await.map_err(|e| e.to_string())
    }

    /// List all jobs.
    pub async fn list(&self) -> Result<Vec<JobSummary>, String> {
        let repo = JobRepository::new(self.pool.clone());
        repo.list().await.map_err(|e| e.to_string())
    }

    /// Get a job by ID.
    pub async fn get(&self, id: &str) -> Result<Option<Job>, String> {
        let repo = JobRepository::new(self.pool.clone());
        repo.get(id).await.map_err(|e| e.to_string())
    }

    /// Cancel a job.
    ///
    /// If the job is queued, it transitions directly to cancelled.
    /// If the job is running, cancellation_requested is set to 1
    /// (the worker will observe this and cancel the running job).
    /// If the job is already completed, failed, or cancelled,
    /// this is a no-op (terminal states are never overwritten).
    pub async fn cancel(&self, id: &str) -> Result<(), String> {
        let repo = JobRepository::new(self.pool.clone());

        // Get the current job to check its status.
        let job = repo.get(id).await.map_err(|e| e.to_string())?;
        let Some(job) = job else {
            return Err(format!("Job not found: {id}"));
        };

        match job.status.as_str() {
            "queued" => {
                sqlx::query(
                    r#"
                    UPDATE jobs
                    SET status = 'cancelled', cancellation_requested = 1,
                        updated_at = ?1
                    WHERE id = ?2 AND status = 'queued'
                    "#,
                )
                .bind(Utc::now().to_rfc3339())
                .bind(id)
                .execute(&self.pool)
                .await
                .map_err(|e| e.to_string())?;
            }
            "running" => {
                sqlx::query(
                    r#"
                    UPDATE jobs
                    SET cancellation_requested = 1, updated_at = ?1
                    WHERE id = ?2 AND status = 'running'
                      AND cancellation_requested = 0
                    "#,
                )
                .bind(Utc::now().to_rfc3339())
                .bind(id)
                .execute(&self.pool)
                .await
                .map_err(|e| e.to_string())?;

                // Cancel the token so the running handler observes cancellation.
                let tokens = self.active_tokens.lock().await;
                if let Some(token) = tokens.get(id) {
                    token.cancel();
                }
            }
            "completed" | "failed" | "cancelled" => {
                // Terminal states: no-op.
                return Ok(());
            }
            _ => {
                return Err(format!("Unknown job status: {}", job.status));
            }
        }

        Ok(())
    }

    /// Retry a failed job.
    ///
    /// Only allowed if the job is failed and retry_count < max_retries.
    /// Resets status to queued, clears error, resets progress, and
    /// increments retry_count.
    pub async fn retry(&self, id: &str) -> Result<(), String> {
        let repo = JobRepository::new(self.pool.clone());

        let job = repo.get(id).await.map_err(|e| e.to_string())?;
        let Some(job) = job else {
            return Err(format!("Job not found: {id}"));
        };

        if job.status != "failed" {
            return Err(format!("Job {} is not in failed state", id));
        }

        if job.retry_count >= job.max_retries {
            return Err(format!(
                "Job {} has exceeded maximum retries ({})",
                id, job.max_retries
            ));
        }

        sqlx::query(
            r#"
            UPDATE jobs
            SET status = 'queued', retry_count = retry_count + 1,
                error = NULL, cancellation_requested = 0, progress = 0,
                started_at = NULL, completed_at = NULL,
                updated_at = ?1
            WHERE id = ?2 AND status = 'failed'
              AND retry_count < max_retries
            "#,
        )
        .bind(Utc::now().to_rfc3339())
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        Ok(())
    }

    /// Mark a job as completed.
    pub async fn complete(
        &self,
        id: &str,
        result: Option<serde_json::Value>,
    ) -> Result<(), String> {
        let repo = JobRepository::new(self.pool.clone());
        let job = repo.get(id).await.map_err(|e| e.to_string())?;
        let Some(job) = job else {
            return Err(format!("Job not found: {id}"));
        };

        if job.status != "running" {
            return Err(format!("Job {} is not running", id));
        }

        let result_payload = result.map(|v| v.to_string());

        sqlx::query(
            r#"
            UPDATE jobs
            SET status = 'completed', progress = 100,
                completed_at = ?1, updated_at = ?1,
                result_payload = ?2
            WHERE id = ?3 AND status = 'running'
            "#,
        )
        .bind(Utc::now().to_rfc3339())
        .bind(&result_payload)
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        Ok(())
    }

    /// Mark a job as failed.
    pub async fn fail(
        &self,
        id: &str,
        error_code: &str,
        error_message: &str,
    ) -> Result<(), String> {
        let repo = JobRepository::new(self.pool.clone());
        let job = repo.get(id).await.map_err(|e| e.to_string())?;
        let Some(job) = job else {
            return Err(format!("Job not found: {id}"));
        };

        if job.status != "running" {
            return Err(format!("Job {} is not running", id));
        }

        sqlx::query(
            r#"
            UPDATE jobs
            SET status = 'failed', completed_at = ?1, updated_at = ?1,
                error = ?2
            WHERE id = ?3 AND status = 'running'
            "#,
        )
        .bind(Utc::now().to_rfc3339())
        .bind(format!("{error_code}: {error_message}"))
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        Ok(())
    }

    /// Update a job's progress.
    pub async fn update_progress(&self, id: &str, progress: i32) -> Result<(), String> {
        sqlx::query(
            r#"
            UPDATE jobs
            SET progress = ?1, updated_at = ?2
            WHERE id = ?3 AND status = 'running'
            "#,
        )
        .bind(progress)
        .bind(Utc::now().to_rfc3339())
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        Ok(())
    }

    /// Mark a running job as cancelled (terminal state).
    ///
    /// Used by the worker when a handler observes the `CancellationToken`
    /// and returns `JobError::Cancelled`. Transitions `running -> cancelled`
    /// and sets `cancellation_requested = 1` so the state is consistent.
    pub async fn mark_cancelled(&self, id: &str) -> Result<(), String> {
        sqlx::query(
            r#"
            UPDATE jobs
            SET status = 'cancelled', cancellation_requested = 1,
                completed_at = ?1, updated_at = ?1
            WHERE id = ?2 AND status = 'running'
            "#,
        )
        .bind(Utc::now().to_rfc3339())
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(|e| e.to_string())?;

        Ok(())
    }

    /// Check cancellation status for a job.
    pub async fn is_cancellation_requested(&self, id: &str) -> Result<bool, String> {
        let repo = JobRepository::new(self.pool.clone());
        let job = repo.get(id).await.map_err(|e| e.to_string())?;
        Ok(job.is_some_and(|j| j.is_cancellation_requested()))
    }

    /// Get the database pool.
    pub fn pool(&self) -> DbPool {
        self.pool.clone()
    }
}

impl JobStatus {
    /// Check if this status is terminal.
    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            JobStatus::Completed | JobStatus::Failed | JobStatus::Cancelled
        )
    }

    /// Check if transitioning from `current` to `new` is valid.
    pub fn valid_transition(current: &str, new: &str) -> bool {
        match current {
            "queued" => matches!(new, "running" | "cancelled"),
            "running" => matches!(new, "completed" | "failed" | "cancelled"),
            _ => false, // Terminal states cannot transition
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::job::models::{JobInput, JobType};

    fn test_job_input(project_id: &str) -> JobInput {
        JobInput {
            project_id: project_id.to_string(),
            job_type: JobType::Other("test".to_string()),
            max_retries: 2,
            resource_requirements: None,
            payload: None,
        }
    }

    async fn test_pool() -> DbPool {
        let tmp = std::env::temp_dir().join(format!("clipper_test_{}.db", uuid::Uuid::new_v4()));
        crate::db::init_database(&tmp).await.expect("init database")
    }

    /// Create a real project row and return its ID (jobs reference projects).
    async fn create_test_project(pool: &DbPool) -> String {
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
    async fn test_create_and_get_job() {
        let pool = test_pool().await;
        let pid = create_test_project(&pool).await;
        let service = JobService::new(pool);
        let job = service.create(test_job_input(&pid)).await.unwrap();
        assert_eq!(job.status, "queued");
        assert_eq!(job.job_type, "test");

        let fetched = service.get(&job.id).await.unwrap().unwrap();
        assert_eq!(fetched.id, job.id);
        assert_eq!(fetched.project_id, pid);
    }

    #[tokio::test]
    async fn test_cancel_queued_job_transitions_to_cancelled() {
        let pool = test_pool().await;
        let pid = create_test_project(&pool).await;
        let service = JobService::new(pool);
        let job = service.create(test_job_input(&pid)).await.unwrap();

        service.cancel(&job.id).await.unwrap();

        let fetched = service.get(&job.id).await.unwrap().unwrap();
        assert_eq!(fetched.status, "cancelled");
        assert_eq!(fetched.cancellation_requested, 1);
    }

    #[tokio::test]
    async fn test_cancel_running_job_sets_cancellation_requested() {
        let pool = test_pool().await;
        let pid = create_test_project(&pool).await;
        let service = JobService::new(pool);
        let job = service.create(test_job_input(&pid)).await.unwrap();

        // Manually move to running (claim_next would normally do this).
        sqlx::query("UPDATE jobs SET status = 'running', started_at = ?1 WHERE id = ?2")
            .bind(chrono::Utc::now().to_rfc3339())
            .bind(&job.id)
            .execute(&service.pool)
            .await
            .unwrap();

        service.cancel(&job.id).await.unwrap();

        let fetched = service.get(&job.id).await.unwrap().unwrap();
        assert_eq!(fetched.status, "running"); // still running, but...
        assert_eq!(fetched.cancellation_requested, 1); // ...cancellation flagged
    }

    #[tokio::test]
    async fn test_cancel_terminal_job_is_noop() {
        let pool = test_pool().await;
        let pid = create_test_project(&pool).await;
        let service = JobService::new(pool);
        let job = service.create(test_job_input(&pid)).await.unwrap();

        // Move to running then complete it.
        sqlx::query("UPDATE jobs SET status = 'running' WHERE id = ?1")
            .bind(&job.id)
            .execute(&service.pool)
            .await
            .unwrap();
        service.complete(&job.id, None).await.unwrap();

        // Cancel on a completed job must be a no-op (never overwrite terminal).
        service.cancel(&job.id).await.unwrap();
        let fetched = service.get(&job.id).await.unwrap().unwrap();
        assert_eq!(fetched.status, "completed");
        assert_eq!(fetched.cancellation_requested, 0);
    }

    #[tokio::test]
    async fn test_retry_failed_job_within_limit() {
        let pool = test_pool().await;
        let pid = create_test_project(&pool).await;
        let service = JobService::new(pool);
        let job = service.create(test_job_input(&pid)).await.unwrap();

        // Move to running then fail it.
        sqlx::query("UPDATE jobs SET status = 'running' WHERE id = ?1")
            .bind(&job.id)
            .execute(&service.pool)
            .await
            .unwrap();
        service.fail(&job.id, "boom", "test failure").await.unwrap();

        // Retry within max_retries (2) should succeed.
        service.retry(&job.id).await.unwrap();
        let fetched = service.get(&job.id).await.unwrap().unwrap();
        assert_eq!(fetched.status, "queued");
        assert_eq!(fetched.retry_count, 1);
        assert!(fetched.error.is_none());
    }

    #[tokio::test]
    async fn test_retry_exceeding_limit_is_rejected() {
        let pool = test_pool().await;
        let pid = create_test_project(&pool).await;
        let service = JobService::new(pool);
        let job = service.create(test_job_input(&pid)).await.unwrap();

        // Force retry_count to max_retries so no retry is possible.
        sqlx::query("UPDATE jobs SET status = 'failed', retry_count = max_retries, error = 'x' WHERE id = ?1")
            .bind(&job.id)
            .execute(&service.pool)
            .await
            .unwrap();

        let result = service.retry(&job.id).await;
        assert!(result.is_err(), "retry beyond max_retries must fail");
    }

    #[tokio::test]
    async fn test_retry_non_failed_job_is_rejected() {
        let pool = test_pool().await;
        let pid = create_test_project(&pool).await;
        let service = JobService::new(pool);
        let job = service.create(test_job_input(&pid)).await.unwrap();

        let result = service.retry(&job.id).await;
        assert!(result.is_err(), "retry on a non-failed job must fail");
    }

    #[tokio::test]
    async fn test_valid_transitions() {
        assert!(JobStatus::valid_transition("queued", "running"));
        assert!(JobStatus::valid_transition("queued", "cancelled"));
        assert!(JobStatus::valid_transition("running", "completed"));
        assert!(JobStatus::valid_transition("running", "failed"));
        assert!(JobStatus::valid_transition("running", "cancelled"));
        // Terminal states cannot transition.
        assert!(!JobStatus::valid_transition("completed", "running"));
        assert!(!JobStatus::valid_transition("failed", "queued"));
        assert!(!JobStatus::valid_transition("cancelled", "queued"));
    }
}
