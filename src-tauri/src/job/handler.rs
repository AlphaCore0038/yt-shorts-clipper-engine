use std::sync::Arc;
use tokio_util::sync::CancellationToken;

use crate::job::models::{Job, JobError, JobResult};
use crate::job::worker::ResourceLease;

/// Trait for job handlers. Each job type (e.g., transcription, rendering)
/// has a handler that performs the actual work.
///
/// Handlers must be thread-safe and respect cancellation via the provided
/// `CancellationToken`. They should check `token.is_cancelled()` at safe
/// checkpoints and return `JobError::Cancelled` when cancellation is requested.
#[async_trait::async_trait]
pub trait JobHandler: Send + Sync {
    /// Returns the job type this handler handles.
    fn job_type(&self) -> &str;

    /// Execute the job. Returns the result on success or an error on failure.
    async fn run(
        &self,
        job: &Job,
        token: CancellationToken,
        lease: ResourceLease,
    ) -> Result<JobResult, JobError>;
}

/// Registry of job handlers. Maps job types to their handlers.
#[derive(Default)]
pub struct HandlerRegistry {
    handlers: std::collections::HashMap<String, Arc<dyn JobHandler + Send + Sync>>,
}

impl HandlerRegistry {
    pub fn new() -> Self {
        Self {
            handlers: std::collections::HashMap::new(),
        }
    }

    /// Register a handler for a job type.
    pub fn register(&mut self, handler: Arc<dyn JobHandler + Send + Sync>) {
        self.handlers
            .insert(handler.job_type().to_string(), handler);
    }

    /// Get a handler by job type.
    pub fn get(&self, job_type: &str) -> Option<&Arc<dyn JobHandler + Send + Sync>> {
        self.handlers.get(job_type)
    }

    /// Check if a handler is registered for the given job type.
    pub fn has_handler(&self, job_type: &str) -> bool {
        self.handlers.contains_key(job_type)
    }
}

/// Test-only handlers used to verify the worker lifecycle and dispatch
/// machinery without implementing real transcription/detection/rendering.
/// These are NOT registered in production builds.
#[cfg(test)]
pub mod test_handlers {
    use super::*;
    use std::time::Duration;

    /// Completes immediately with a success result.
    pub struct TestHandler;

    #[async_trait::async_trait]
    impl JobHandler for TestHandler {
        fn job_type(&self) -> &str {
            "test"
        }

        async fn run(
            &self,
            _job: &Job,
            _token: CancellationToken,
            _lease: ResourceLease,
        ) -> Result<JobResult, JobError> {
            Ok(JobResult {
                status: "success".to_string(),
                payload: Some(serde_json::json!({"handled": true})),
            })
        }
    }

    /// Sleeps briefly in checkpoints so cancellation can be observed.
    pub struct SlowHandler;

    #[async_trait::async_trait]
    impl JobHandler for SlowHandler {
        fn job_type(&self) -> &str {
            "slow"
        }

        async fn run(
            &self,
            _job: &Job,
            token: CancellationToken,
            _lease: ResourceLease,
        ) -> Result<JobResult, JobError> {
            for _ in 0..10 {
                if token.is_cancelled() {
                    return Err(JobError {
                        code: "cancelled".to_string(),
                        message: "job cancelled".to_string(),
                    });
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            Ok(JobResult {
                status: "success".to_string(),
                payload: None,
            })
        }
    }

    /// Always returns an error so failure paths can be verified.
    pub struct FailingHandler;

    #[async_trait::async_trait]
    impl JobHandler for FailingHandler {
        fn job_type(&self) -> &str {
            "failing"
        }

        async fn run(
            &self,
            _job: &Job,
            _token: CancellationToken,
            _lease: ResourceLease,
        ) -> Result<JobResult, JobError> {
            Err(JobError {
                code: "test_error".to_string(),
                message: "handler failed as expected".to_string(),
            })
        }
    }
}
