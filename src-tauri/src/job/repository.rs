use crate::DbPool;
use crate::job::models::{Job, JobInput, JobSummary};
use sqlx::Error;

/// Repository for job persistence operations.
pub struct JobRepository {
    pool: DbPool,
}

impl JobRepository {
    pub fn new(pool: DbPool) -> Self {
        Self { pool }
    }

    /// Create a new job and return it.
    pub async fn create(&self, input: JobInput) -> Result<Job, Error> {
        let job = Job::new(input);
        let id = job.id.clone();
        let project_id = job.project_id.clone();
        let job_type = job.job_type.clone();
        let status = job.status.clone();
        let progress = job.progress;
        let created_at = job.created_at.clone();
        let updated_at = job.updated_at.clone();
        let retry_count = job.retry_count;
        let max_retries = job.max_retries;
        let cancellation_requested = job.cancellation_requested;
        let resource_requirements = job.resource_requirements.clone();
        let input_payload = job.input_payload.clone();

        sqlx::query(
            r#"
            INSERT INTO jobs (
                id, project_id, job_type, status, progress,
                created_at, updated_at, retry_count, max_retries,
                cancellation_requested, resource_requirements, input_payload
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
            "#,
        )
        .bind(&id)
        .bind(&project_id)
        .bind(&job_type)
        .bind(&status)
        .bind(progress)
        .bind(&created_at)
        .bind(&updated_at)
        .bind(retry_count)
        .bind(max_retries)
        .bind(cancellation_requested)
        .bind(&resource_requirements)
        .bind(&input_payload)
        .execute(&self.pool)
        .await?;

        Ok(job)
    }

    /// List all jobs ordered by created_at descending.
    pub async fn list(&self) -> Result<Vec<JobSummary>, Error> {
        let rows = sqlx::query_as::<_, JobSummary>(
            r#"
            SELECT id, project_id, job_type, status, progress,
                   created_at, updated_at, error, cancellation_requested
            FROM jobs
            ORDER BY created_at DESC
            "#,
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }

    /// Get a job by ID.
    pub async fn get(&self, id: &str) -> Result<Option<Job>, Error> {
        let row = sqlx::query_as::<_, Job>(
            r#"
            SELECT id, project_id, job_type, status, progress,
                   created_at, started_at, updated_at, completed_at,
                   retry_count, max_retries, error, cancellation_requested,
                   resource_requirements, input_payload, result_payload
            FROM jobs WHERE id = ?1
            "#,
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row)
    }

    /// Atomically claim the next queued job.
    ///
    /// Updates the job status from `queued` to `running` and sets the
    /// started_at timestamp. Returns the job if successfully claimed,
    /// or `None` if no queued jobs are available (or were claimed by
    /// another worker first).
    pub async fn claim_next(&self) -> Result<Option<Job>, Error> {
        let now = chrono::Utc::now().to_rfc3339();

        let row = sqlx::query_as::<_, Job>(
            r#"
            UPDATE jobs
            SET status = 'running', started_at = ?1, updated_at = ?2
            WHERE id = (
                SELECT id FROM jobs
                WHERE status = 'queued'
                ORDER BY created_at ASC
                LIMIT 1
            )
            RETURNING id, project_id, job_type, status, progress,
                      created_at, started_at, updated_at, completed_at,
                      retry_count, max_retries, error, cancellation_requested,
                      resource_requirements, input_payload, result_payload
            "#,
        )
        .bind(&now)
        .bind(&now)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row)
    }

    /// Update a job's status and related fields.
    pub async fn update(&self, job: &Job) -> Result<(), Error> {
        sqlx::query(
            r#"
            UPDATE jobs
            SET status = ?2, progress = ?3, updated_at = ?4,
                started_at = ?5, completed_at = ?6,
                retry_count = ?7, error = ?8,
                resource_requirements = ?9, input_payload = ?10,
                result_payload = ?11
            WHERE id = ?1
            "#,
        )
        .bind(&job.id)
        .bind(&job.status)
        .bind(job.progress)
        .bind(&job.updated_at)
        .bind(&job.started_at)
        .bind(&job.completed_at)
        .bind(job.retry_count)
        .bind(&job.error)
        .bind(&job.resource_requirements)
        .bind(&job.input_payload)
        .bind(&job.result_payload)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Count jobs by status.
    pub async fn count_by_status(&self, status: &str) -> Result<i64, Error> {
        let row: (i64,) = sqlx::query_as(r#"SELECT COUNT(*) FROM jobs WHERE status = ?1"#)
            .bind(status)
            .fetch_one(&self.pool)
            .await?;
        Ok(row.0)
    }

    /// Count running jobs (for resource scheduling decisions).
    pub async fn count_running(&self) -> Result<i64, Error> {
        self.count_by_status("running").await
    }

    /// Count queued jobs.
    pub async fn count_queued(&self) -> Result<i64, Error> {
        self.count_by_status("queued").await
    }
}
