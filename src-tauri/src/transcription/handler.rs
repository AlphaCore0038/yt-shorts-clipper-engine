//! Transcription job handler.
//!
//! Orchestrates audio extraction and Python worker IPC for transcription jobs.
//! Implements the [`JobHandler`] trait so transcription jobs can be dispatched
//! through the existing [`JobWorker`] lifecycle.
//!
//! The handler owns audio extraction and IPC communication but does **not**
//! own terminal job-state transitions — those are owned by [`JobWorker`].

use std::any::Any;
use std::path::PathBuf;
use std::sync::Arc;

use crate::DbPool;
use crate::job::service::JobService;
use crate::job::worker::ResourceLease;
use crate::job::{HandlerRegistry, Job, JobError, JobResult, handler::JobHandler};
use crate::media::audio::{AudioExtractionConfig, extract_audio};
use crate::transcription::ipc::*;
use crate::transcription::worker::TranscriptionWorker;
use async_trait::async_trait;
use tokio_util::sync::CancellationToken;

// ---------------------------------------------------------------------------
// Injectable worker abstraction
// ---------------------------------------------------------------------------

/// Handle to a transcription worker subprocess.
///
/// Implementations are responsible for sending requests, reading responses,
/// and cleaning up the worker process. The production implementation wraps
/// [`crate::transcription::worker::TranscriptionWorker`]; tests may provide
/// mock implementations that do not require Python.
#[async_trait]
pub trait TranscriptionWorkerHandle: Send + Any {
    /// Send a single IPC request to the worker.
    async fn send_request(&mut self, request: IpcRequest) -> Result<(), String>;

    /// Read the next IPC response from the worker's stdout.
    async fn read_response(&mut self) -> Result<IpcResponse, String>;

    /// Read the next IPC message (request or response) from the worker's stdout.
    async fn read_message(&mut self) -> Result<IpcMessage, String>;

    /// Send a single IPC response to the worker.
    async fn send_response(&mut self, response: IpcResponse) -> Result<(), String>;

    /// Gracefully close the worker (signal EOF, wait for exit).
    async fn close(&mut self) -> Result<(), String>;

    /// Force-terminate the worker process tree and reap it.
    async fn terminate_and_wait(&mut self) -> Result<(), String>;
}

/// Factory for creating transcription worker handles.
#[async_trait]
pub trait TranscriptionWorkerFactory: Send + Sync {
    async fn spawn(&self) -> Result<Box<dyn TranscriptionWorkerHandle>, String>;
}

/// Production factory that wraps [`TranscriptionWorker`].
pub struct RealTranscriptionWorkerFactory;

#[async_trait]
impl TranscriptionWorkerFactory for RealTranscriptionWorkerFactory {
    async fn spawn(&self) -> Result<Box<dyn TranscriptionWorkerHandle>, String> {
        let worker = TranscriptionWorker::spawn().await?;
        Ok(Box::new(RealTranscriptionWorkerHandle { worker }))
    }
}

/// Production handle wrapping [`TranscriptionWorker`].
struct RealTranscriptionWorkerHandle {
    worker: TranscriptionWorker,
}

#[async_trait]
impl TranscriptionWorkerHandle for RealTranscriptionWorkerHandle {
    async fn send_request(&mut self, request: IpcRequest) -> Result<(), String> {
        self.worker.send_request(request).await
    }

    async fn read_response(&mut self) -> Result<IpcResponse, String> {
        self.worker.read_response().await
    }

    async fn read_message(&mut self) -> Result<IpcMessage, String> {
        self.worker.read_message().await
    }

    async fn send_response(&mut self, response: IpcResponse) -> Result<(), String> {
        self.worker.send_response(response).await
    }

    async fn close(&mut self) -> Result<(), String> {
        self.worker.close().await
    }

    async fn terminate_and_wait(&mut self) -> Result<(), String> {
        self.worker.terminate_and_wait().await
    }
}

// ---------------------------------------------------------------------------
// WAV cleanup guard
// ---------------------------------------------------------------------------

/// RAII guard for cleaning up temporary WAV files.
///
/// Created after successful audio extraction. Automatically removes the WAV
/// on failure, cancellation, timeout, or early return. Disarmed only when the
/// handler successfully returns the WAV path in [`JobResult`].
struct WavCleanupGuard {
    path: PathBuf,
    armed: bool,
}

