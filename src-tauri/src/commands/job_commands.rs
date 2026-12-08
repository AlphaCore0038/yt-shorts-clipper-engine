use crate::DbPool;
use crate::job::JobService;
use crate::job::JobType;
use crate::job::models::JobSummary;
use serde::{Deserialize, Serialize};
use std::str::FromStr;
use tauri::State;

/// Input for creating a job from a source file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateJobInput {
    pub project_id: String,
    pub job_type: String,
    pub max_retries: Option<u32>,
    pub payload: Option<serde_json::Value>,
}

/// Result of creating a job.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateJobResult {
    pub job: JobSummary,
}

/// Input for canceling a job.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CancelJobInput {
    pub job_id: String,
}

/// Result of canceling a job.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CancelJobResult {
    pub job_id: String,
    pub cancelled: bool,
}

/// Input for retrying a job.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RetryJobInput {
    pub job_id: String,
}

/// Result of retrying a job.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RetryJobResult {
    pub job_id: String,
    pub retried: bool,
}

/// List jobs.
#[tauri::command]
pub async fn list_jobs(pool: State<'_, DbPool>) -> Result<Vec<JobSummary>, String> {
    let service = JobService::new(pool.inner().clone());
    service.list().await
}

/// Get a job by ID.
#[tauri::command]
pub async fn get_job(
    pool: State<'_, DbPool>,
    id: String,
) -> Result<Option<crate::job::models::Job>, String> {
    let service = JobService::new(pool.inner().clone());
    service.get(&id).await
}

/// Create a job.
#[tauri::command]
pub async fn create_job(
    pool: State<'_, DbPool>,
    input: CreateJobInput,
) -> Result<CreateJobResult, String> {
    let service = JobService::new(pool.inner().clone());

    let job_type = JobType::from_str(&input.job_type).unwrap_or(JobType::Other(input.job_type));

    let job_input = crate::job::models::JobInput {
        project_id: input.project_id,
        job_type,
        max_retries: input.max_retries.unwrap_or(3) as i32,
        resource_requirements: None,
        payload: input.payload,
    };

    let job = service.create(job_input).await?;

    Ok(CreateJobResult {
        job: job.to_summary(),
    })
}

/// Cancel a job.
#[tauri::command]
pub async fn cancel_job(
    pool: State<'_, DbPool>,
    input: CancelJobInput,
) -> Result<CancelJobResult, String> {
    let service = JobService::new(pool.inner().clone());
    service.cancel(&input.job_id).await?;

    Ok(CancelJobResult {
        job_id: input.job_id,
        cancelled: true,
    })
}

/// Retry a failed job.
#[tauri::command]
pub async fn retry_job(
    pool: State<'_, DbPool>,
    input: RetryJobInput,
) -> Result<RetryJobResult, String> {
    let service = JobService::new(pool.inner().clone());
    service.retry(&input.job_id).await?;

    Ok(RetryJobResult {
        job_id: input.job_id,
        retried: true,
    })
}
