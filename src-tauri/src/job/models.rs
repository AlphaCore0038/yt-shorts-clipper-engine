use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

/// Status of a job. Valid transitions:
///   queued -> running -> completed
///   queued -> running -> failed
///   queued -> cancelled
///   running -> cancelled
///   failed -> queued (retry)
///
/// Terminal states: completed, failed, cancelled.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "TEXT")]
pub enum JobStatus {
    Queued,
    Running,
    Completed,
    Failed,
    Cancelled,
}

impl std::fmt::Display for JobStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            JobStatus::Queued => write!(f, "queued"),
            JobStatus::Running => write!(f, "running"),
            JobStatus::Completed => write!(f, "completed"),
            JobStatus::Failed => write!(f, "failed"),
            JobStatus::Cancelled => write!(f, "cancelled"),
        }
    }
}

/// Type of job. Used to dispatch to the correct handler.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum JobType {
    Transcription,
    Diarization,
    Detection,
    Rendering,
    Metadata,
    Upload,
    Other(String),
}

impl std::fmt::Display for JobType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            JobType::Transcription => write!(f, "transcription"),
            JobType::Diarization => write!(f, "diarization"),
            JobType::Detection => write!(f, "detection"),
            JobType::Rendering => write!(f, "rendering"),
            JobType::Metadata => write!(f, "metadata"),
            JobType::Upload => write!(f, "upload"),
            JobType::Other(s) => write!(f, "{s}"),
        }
    }
}

impl std::str::FromStr for JobType {
    type Err = std::convert::Infallible;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(match s {
            "transcription" => JobType::Transcription,
            "diarization" => JobType::Diarization,
            "detection" => JobType::Detection,
            "rendering" => JobType::Rendering,
            "metadata" => JobType::Metadata,
            "upload" => JobType::Upload,
            other => JobType::Other(other.to_string()),
        })
    }
}

/// Input data for creating a job.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobInput {
    pub project_id: String,
    pub job_type: JobType,
    /// Maximum number of retries before giving up.
    pub max_retries: i32,
    /// Resource requirements for scheduling.
    pub resource_requirements: Option<serde_json::Value>,
    /// Input payload for the job handler (JSON).
    pub payload: Option<serde_json::Value>,
}

/// Result of a completed job.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobResult {
    pub status: String,
    pub payload: Option<serde_json::Value>,
}

/// Error information for a failed job.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobError {
    pub code: String,
    pub message: String,
}

/// A job stored in the database.
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct Job {
    pub id: String,
    pub project_id: String,
    pub job_type: String,
    pub status: String,
    pub progress: i32,
    pub created_at: String,
    pub started_at: Option<String>,
    pub updated_at: String,
    pub completed_at: Option<String>,
    pub retry_count: i32,
    pub max_retries: i32,
    pub error: Option<String>,
    pub cancellation_requested: i32,
    pub resource_requirements: Option<String>,
    pub input_payload: Option<String>,
    pub result_payload: Option<String>,
}

/// A summary of a job for listing in the UI.
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct JobSummary {
    pub id: String,
    pub project_id: String,
    pub job_type: String,
    pub status: String,
    pub progress: i32,
    pub created_at: String,
    pub updated_at: String,
    pub error: Option<String>,
    pub cancellation_requested: i32,
}

impl Job {
    /// Create a new Job with the given input.
    pub fn new(input: JobInput) -> Self {
        let id = Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();
        Self {
            id,
            project_id: input.project_id,
            job_type: input.job_type.to_string(),
            status: "queued".to_string(),
            progress: 0,
            created_at: now.clone(),
            started_at: None,
            updated_at: now.clone(),
            completed_at: None,
            retry_count: 0,
            max_retries: input.max_retries,
            error: None,
            cancellation_requested: 0,
            resource_requirements: input.resource_requirements.map(|v| v.to_string()),
            input_payload: input.payload.map(|v| v.to_string()),
            result_payload: None,
        }
    }

    /// Convert to a summary for listing.
    pub fn to_summary(&self) -> JobSummary {
        JobSummary {
            id: self.id.clone(),
            project_id: self.project_id.clone(),
            job_type: self.job_type.clone(),
            status: self.status.clone(),
            progress: self.progress,
            created_at: self.created_at.clone(),
            updated_at: self.updated_at.clone(),
            error: self.error.clone(),
            cancellation_requested: self.cancellation_requested,
        }
    }

    /// Check if the job is in a terminal state.
    pub fn is_terminal(&self) -> bool {
        matches!(self.status.as_str(), "completed" | "failed" | "cancelled")
    }

    /// Check if cancellation has been requested.
    pub fn is_cancellation_requested(&self) -> bool {
        self.cancellation_requested == 1
    }
}

impl std::str::FromStr for JobStatus {
    type Err = std::convert::Infallible;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(match s {
            "queued" => JobStatus::Queued,
            "running" => JobStatus::Running,
            "completed" => JobStatus::Completed,
            "failed" => JobStatus::Failed,
            "cancelled" => JobStatus::Cancelled,
            _ => JobStatus::Queued,
        })
    }
}