impl WavCleanupGuard {
    fn new(path: PathBuf) -> Self {
        Self { path, armed: true }
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for WavCleanupGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

// ---------------------------------------------------------------------------
// TranscriptionHandler
// ---------------------------------------------------------------------------

/// Transcription job handler.
///
/// Runs transcription jobs through the following steps:
/// 1. Validate the source has an audio stream.
/// 2. Extract audio to a temporary WAV file via FFmpeg.
/// 3. Spawn the Python transcription worker and send the audio path via IPC.
/// 4. Stream progress events back to the job service.
/// 5. On success, return the WAV path in the job result for future transcript
///    persistence.
///
/// All error paths clean up the temporary WAV file via [`WavCleanupGuard`].
pub struct TranscriptionHandler {
    pool: DbPool,
    worker_factory: Arc<dyn TranscriptionWorkerFactory>,
}

impl TranscriptionHandler {
    /// Create a handler using the real Python worker factory.
    pub fn new(pool: DbPool) -> Self {
        Self {
            pool,
            worker_factory: Arc::new(RealTranscriptionWorkerFactory),
        }
    }

    /// Create a handler with a custom worker factory (test seam).
    #[cfg(test)]
    fn with_factory(pool: DbPool, worker_factory: Arc<dyn TranscriptionWorkerFactory>) -> Self {
        Self {
            pool,
            worker_factory,
        }
    }
}

#[async_trait]
impl JobHandler for TranscriptionHandler {
    fn job_type(&self) -> &str {
        "transcription"
    }

    async fn run(
        &self,
        job: &Job,
        token: CancellationToken,
        lease: ResourceLease,
    ) -> Result<JobResult, JobError> {
        // Parse input payload.
        let input: TranscriptionJobInput =
            match serde_json::from_str(job.input_payload.as_deref().unwrap_or("{}")) {
                Ok(v) => v,
                Err(e) => {
                    return Err(JobError {
                        code: "invalid_payload".to_string(),
                        message: format!("failed to parse job input payload: {e}"),
                    });
                }
            };

        let source_path = std::path::Path::new(&input.source_path);

        // Check cancellation before any work begins.
        if token.is_cancelled() {
            return Err(JobError {
                code: "cancelled".to_string(),
                message: "transcription cancelled before extraction".to_string(),
            });
        }

        // Validate the source has an audio stream.
        crate::media::audio::validate_audio_source(source_path).map_err(|e| JobError {
            code: "no_audio_stream".to_string(),
            message: e,
        })?;

        // Extract audio.
        let config = AudioExtractionConfig::default();
        let result = extract_audio(source_path, &job.id, token.clone(), &config).await;
        let wav_path = match result {
            Ok(r) => r.output_path,
            Err(e) => {
                return Err(JobError {
                    code: "audio_extraction_failed".to_string(),
                    message: e,
                });
            }
        };

        let mut wav_guard = WavCleanupGuard::new(wav_path.clone());

        // Check cancellation again after extraction.
        if token.is_cancelled() {
            return Err(JobError {
                code: "cancelled".to_string(),
                message: "transcription cancelled after extraction".to_string(),
            });
        }

        // Spawn the Python worker via the injectable factory.
        let mut worker = match self.worker_factory.spawn().await {
            Ok(w) => w,
            Err(e) => {
                return Err(JobError {
                    code: "worker_spawn_failed".to_string(),
                    message: e,
                });
            }
        };

        // Send the transcribe request.
        let request = IpcRequest::Transcribe(TranscribeRequest {
            job_id: job.id.clone(),
            audio_path: wav_path.to_string_lossy().to_string(),
            language: input.language,
            model: None,
            execution_mode: lease.mode().to_string(),
        });
        worker.send_request(request).await.map_err(|e| JobError {
            code: "ipc_error".to_string(),
            message: e,
        })?;

        // Read messages until a terminal event is received.
        loop {
            // Check cancellation between messages.
            if token.is_cancelled() {
                let cancel_err = worker.terminate_and_wait().await;
                if let Err(cleanup_err) = cancel_err {
                    return Err(JobError {
                        code: "cancelled".to_string(),
                        message: format!(
                            "transcription cancelled, worker cleanup failed: {cleanup_err}"
                        ),
                    });
                }
                return Err(JobError {
                    code: "cancelled".to_string(),
                    message: "transcription cancelled".to_string(),
                });
            }

            let message = worker.read_message().await.map_err(|e| JobError {
                code: "ipc_error".to_string(),
                message: e,
            })?;
            match message {
                IpcMessage::Response(IpcResponse::Progress(progress)) => {
                    let svc = JobService::new(self.pool.clone());
                    let jid = job.id.clone();
                    svc.update_progress(&jid, progress.progress.into())
                        .await
                        .map_err(|e| JobError {
                            code: "job_service_error".to_string(),
                            message: e,
                        })?;
                }
                IpcMessage::Response(IpcResponse::Result(result)) => {
                    let _ = worker.close().await;
                    wav_guard.disarm();

                    // Build word timestamp entries from the transcription result
                    // for downstream consumers (e.g. diarisation).
                    let words: Vec<serde_json::Value> = result
                        .segments
                        .iter()
                        .enumerate()
                        .flat_map(|(segment_index, segment)| {
                            segment
                                .words
                                .iter()
                                .enumerate()
                                .map(move |(word_index, word)| {
                                    serde_json::json!({
                                        "segment_index": segment_index,
                                        "word_index": word_index,
                                        "start": word.start,
                                        "end": word.end,
                                        "word": word.word,
                                        "probability": word.probability,
                                    })
                                })
                        })
                        .collect();

                    return Ok(JobResult {
                        status: "completed".to_string(),
                        payload: Some(serde_json::json!({
                            "audio_path": wav_path.to_string_lossy().to_string(),
                            "words": words,
                        })),
                    });
                }
                IpcMessage::Response(IpcResponse::Error(err)) => {
                    let _ = worker.terminate_and_wait().await;
                    return Err(JobError {
                        code: err.code,
                        message: err.message,
                    });
                }
                IpcMessage::Response(IpcResponse::Echo(_)) => {
                    let _ = worker.terminate_and_wait().await;
                    return Err(JobError {
                        code: "unexpected_response".to_string(),
                        message: "unexpected echo response".to_string(),
                    });
                }
                IpcMessage::Response(IpcResponse::ExecutionModeChanged { .. }) => {
                    // Unsolicited execution mode change response — ignore.
                }
                IpcMessage::Response(IpcResponse::DiariseResult(_)) => {
                    // DiariseResult is handled by the diarisation handler,
                    // not by the transcription handler.
                    let _ = worker.terminate_and_wait().await;
                    return Err(JobError {
                        code: "unexpected_response".to_string(),
                        message: "unexpected diarisation result in transcription handler"
                            .to_string(),
                    });
                }
                IpcMessage::Request(IpcRequest::ExecutionModeChange(req)) => {
                    // Python worker requests GPU -> CPU fallback.
                    let accepted = lease.transfer_gpu_to_cpu().is_ok();
                    let response = IpcResponse::ExecutionModeChanged {
                        job_id: req.job_id,
                        request_id: req.request_id,
                        accepted,
                        error: if accepted {
                            None
                        } else {
                            Some("CPU capacity unavailable".to_string())
                        },
                    };
                    worker.send_response(response).await.map_err(|e| JobError {
                        code: "ipc_error".to_string(),
                        message: e,
                    })?;
                    if !accepted {
                        return Err(JobError {
                            code: "cpu_capacity_unavailable".to_string(),
                            message: "CPU fallback rejected: no CPU capacity".to_string(),
                        });
                    }
                    // Continue reading — the worker will re-init with CPU and
                    // send progress/result on the same stream.
                }
                IpcMessage::Request(_) => {
                    let _ = worker.terminate_and_wait().await;
                    return Err(JobError {
                        code: "unexpected_response".to_string(),
                        message: "unexpected request from worker".to_string(),
                    });
                }
            }
        }
    }
}

/// Input payload for a transcription job.
#[derive(serde::Deserialize)]
struct TranscriptionJobInput {
    source_path: String,
    language: Option<String>,
}

/// Register all transcription-related handlers in the given registry.
pub fn register_handlers(registry: &mut HandlerRegistry, pool: DbPool) {
    registry.register(Arc::new(TranscriptionHandler::new(pool)));
}
