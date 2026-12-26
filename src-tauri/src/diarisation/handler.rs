//! Diarisation job handler.
//!
//! Orchestrates speaker diarisation via the Python worker IPC and performs
//! deterministic word-to-speaker alignment. Reuses the existing
//! [`crate::transcription::worker::TranscriptionWorker`] infrastructure.
//!
//! Real diarisation model inference is NOT implemented — a model selection
//! prerequisite must be resolved first. The handler skeleton returns a
//! not-implemented error until a model is selected.

use std::sync::Arc;

use crate::DbPool;
use crate::db::repositories::SpeakerRepository;
use crate::job::service::JobService;
use crate::job::worker::ResourceLease;
use crate::job::{HandlerRegistry, Job, JobError, JobResult, handler::JobHandler};
use crate::transcription::handler::{TranscriptionWorkerFactory, TranscriptionWorkerHandle};
use crate::transcription::ipc::*;
use crate::transcription::worker::TranscriptionWorker;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

// ---------------------------------------------------------------------------
// Injectable worker abstraction (reuses transcription worker traits)
// ---------------------------------------------------------------------------

/// Handle to a diarisation worker subprocess. Reuses the same trait as the
/// transcription worker since [`TranscriptionWorker`] is transport-agnostic.
pub type DiarisationWorkerHandle = dyn TranscriptionWorkerHandle + Send + Sync;

/// Factory for creating diarisation worker handles. Reuses the same factory
/// trait since [`TranscriptionWorker`] is transport-agnostic.
pub type DiarisationWorkerFactory = dyn TranscriptionWorkerFactory + Send + Sync;

/// Production factory that wraps [`TranscriptionWorker`].
pub struct RealDiarisationWorkerFactory;

#[async_trait]
impl TranscriptionWorkerFactory for RealDiarisationWorkerFactory {
    async fn spawn(&self) -> Result<Box<dyn TranscriptionWorkerHandle>, String> {
        let worker = TranscriptionWorker::spawn().await?;
        Ok(Box::new(RealDiarisationWorkerHandle { worker }))
    }
}

/// Production handle wrapping [`TranscriptionWorker`].
struct RealDiarisationWorkerHandle {
    worker: TranscriptionWorker,
}

#[async_trait]
impl TranscriptionWorkerHandle for RealDiarisationWorkerHandle {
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
// DiarisationHandler
// ---------------------------------------------------------------------------

/// Diarisation job handler.
///
/// Runs diarisation jobs through the following steps:
/// 1. Parse input payload (transcription_job_id, audio_path).
/// 2. Look up the transcription job's result_payload to obtain word timestamps.
/// 3. Validate the transcription job belongs to the same project.
/// 4. Spawn the Python worker (reusing TranscriptionWorker) and send the
///    audio path + word timestamps via IPC.
/// 5. Receive speaker segments from the worker.
/// 6. Perform deterministic word-to-speaker alignment (no word splitting,
///    no timestamp modification).
/// 7. Return the aligned result in [`JobResult`].
pub struct DiarizationHandler {
    pool: DbPool,
    worker_factory: Arc<dyn TranscriptionWorkerFactory>,
}

impl DiarizationHandler {
    /// Create a handler using the real Python worker factory.
    pub fn new(pool: DbPool) -> Self {
        Self {
            pool,
            worker_factory: Arc::new(RealDiarisationWorkerFactory),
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

/// A word timestamp entry as stored in the transcription result payload.
#[derive(Debug, Deserialize)]
struct TranscriptionWordEntry {
    segment_index: u32,
    word_index: u32,
    start: f64,
    end: f64,
    word: String,
    probability: Option<f32>,
}

/// Transcription result payload stored in jobs.result_payload.
#[derive(Debug, Deserialize)]
struct TranscriptionResultPayload {
    audio_path: String,
    words: Vec<TranscriptionWordEntry>,
}

/// Input payload for a diarisation job.
#[derive(Debug, Deserialize)]
struct DiarisationJobInput {
    transcription_job_id: String,
    audio_path: String,
}

/// A word with its aligned speaker information (additive metadata only).
#[derive(Debug, Serialize)]
struct AlignedWord {
    /// Original word text — never modified.
    word: String,
    /// Original start timestamp — never modified.
    start: f64,
    /// Original end timestamp — never modified.
    end: f64,
    /// Original word probability from transcription.
    probability: Option<f32>,
    /// Primary speaker ID assigned by interval-overlap alignment.
    primary_speaker: String,
    /// All speaker IDs whose segments overlap this word.
    overlapping_speakers: Vec<String>,
    /// Speaker confidence: segment confidence × overlap ratio.
    speaker_confidence: Option<f32>,
    /// True if the word spans two or more speaker segments.
    speaker_boundary_crossing: bool,
}

/// Result of diarisation with aligned words.
#[derive(Debug, Serialize)]
struct DiarisationJobResult {
    status: String,
    execution_mode: String,
    num_speakers_detected: u32,
    segments: Vec<AlignedWord>,
}

#[async_trait]
impl JobHandler for DiarizationHandler {
    fn job_type(&self) -> &str {
        "diarization"
    }

    async fn run(
        &self,
        job: &Job,
        token: CancellationToken,
        lease: ResourceLease,
    ) -> Result<JobResult, JobError> {
        // Parse input payload.
        let input: DiarisationJobInput =
            match serde_json::from_str(job.input_payload.as_deref().unwrap_or("{}")) {
                Ok(v) => v,
                Err(e) => {
                    return Err(JobError {
                        code: "invalid_payload".to_string(),
                        message: format!("failed to parse job input payload: {e}"),
                    });
                }
            };

        let transcription_job_id = &input.transcription_job_id;

        // Check cancellation before any work begins.
        if token.is_cancelled() {
            return Err(JobError {
                code: "cancelled".to_string(),
                message: "diarisation cancelled before lookup".to_string(),
            });
        }

        // Look up the transcription job to obtain its result_payload.
        let repo = crate::job::repository::JobRepository::new(self.pool.clone());
        let transcription_job = repo
            .get(transcription_job_id)
            .await
            .map_err(|e| JobError {
                code: "job_lookup_failed".to_string(),
                message: format!("failed to look up transcription job {transcription_job_id}: {e}"),
            })?
            .ok_or_else(|| JobError {
                code: "transcription_job_not_found".to_string(),
                message: format!("transcription job {transcription_job_id} not found"),
            })?;

        // Validate the transcription job belongs to the same project.
        if transcription_job.project_id != job.project_id {
            return Err(JobError {
                code: "cross_project_reference".to_string(),
                message: format!(
                    "transcription job {transcription_job_id} belongs to project {} but diarisation job belongs to project {}",
                    transcription_job.project_id, job.project_id
                ),
            });
        }

        // Validate the transcription job is completed.
        if transcription_job.status != "completed" {
            return Err(JobError {
                code: "transcription_not_completed".to_string(),
                message: format!(
                    "transcription job {transcription_job_id} is not completed (status: {})",
                    transcription_job.status
                ),
            });
        }

        // Parse word timestamps from the transcription result_payload.
        let transcription_payload: TranscriptionResultPayload = match serde_json::from_str(
            transcription_job.result_payload.as_deref().unwrap_or("{}"),
        ) {
            Ok(v) => v,
            Err(e) => {
                return Err(JobError {
                    code: "invalid_transcription_result".to_string(),
                    message: format!(
                        "failed to parse transcription result for job {transcription_job_id}: {e}"
                    ),
                });
            }
        };

        // Build word timestamp inputs for the diarise request.
        let word_timestamps: Vec<WordTimestampInput> = transcription_payload
            .words
            .iter()
            .map(|entry| WordTimestampInput {
                segment_index: entry.segment_index,
                word_index: entry.word_index,
                start: entry.start,
                end: entry.end,
            })
            .collect();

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

        // Send the diarise request.
        let request = IpcRequest::Diarise(DiariseRequest {
            job_id: job.id.clone(),
            audio_path: input.audio_path.clone(),
            execution_mode: lease.mode().to_string(),
            word_timestamps,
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
                            "diarisation cancelled, worker cleanup failed: {cleanup_err}"
                        ),
                    });
                }
                return Err(JobError {
                    code: "cancelled".to_string(),
                    message: "diarisation cancelled".to_string(),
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
                IpcMessage::Response(IpcResponse::DiariseResult(result)) => {
                    let _ = worker.close().await;

                    // Perform deterministic word-to-speaker alignment on exclusive
                    // segments (at most one speaker per time point).
                    let aligned_words = align_words_to_speakers(
                        &transcription_payload.words,
                        &result.exclusive_segments,
                    );

                    let job_result = DiarisationJobResult {
                        status: result.status,
                        execution_mode: result.execution_mode,
                        num_speakers_detected: result.num_speakers_detected,
                        segments: aligned_words,
                    };

                    return Ok(JobResult {
                        status: "completed".to_string(),
                        payload: Some(serde_json::to_value(&job_result).map_err(|e| JobError {
                            code: "serialization_failed".to_string(),
                            message: format!("failed to serialize diarisation result: {e}"),
                        })?),
                    });
                }
                IpcMessage::Response(IpcResponse::Result(_)) => {
                    // TranscribeResult is handled by the transcription handler,
                    // not by the diarisation handler.
                    let _ = worker.terminate_and_wait().await;
                    return Err(JobError {
                        code: "unexpected_response".to_string(),
                        message: "unexpected transcription result in diarisation handler"
                            .to_string(),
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
                    // Continue reading — the worker will re-init with CPU.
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

/// Deterministic word-to-speaker alignment using interval overlap.
///
/// Never splits or modifies original transcribed words or timestamps.
/// Assigns primary_speaker, overlapping_speakers, confidence, and
/// boundary-crossing metadata as additive fields only.
fn align_words_to_speakers(
    words: &[TranscriptionWordEntry],
    speaker_segments: &[SpeakerSegment],
) -> Vec<AlignedWord> {
    let mut aligned = Vec::new();

    for word_entry in words {
        let word_start = word_entry.start;
        let word_end = word_entry.end;
        let word_duration = word_end - word_start;

        // Find all speaker segments that overlap this word.
        let mut overlaps: Vec<(f64, &SpeakerSegment)> = Vec::new();
        for speaker_seg in speaker_segments {
            let overlap_start = word_start.max(speaker_seg.start);
            let overlap_end = word_end.min(speaker_seg.end);
            if overlap_end > overlap_start {
                let overlap_duration = overlap_end - overlap_start;
                overlaps.push((overlap_duration, speaker_seg));
            }
        }

        // Sort by overlap duration descending.
        overlaps.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

        let primary_speaker = overlaps
            .first()
            .map(|(_, seg)| seg.speaker_id.clone())
            .unwrap_or_else(|| "Unknown".to_string());

        let overlapping_speakers: Vec<String> = overlaps
            .iter()
            .map(|(_, seg)| seg.speaker_id.clone())
            .collect();

        let speaker_boundary_crossing = overlaps.len() > 1;

        let speaker_confidence = overlaps.first().map(|(overlap_duration, speaker_seg)| {
            let overlap_ratio = overlap_duration / word_duration.max(0.001);
            let seg_confidence = speaker_seg.confidence.unwrap_or(1.0);
            (seg_confidence * overlap_ratio as f32).min(1.0)
        });

        aligned.push(AlignedWord {
            word: word_entry.word.clone(),
            start: word_entry.start,
            end: word_entry.end,
            probability: word_entry.probability,
            primary_speaker,
            overlapping_speakers,
            speaker_confidence,
            speaker_boundary_crossing,
        });
    }

    aligned
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::init_database;
    use uuid::Uuid;

    fn make_word(
        segment_index: u32,
        word_index: u32,
        start: f64,
        end: f64,
        word: &str,
    ) -> TranscriptionWordEntry {
        TranscriptionWordEntry {
            segment_index,
            word_index,
            start,
            end,
            word: word.to_string(),
            probability: Some(0.9),
        }
    }

    fn make_segment(id: u32, start: f64, end: f64, speaker_id: &str) -> SpeakerSegment {
        SpeakerSegment {
            id,
            start,
            end,
            speaker_id: speaker_id.to_string(),
            confidence: Some(0.95),
        }
    }

    #[test]
    fn test_align_words_no_overlap_unknown() {
        let words = vec![make_word(0, 0, 0.0, 1.0, "hello")];
        let segments = vec![make_segment(0, 2.0, 3.0, "Speaker 1")];

        let aligned = align_words_to_speakers(&words, &segments);

        assert_eq!(aligned.len(), 1);
        assert_eq!(aligned[0].primary_speaker, "Unknown");
        assert!(aligned[0].overlapping_speakers.is_empty());
        assert_eq!(aligned[0].speaker_confidence, None);
        assert!(!aligned[0].speaker_boundary_crossing);
        assert_eq!(aligned[0].word, "hello");
        assert_eq!(aligned[0].start, 0.0);
        assert_eq!(aligned[0].end, 1.0);
    }

    #[test]
    fn test_align_words_single_overlap() {
        let words = vec![make_word(0, 0, 1.0, 2.0, "hello")];
        let segments = vec![make_segment(0, 0.5, 2.5, "Speaker 1")];

        let aligned = align_words_to_speakers(&words, &segments);

        assert_eq!(aligned.len(), 1);
        assert_eq!(aligned[0].primary_speaker, "Speaker 1");
        assert_eq!(aligned[0].overlapping_speakers, vec!["Speaker 1"]);
        assert!(aligned[0].speaker_confidence.is_some());
        assert!(!aligned[0].speaker_boundary_crossing);
    }

    #[test]
    fn test_align_words_boundary_crossing() {
        let words = vec![make_word(0, 0, 1.0, 3.0, "hello")];
        let segments = vec![
            make_segment(0, 0.5, 2.0, "Speaker 1"),
            make_segment(1, 2.0, 4.0, "Speaker 2"),
        ];

        let aligned = align_words_to_speakers(&words, &segments);

        assert_eq!(aligned.len(), 1);
        // Speaker 1 has overlap 1.0 (1.0-2.0), Speaker 2 has overlap 1.0 (2.0-3.0)
        // Equal overlap — first one wins (sorted by overlap desc, then order)
        assert!(aligned[0].speaker_boundary_crossing);
        assert_eq!(aligned[0].overlapping_speakers.len(), 2);
    }

    #[test]
    fn test_align_words_preserves_original() {
        let words = vec![make_word(0, 0, 0.0, 1.0, "original")];
        let segments = vec![make_segment(0, 0.0, 1.0, "Speaker 1")];

        let aligned = align_words_to_speakers(&words, &segments);

        assert_eq!(aligned[0].word, "original");
        assert_eq!(aligned[0].start, 0.0);
        assert_eq!(aligned[0].end, 1.0);
        assert_eq!(aligned[0].probability, Some(0.9));
    }

    #[test]
    fn test_align_words_overlapping_speakers() {
        let words = vec![make_word(0, 0, 1.0, 2.0, "hello")];
        let segments = vec![
            make_segment(0, 0.5, 1.5, "Speaker 1"),
            make_segment(1, 1.0, 2.5, "Speaker 2"),
        ];

        let aligned = align_words_to_speakers(&words, &segments);

        assert_eq!(aligned.len(), 1);
        // Speaker 1 overlap: 0.5 (1.0-1.5), Speaker 2 overlap: 1.0 (1.0-2.0)
        assert_eq!(aligned[0].primary_speaker, "Speaker 2");
        assert_eq!(
            aligned[0].overlapping_speakers,
            vec!["Speaker 2", "Speaker 1"]
        );
    }

    #[test]
    fn test_align_words_empty_segments() {
        let words = vec![make_word(0, 0, 0.0, 1.0, "hello")];
        let segments = vec![];

        let aligned = align_words_to_speakers(&words, &segments);

        assert_eq!(aligned.len(), 1);
        assert_eq!(aligned[0].primary_speaker, "Unknown");
        assert!(aligned[0].overlapping_speakers.is_empty());
    }

    #[test]
    fn test_align_words_empty_words() {
        let words = vec![];
        let segments = vec![make_segment(0, 0.0, 1.0, "Speaker 1")];

        let aligned = align_words_to_speakers(&words, &segments);

        assert_eq!(aligned.len(), 0);
    }

    #[tokio::test]
    async fn test_migration_003_applies_after_existing() {
        use crate::db::init_database;
        let tmp =
            std::env::temp_dir().join(format!("clipper_migration_test_{}.db", Uuid::new_v4()));
        let pool = init_database(&tmp)
            .await
            .expect("init database with all migrations");

        // Verify all three migration schemas exist by querying table names
        let tables: Vec<String> =
            sqlx::query_scalar("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")
                .fetch_all(&pool)
                .await
                .expect("fetch table names");

        assert!(
            tables.contains(&"projects".to_string()),
            "projects table missing: {:?}",
            tables
        );
        assert!(
            tables.contains(&"clips".to_string()),
            "clips table missing: {:?}",
            tables
        );
        assert!(
            tables.contains(&"jobs".to_string()),
            "jobs table missing: {:?}",
            tables
        );
        assert!(
            tables.contains(&"speakers".to_string()),
            "speakers table missing: {:?}",
            tables
        );
        assert!(
            tables.contains(&"word_speaker_assignments".to_string()),
            "word_speaker_assignments table missing: {:?}",
            tables
        );
        assert!(
            tables.contains(&"speaker_correction_history".to_string()),
            "speaker_correction_history table missing: {:?}",
            tables
        );

        // Verify existing data remains intact - insert into projects (001) and jobs (002)
        let project_id = "test-project-1";
        sqlx::query("INSERT INTO projects (id, name, description, created_at, updated_at, rights_confirmed) VALUES (?1, ?2, NULL, ?3, ?4, 0)")
            .bind(project_id)
            .bind("Test Project")
            .bind("2026-12-26T00:00:00Z")
            .bind("2026-12-26T00:00:00Z")
            .execute(&pool)
            .await
            .expect("insert project");

        let job_id = "test-job-1";
        sqlx::query("INSERT INTO jobs (id, project_id, job_type, status, progress, created_at, updated_at, retry_count, max_retries, error, cancellation_requested, resource_requirements, input_payload, result_payload) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, NULL, ?10, NULL, NULL, NULL)")
            .bind(job_id)
            .bind(project_id)
            .bind("transcription")
            .bind("completed")
            .bind(100)
            .bind("2026-12-26T00:00:00Z")
            .bind("2026-12-26T00:00:00Z")
            .bind(0)
            .bind(3)
            .bind(0)
            .execute(&pool)
            .await
            .expect("insert job");

        // Verify project data intact
        let proj: Option<(String, String)> =
            sqlx::query_as("SELECT id, name FROM projects WHERE id = ?1")
                .bind(project_id)
                .fetch_optional(&pool)
                .await
                .expect("fetch project");
        assert_eq!(
            proj,
            Some((project_id.to_string(), "Test Project".to_string()))
        );

        // Verify job data intact
        let job: Option<(String, String, String, String)> =
            sqlx::query_as("SELECT id, project_id, job_type, status FROM jobs WHERE id = ?1")
                .bind(job_id)
                .fetch_optional(&pool)
                .await
                .expect("fetch job");
        assert_eq!(
            job,
            Some((
                job_id.to_string(),
                project_id.to_string(),
                "transcription".to_string(),
                "completed".to_string()
            ))
        );

        // Verify migration 003 tables are queryable
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM speakers")
            .fetch_one(&pool)
            .await
            .expect("count speakers");
        assert_eq!(count, 0);

        let _ = std::fs::remove_file(&tmp);
    }

    // ---------------------------------------------------------------------------
    // Speaker correction service tests
    // ---------------------------------------------------------------------------

    async fn create_test_speaker_repo(pool: &DbPool) -> SpeakerRepository {
        SpeakerRepository::new(pool.clone())
    }

    async fn insert_test_project(pool: &DbPool, id: &str, name: &str) {
        sqlx::query(
            "INSERT INTO projects (id, name, description, created_at, updated_at, rights_confirmed) VALUES (?1, ?2, NULL, ?3, ?4, 0)",
        )
        .bind(id)
        .bind(name)
        .bind("2026-12-26T00:00:00Z")
        .bind("2026-12-26T00:00:00Z")
        .execute(pool)
        .await
        .expect("insert test project");
    }

    async fn insert_test_job(
        pool: &DbPool,
        id: &str,
        project_id: &str,
        job_type: &str,
        status: &str,
    ) {
        sqlx::query(
            "INSERT INTO jobs (id, project_id, job_type, status, progress, created_at, updated_at, retry_count, max_retries, error, cancellation_requested, resource_requirements, input_payload, result_payload) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, NULL, ?10, NULL, NULL, NULL)",
        )
        .bind(id)
        .bind(project_id)
        .bind(job_type)
        .bind(status)
        .bind(0)
        .bind("2026-12-26T00:00:00Z")
        .bind("2026-12-26T00:00:00Z")
        .bind(0)
        .bind(3)
        .bind(0)
        .execute(pool)
        .await
        .expect("insert test job");
    }

    async fn insert_test_diarisation_job(pool: &DbPool, id: &str, project_id: &str) {
        insert_test_job(pool, id, project_id, "diarization", "completed").await;
    }

    #[tokio::test]
    async fn test_create_speaker_persistence() {
        let tmp = std::env::temp_dir().join(format!("clipper_speaker_test_{}.db", Uuid::new_v4()));
        let pool = init_database(&tmp).await.expect("init database");
        insert_test_project(&pool, "proj-1", "Test Project").await;

        let repo = create_test_speaker_repo(&pool).await;

        let id1 = repo
            .create("proj-1", "Speaker 1")
            .await
            .expect("create speaker 1");
        let id2 = repo
            .create("proj-1", "Speaker 2")
            .await
            .expect("create speaker 2");

        // Verify speakers exist
        let s1 = repo
            .get(&id1)
            .await
            .expect("get speaker 1")
            .expect("speaker 1 exists");
        assert_eq!(s1.name, "Speaker 1");
        assert_eq!(s1.project_id, "proj-1");
        assert_eq!(s1.is_superseded, 0);
        assert!(s1.merged_into.is_none());

        let s2 = repo
            .get(&id2)
            .await
            .expect("get speaker 2")
            .expect("speaker 2 exists");
        assert_eq!(s2.name, "Speaker 2");

        // Verify list_for_project returns both
        let speakers = repo
            .list_for_project("proj-1")
            .await
            .expect("list speakers");
        assert_eq!(speakers.len(), 2);

        // Verify list_all_for_project returns both (including none superseded yet)
        let all = repo
            .list_all_for_project("proj-1")
            .await
            .expect("list all speakers");
        assert_eq!(all.len(), 2);

        let _ = std::fs::remove_file(&tmp);
    }

    #[tokio::test]
    async fn test_create_speaker_prevents_duplicate_within_job() {
        let tmp =
            std::env::temp_dir().join(format!("clipper_speaker_dup_test_{}.db", Uuid::new_v4()));
        let pool = init_database(&tmp).await.expect("init database");
        insert_test_project(&pool, "proj-1", "Test Project").await;

        let handler = DiarizationHandler::new(pool);

        // Create same name twice — should return the same ID both times
        let ids1 = handler
            .create_speakers("proj-1", &["Speaker 1".to_string()])
            .await
            .expect("create speaker 1 first time");
        assert_eq!(ids1.len(), 1);

        let ids2 = handler
            .create_speakers("proj-1", &["Speaker 1".to_string()])
            .await
            .expect("create speaker 1 second time");
        assert_eq!(ids2.len(), 1);
        assert_eq!(ids1[0], ids2[0], "duplicate speaker should return same ID");

        let _ = std::fs::remove_file(&tmp);
    }

    #[tokio::test]
    async fn test_rename_speaker() {
        let tmp = std::env::temp_dir().join(format!("clipper_rename_test_{}.db", Uuid::new_v4()));
        let pool = init_database(&tmp).await.expect("init database");
        insert_test_project(&pool, "proj-1", "Test Project").await;

        let repo = create_test_speaker_repo(&pool).await;
        let speaker_id = repo
            .create("proj-1", "Speaker 1")
            .await
            .expect("create speaker");

        let handler = DiarizationHandler::new(pool.clone());

        // Rename the speaker
        handler
            .rename_speaker(RenameSpeakerInput {
                speaker_id: speaker_id.clone(),
                new_name: "Streamer".to_string(),
            })
            .await
            .expect("rename speaker");

        // Verify name was updated
        let s = repo
            .get(&speaker_id)
            .await
            .expect("get speaker")
            .expect("speaker exists");
        assert_eq!(s.name, "Streamer");

        // Verify history was recorded
        let history: Vec<(String, String, String)> = sqlx::query_as(
            "SELECT old_speaker_name, new_speaker_name, operation FROM speaker_correction_history WHERE speaker_id = ?1",
        )
        .bind(&speaker_id)
        .fetch_all(&pool)
        .await
        .expect("fetch history");
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].0, "Speaker 1");
        assert_eq!(history[0].1, "Streamer");
        assert_eq!(history[0].2, "rename");

        let _ = std::fs::remove_file(&tmp);
    }

    #[tokio::test]
    async fn test_rename_speaker_preserves_word_assignments() {
        let tmp = std::env::temp_dir().join(format!(
            "clipper_rename_preserve_test_{}.db",
            Uuid::new_v4()
        ));
        let pool = init_database(&tmp).await.expect("init database");
        insert_test_project(&pool, "proj-1", "Test Project").await;
        insert_test_diarisation_job(&pool, "job-1", "proj-1").await;

        let repo = create_test_speaker_repo(&pool).await;
        let speaker_id = repo
            .create("proj-1", "Speaker 1")
            .await
            .expect("create speaker");

        // Create a word assignment pointing to this speaker
        repo.upsert_word_assignment("proj-1", "job-1", 0, 0, &speaker_id, None)
            .await
            .expect("upsert word assignment");

        let handler = DiarizationHandler::new(pool.clone());

        // Rename the speaker
        handler
            .rename_speaker(RenameSpeakerInput {
                speaker_id: speaker_id.clone(),
                new_name: "Streamer".to_string(),
            })
            .await
            .expect("rename speaker");

        // Verify word assignment still points to same speaker ID
        let assignment = repo
            .get_word_assignment("job-1", 0, 0)
            .await
            .expect("get word assignment")
            .expect("assignment exists");
        assert_eq!(assignment.original_speaker_id, speaker_id);
        assert!(assignment.corrected_speaker_id.is_none());

        let _ = std::fs::remove_file(&tmp);
    }

    #[tokio::test]
    async fn test_merge_speakers_preserves_original_assignments() {
        let tmp = std::env::temp_dir().join(format!("clipper_merge_test_{}.db", Uuid::new_v4()));
        let pool = init_database(&tmp).await.expect("init database");
        insert_test_project(&pool, "proj-1", "Test Project").await;
        insert_test_diarisation_job(&pool, "job-1", "proj-1").await;

        let repo = create_test_speaker_repo(&pool).await;
        let speaker_a_id = repo
            .create("proj-1", "Speaker A")
            .await
            .expect("create speaker A");
        let speaker_b_id = repo
            .create("proj-1", "Speaker B")
            .await
            .expect("create speaker B");
        let survivor_id = repo
            .create("proj-1", "Speaker C")
            .await
            .expect("create speaker C");

        // Create word assignments pointing to A and B
        repo.upsert_word_assignment("proj-1", "job-1", 0, 0, &speaker_a_id, None)
            .await
            .expect("upsert word A");
        repo.upsert_word_assignment("proj-1", "job-1", 0, 1, &speaker_b_id, None)
            .await
            .expect("upsert word B");

        let handler = DiarizationHandler::new(pool.clone());

        // Merge A and B into C
        handler
            .merge_speakers(MergeSpeakersInput {
                speaker_a_id: speaker_a_id.clone(),
                speaker_b_id: speaker_b_id.clone(),
                survivor_id: survivor_id.clone(),
            })
            .await
            .expect("merge speakers");

        // Verify A and B are superseded
        let a = repo
            .get(&speaker_a_id)
            .await
            .expect("get speaker A")
            .expect("exists");
        assert_eq!(a.is_superseded, 1);
        assert_eq!(a.merged_into, Some(survivor_id.clone()));

        let b = repo
            .get(&speaker_b_id)
            .await
            .expect("get speaker B")
            .expect("exists");
        assert_eq!(b.is_superseded, 1);
        assert_eq!(b.merged_into, Some(survivor_id.clone()));

        // Verify word assignments still point to original speakers
        let wa = repo
            .get_word_assignment("job-1", 0, 0)
            .await
            .expect("get word A")
            .expect("exists");
        assert_eq!(wa.original_speaker_id, speaker_a_id);

        let wb = repo
            .get_word_assignment("job-1", 0, 1)
            .await
            .expect("get word B")
            .expect("exists");
        assert_eq!(wb.original_speaker_id, speaker_b_id);

        // Verify resolution follows merge chain to survivor
        let resolved_a = handler
            .resolve_speaker_for_word("job-1", 0, 0)
            .await
            .expect("resolve speaker for word A")
            .expect("resolved speaker");
        assert_eq!(resolved_a.speaker_id, survivor_id);
        assert_eq!(resolved_a.speaker_name, "Speaker C");
        assert!(!resolved_a.is_override);

        let resolved_b = handler
            .resolve_speaker_for_word("job-1", 0, 1)
            .await
            .expect("resolve speaker for word B")
            .expect("resolved speaker");
        assert_eq!(resolved_b.speaker_id, survivor_id);
        assert_eq!(resolved_b.speaker_name, "Speaker C");

        let _ = std::fs::remove_file(&tmp);
    }

    #[tokio::test]
    async fn test_merge_self_rejected() {
        let tmp =
            std::env::temp_dir().join(format!("clipper_merge_self_test_{}.db", Uuid::new_v4()));
        let pool = init_database(&tmp).await.expect("init database");
        insert_test_project(&pool, "proj-1", "Test Project").await;

        let repo = create_test_speaker_repo(&pool).await;
        let speaker_id = repo
            .create("proj-1", "Speaker 1")
            .await
            .expect("create speaker");

        let handler = DiarizationHandler::new(pool);

        let result = handler
            .merge_speakers(MergeSpeakersInput {
                speaker_a_id: speaker_id.clone(),
                speaker_b_id: speaker_id.clone(),
                survivor_id: speaker_id.clone(),
            })
            .await;

        assert!(result.is_err(), "self-merge should be rejected");
        assert_eq!(result.unwrap_err().code, "self_merge");

        let _ = std::fs::remove_file(&tmp);
    }

    #[tokio::test]
    async fn test_merge_circular_rejected() {
        let tmp =
            std::env::temp_dir().join(format!("clipper_merge_circular_test_{}.db", Uuid::new_v4()));
        let pool = init_database(&tmp).await.expect("init database");
        insert_test_project(&pool, "proj-1", "Test Project").await;

        let repo = create_test_speaker_repo(&pool).await;
        let a_id = repo
            .create("proj-1", "Speaker A")
            .await
            .expect("create speaker A");
        let b_id = repo
            .create("proj-1", "Speaker B")
            .await
            .expect("create speaker B");

        // First merge A into B (B survives)
        let handler = DiarizationHandler::new(pool.clone());
        handler
            .merge_speakers(MergeSpeakersInput {
                speaker_a_id: a_id.clone(),
                speaker_b_id: b_id.clone(),
                survivor_id: b_id.clone(),
            })
            .await
            .expect("first merge A into B");

        // Now try to merge B into A — this should fail because B is already merged into A's survivor chain
        // Actually, let's test: merge B into A where A is already merged into B — circular
        let handler2 = DiarizationHandler::new(pool.clone());
        let result = handler2
            .merge_speakers(MergeSpeakersInput {
                speaker_a_id: b_id.clone(),
                speaker_b_id: a_id.clone(),
                survivor_id: a_id.clone(),
            })
            .await;

        // B is already superseded (merged into A's survivor... wait, B is the survivor of A)
        // So B is not superseded, A is superseded and merged into B
        // Merging B into A: A is superseded → should fail with speaker_superseded
        assert!(result.is_err(), "circular merge should be rejected");
        assert_eq!(
            result.unwrap_err().code,
            "speaker_superseded",
            "should reject merging into superseded speaker"
        );

        let _ = std::fs::remove_file(&tmp);
    }

    #[tokio::test]
    async fn test_merge_cross_project_rejected() {
        let tmp =
            std::env::temp_dir().join(format!("clipper_merge_cross_test_{}.db", Uuid::new_v4()));
        let pool = init_database(&tmp).await.expect("init database");
        insert_test_project(&pool, "proj-1", "Project 1").await;
        insert_test_project(&pool, "proj-2", "Project 2").await;

        let repo = create_test_speaker_repo(&pool).await;
        let speaker_a_id = repo
            .create("proj-1", "Speaker A")
            .await
            .expect("create speaker A");
        let speaker_b_id = repo
            .create("proj-2", "Speaker B")
            .await
            .expect("create speaker B");

        let handler = DiarizationHandler::new(pool.clone());

        let result = handler
            .merge_speakers(MergeSpeakersInput {
                speaker_a_id: speaker_a_id.clone(),
                speaker_b_id: speaker_b_id.clone(),
                survivor_id: speaker_b_id.clone(),
            })
            .await;

        assert!(result.is_err(), "cross-project merge should be rejected");
        assert_eq!(result.unwrap_err().code, "cross_project_merge");

        let _ = std::fs::remove_file(&tmp);
    }

    #[tokio::test]
    async fn test_merge_superseded_speaker_rejected() {
        let tmp = std::env::temp_dir().join(format!(
            "clipper_merge_superseded_test_{}.db",
            Uuid::new_v4()
        ));
        let pool = init_database(&tmp).await.expect("init database");
        insert_test_project(&pool, "proj-1", "Test Project").await;

        let repo = create_test_speaker_repo(&pool).await;
        let a_id = repo
            .create("proj-1", "Speaker A")
            .await
            .expect("create speaker A");
        let b_id = repo
            .create("proj-1", "Speaker B")
            .await
            .expect("create speaker B");
        let c_id = repo
            .create("proj-1", "Speaker C")
            .await
            .expect("create speaker C");

        let handler = DiarizationHandler::new(pool.clone());

        // First merge A into C
        handler
            .merge_speakers(MergeSpeakersInput {
                speaker_a_id: a_id.clone(),
                speaker_b_id: b_id.clone(),
                survivor_id: c_id.clone(),
            })
            .await
            .expect("merge A into C");

        // Now try to merge A (already superseded) into C — should fail
        let handler2 = DiarizationHandler::new(pool.clone());
        let result = handler2
            .merge_speakers(MergeSpeakersInput {
                speaker_a_id: a_id.clone(),
                speaker_b_id: c_id.clone(),
                survivor_id: c_id.clone(),
            })
            .await;

        assert!(result.is_err(), "merging superseded speaker should fail");
        assert_eq!(result.unwrap_err().code, "speaker_superseded");

        let _ = std::fs::remove_file(&tmp);
    }

    #[tokio::test]
    async fn test_override_word_speaker() {
        let tmp = std::env::temp_dir().join(format!("clipper_override_test_{}.db", Uuid::new_v4()));
        let pool = init_database(&tmp).await.expect("init database");
        insert_test_project(&pool, "proj-1", "Test Project").await;
        insert_test_diarisation_job(&pool, "job-1", "proj-1").await;

        let repo = create_test_speaker_repo(&pool).await;
        let speaker_a_id = repo
            .create("proj-1", "Speaker A")
            .await
            .expect("create speaker A");
        let speaker_b_id = repo
            .create("proj-1", "Speaker B")
            .await
            .expect("create speaker B");

        // Create a word assignment pointing to A
        repo.upsert_word_assignment("proj-1", "job-1", 0, 0, &speaker_a_id, None)
            .await
            .expect("upsert word assignment");

        let handler = DiarizationHandler::new(pool.clone());

        // Override word 0 in job-1 to use Speaker B
        handler
            .override_word_speaker(OverrideWordSpeakerInput {
                job_id: "job-1".to_string(),
                segment_index: 0,
                word_index: 0,
                speaker_id: speaker_b_id.clone(),
            })
            .await
            .expect("override word speaker");

        // Verify corrected_speaker_id is set
        let assignment = repo
            .get_word_assignment("job-1", 0, 0)
            .await
            .expect("get word assignment")
            .expect("exists");
        assert_eq!(assignment.original_speaker_id, speaker_a_id);
        assert_eq!(assignment.corrected_speaker_id, Some(speaker_b_id.clone()));
        assert_eq!(assignment.version, 2);

        // Verify resolution returns the corrected speaker
        let resolved = handler
            .resolve_speaker_for_word("job-1", 0, 0)
            .await
            .expect("resolve speaker")
            .expect("resolved");
        assert_eq!(resolved.speaker_id, speaker_b_id);
        assert_eq!(resolved.speaker_name, "Speaker B");
        assert!(resolved.is_override);

        // Verify history was recorded
        let history: Vec<(String, String, String)> = sqlx::query_as(
            "SELECT old_speaker_name, new_speaker_name, operation FROM speaker_correction_history WHERE operation = 'word_override'",
        )
        .fetch_all(&pool)
        .await
        .expect("fetch history");
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].0, "Speaker A");
        assert_eq!(history[0].1, "Speaker B");
        assert_eq!(history[0].2, "word_override");

        let _ = std::fs::remove_file(&tmp);
    }

    #[tokio::test]
    async fn test_override_word_speaker_cross_project_rejected() {
        let tmp =
            std::env::temp_dir().join(format!("clipper_override_cross_test_{}.db", Uuid::new_v4()));
        let pool = init_database(&tmp).await.expect("init database");
        insert_test_project(&pool, "proj-1", "Project 1").await;
        insert_test_project(&pool, "proj-2", "Project 2").await;
        insert_test_diarisation_job(&pool, "job-1", "proj-1").await;

        let repo = create_test_speaker_repo(&pool).await;
        let speaker_b_id = repo
            .create("proj-2", "Speaker B")
            .await
            .expect("create speaker B in proj-2");

        let handler = DiarizationHandler::new(pool.clone());

        let result = handler
            .override_word_speaker(OverrideWordSpeakerInput {
                job_id: "job-1".to_string(),
                segment_index: 0,
                word_index: 0,
                speaker_id: speaker_b_id.clone(),
            })
            .await;

        assert!(result.is_err(), "cross-project override should be rejected");
        assert_eq!(result.unwrap_err().code, "cross_project_reference");

        let _ = std::fs::remove_file(&tmp);
    }

    #[tokio::test]
    async fn test_resolve_speaker_after_merge_chain() {
        let tmp =
            std::env::temp_dir().join(format!("clipper_resolve_chain_test_{}.db", Uuid::new_v4()));
        let pool = init_database(&tmp).await.expect("init database");
        insert_test_project(&pool, "proj-1", "Test Project").await;
        insert_test_diarisation_job(&pool, "job-1", "proj-1").await;

        let repo = create_test_speaker_repo(&pool).await;
        let a_id = repo
            .create("proj-1", "Speaker A")
            .await
            .expect("create speaker A");
        let b_id = repo
            .create("proj-1", "Speaker B")
            .await
            .expect("create speaker B");
        let c_id = repo
            .create("proj-1", "Speaker C")
            .await
            .expect("create speaker C");

        // Create word assignment pointing to A
        repo.upsert_word_assignment("proj-1", "job-1", 0, 0, &a_id, None)
            .await
            .expect("upsert word assignment");

        let handler = DiarizationHandler::new(pool.clone());

        // Merge A into B
        handler
            .merge_speakers(MergeSpeakersInput {
                speaker_a_id: a_id.clone(),
                speaker_b_id: b_id.clone(),
                survivor_id: b_id.clone(),
            })
            .await
            .expect("merge A into B");

        // Merge B into C
        handler
            .merge_speakers(MergeSpeakersInput {
                speaker_a_id: b_id.clone(),
                speaker_b_id: c_id.clone(),
                survivor_id: c_id.clone(),
            })
            .await
            .expect("merge B into C");

        // Resolve word 0 — should follow chain A -> B -> C
        let resolved = handler
            .resolve_speaker_for_word("job-1", 0, 0)
            .await
            .expect("resolve speaker")
            .expect("resolved");
        assert_eq!(resolved.speaker_id, c_id);
        assert_eq!(resolved.speaker_name, "Speaker C");
        assert!(!resolved.is_override);

        let _ = std::fs::remove_file(&tmp);
    }
}

/// Register all diarisation-related handlers in the given registry.
pub fn register_handlers(registry: &mut HandlerRegistry, pool: DbPool) {
    registry.register(Arc::new(DiarizationHandler::new(pool)));
}

// ---------------------------------------------------------------------------
// Speaker correction service
// ---------------------------------------------------------------------------

/// Input for creating a detected speaker.
#[derive(Debug, Clone)]
pub struct CreateSpeakerInput {
    pub project_id: String,
    pub name: String,
}

/// Input for renaming a speaker.
#[derive(Debug, Clone)]
pub struct RenameSpeakerInput {
    pub speaker_id: String,
    pub new_name: String,
}

/// Input for merging two speakers.
#[derive(Debug, Clone)]
pub struct MergeSpeakersInput {
    pub speaker_a_id: String,
    pub speaker_b_id: String,
    pub survivor_id: String,
}

/// Input for overriding an individual word's speaker.
#[derive(Debug, Clone)]
pub struct OverrideWordSpeakerInput {
    pub job_id: String,
    pub segment_index: i32,
    pub word_index: i32,
    pub speaker_id: String,
}

/// Result of resolving a word's effective speaker.
#[derive(Debug, Clone)]
pub struct ResolvedSpeaker {
    pub speaker_id: String,
    pub speaker_name: String,
    pub is_override: bool,
}

impl DiarizationHandler {
    /// Persist detected speakers from a diarisation job against the project.
    ///
    /// Prevents duplicate speaker identities within the same job by checking
    /// if a speaker with the same name already exists for the project.
    pub async fn create_speakers(
        &self,
        project_id: &str,
        speaker_names: &[String],
    ) -> Result<Vec<String>, JobError> {
        let repo = SpeakerRepository::new(self.pool.clone());
        let mut created_ids = Vec::new();

        for name in speaker_names {
            // Check for duplicate speaker name within the project
            let existing = repo
                .list_for_project(project_id)
                .await
                .map_err(|e| JobError {
                    code: "speaker_lookup_failed".to_string(),
                    message: format!("failed to list speakers for project: {e}"),
                })?;

            if existing.iter().any(|s| s.name == *name) {
                // Speaker already exists — reuse its ID
                let existing_id = existing
                    .iter()
                    .find(|s| s.name == *name)
                    .unwrap()
                    .id
                    .clone();
                created_ids.push(existing_id);
                continue;
            }

            let id = repo.create(project_id, name).await.map_err(|e| JobError {
                code: "speaker_creation_failed".to_string(),
                message: format!("failed to create speaker '{name}': {e}"),
            })?;
            created_ids.push(id);
        }

        Ok(created_ids)
    }

    /// Rename a speaker.
    ///
    /// Records old and new names in the append-only correction history.
    /// Existing word assignments are preserved — they resolve through the
    /// speaker ID, not the name.
    pub async fn rename_speaker(&self, input: RenameSpeakerInput) -> Result<(), JobError> {
        let repo = SpeakerRepository::new(self.pool.clone());

        // Get the speaker to validate it exists and get its project
        let speaker = repo
            .get(&input.speaker_id)
            .await
            .map_err(|e| JobError {
                code: "speaker_lookup_failed".to_string(),
                message: format!("failed to look up speaker: {e}"),
            })?
            .ok_or_else(|| JobError {
                code: "speaker_not_found".to_string(),
                message: format!("speaker {} not found", input.speaker_id),
            })?;

        if speaker.name == input.new_name {
            return Ok(()); // No-op if name is unchanged
        }

        let old_name = speaker.name.clone();
        let project_id = speaker.project_id.clone();

        // Execute rename and history record in a transaction
        let tx = self.pool.begin().await.map_err(|e| JobError {
            code: "transaction_failed".to_string(),
            message: format!("failed to begin transaction: {e}"),
        })?;

        repo.rename_sql(&input.speaker_id, &input.new_name)
            .await
            .map_err(|e| JobError {
                code: "speaker_rename_failed".to_string(),
                message: format!("failed to rename speaker: {e}"),
            })?;

        repo.insert_correction_history(
            &project_id,
            None,
            Some(&input.speaker_id),
            None,
            None,
            &old_name,
            &input.new_name,
            "rename",
        )
        .await
        .map_err(|e| JobError {
            code: "history_record_failed".to_string(),
            message: format!("failed to record correction history: {e}"),
        })?;

        tx.commit().await.map_err(|e| JobError {
            code: "transaction_commit_failed".to_string(),
            message: format!("failed to commit rename transaction: {e}"),
        })?;

        Ok(())
    }

    /// Merge two speakers into a survivor.
    ///
    /// Validates:
    /// - Both speakers belong to the same project
    /// - Neither speaker is self (speaker_a_id != speaker_b_id)
    /// - Neither speaker is already superseded
    /// - No circular merge chain (survivor is not transitively merged into speaker_a or speaker_b)
    ///
    /// Preserves original diarisation assignments — word_speaker_assignments
    /// keep their original_speaker_id. Resolution follows the merged_into chain.
    pub async fn merge_speakers(&self, input: MergeSpeakersInput) -> Result<(), JobError> {
        let repo = SpeakerRepository::new(self.pool.clone());

        let speaker_a = repo
            .get(&input.speaker_a_id)
            .await
            .map_err(|e| JobError {
                code: "speaker_lookup_failed".to_string(),
                message: format!("failed to look up speaker A: {e}"),
            })?
            .ok_or_else(|| JobError {
                code: "speaker_not_found".to_string(),
                message: format!("speaker {} not found", input.speaker_a_id),
            })?;

        let speaker_b = repo
            .get(&input.speaker_b_id)
            .await
            .map_err(|e| JobError {
                code: "speaker_lookup_failed".to_string(),
                message: format!("failed to look up speaker B: {e}"),
            })?
            .ok_or_else(|| JobError {
                code: "speaker_not_found".to_string(),
                message: format!("speaker {} not found", input.speaker_b_id),
            })?;

        // Validate same project
        if speaker_a.project_id != speaker_b.project_id {
            return Err(JobError {
                code: "cross_project_merge".to_string(),
                message: format!(
                    "cannot merge speakers from different projects: {} vs {}",
                    speaker_a.project_id, speaker_b.project_id
                ),
            });
        }

        // Validate not self-merge
        if input.speaker_a_id == input.speaker_b_id {
            return Err(JobError {
                code: "self_merge".to_string(),
                message: "cannot merge a speaker with itself".to_string(),
            });
        }

        // Validate neither speaker is already superseded
        if speaker_a.is_superseded == 1 {
            return Err(JobError {
                code: "speaker_superseded".to_string(),
                message: format!("speaker {} is already superseded", input.speaker_a_id),
            });
        }
        if speaker_b.is_superseded == 1 {
            return Err(JobError {
                code: "speaker_superseded".to_string(),
                message: format!("speaker {} is already superseded", input.speaker_b_id),
            });
        }

        // Validate survivor exists and belongs to same project
        let survivor = repo
            .get(&input.survivor_id)
            .await
            .map_err(|e| JobError {
                code: "speaker_lookup_failed".to_string(),
                message: format!("failed to look up survivor speaker: {e}"),
            })?
            .ok_or_else(|| JobError {
                code: "speaker_not_found".to_string(),
                message: format!("survivor speaker {} not found", input.survivor_id),
            })?;

        if survivor.project_id != speaker_a.project_id {
            return Err(JobError {
                code: "cross_project_merge".to_string(),
                message: "survivor speaker belongs to a different project".to_string(),
            });
        }

        if survivor.is_superseded == 1 {
            return Err(JobError {
                code: "speaker_superseded".to_string(),
                message: format!(
                    "survivor speaker {} is already superseded",
                    input.survivor_id
                ),
            });
        }

        // Check for circular merge: survivor must not be transitively merged into speaker_a or speaker_b
        let mut current = Some(input.survivor_id.clone());
        let mut visited = std::collections::HashSet::new();
        while let Some(id) = current {
            if !visited.insert(id.clone()) {
                break; // Already visited — this shouldn't happen with proper chain
            }
            let next = repo
                .get(&id)
                .await
                .map_err(|e| JobError {
                    code: "speaker_lookup_failed".to_string(),
                    message: format!("failed to look up speaker {id}: {e}"),
                })?
                .and_then(|s| s.merged_into);
            if let Some(next_id) = &next
                && (next_id == &input.speaker_a_id || next_id == &input.speaker_b_id)
            {
                return Err(JobError {
                    code: "circular_merge".to_string(),
                    message: format!(
                        "merging speakers {} and {} into {} would create a circular chain",
                        input.speaker_a_id, input.speaker_b_id, input.survivor_id
                    ),
                });
            }
            current = next;
        }

        let project_id = speaker_a.project_id.clone();
        let name_a = speaker_a.name.clone();
        let name_b = speaker_b.name.clone();
        let survivor_name = survivor.name.clone();

        // Execute merge in a transaction
        let tx = self.pool.begin().await.map_err(|e| JobError {
            code: "transaction_failed".to_string(),
            message: format!("failed to begin transaction: {e}"),
        })?;

        // Mark speaker A as superseded (unless it's the survivor)
        if input.speaker_a_id != input.survivor_id {
            repo.mark_superseded(&input.speaker_a_id, &input.survivor_id)
                .await
                .map_err(|e| JobError {
                    code: "speaker_merge_failed".to_string(),
                    message: format!("failed to supersede speaker A: {e}"),
                })?;
        }

        // Mark speaker B as superseded (unless it's the survivor)
        if input.speaker_b_id != input.survivor_id {
            repo.mark_superseded(&input.speaker_b_id, &input.survivor_id)
                .await
                .map_err(|e| JobError {
                    code: "speaker_merge_failed".to_string(),
                    message: format!("failed to supersede speaker B: {e}"),
                })?;
        }

        // Record history for both merges
        repo.insert_correction_history(
            &project_id,
            None,
            Some(&input.speaker_a_id),
            None,
            None,
            &name_a,
            &survivor_name,
            "merge",
        )
        .await
        .map_err(|e| JobError {
            code: "history_record_failed".to_string(),
            message: format!("failed to record correction history for speaker A: {e}"),
        })?;

        repo.insert_correction_history(
            &project_id,
            None,
            Some(&input.speaker_b_id),
            None,
            None,
            &name_b,
            &survivor_name,
            "merge",
        )
        .await
        .map_err(|e| JobError {
            code: "history_record_failed".to_string(),
            message: format!("failed to record correction history for speaker B: {e}"),
        })?;

        tx.commit().await.map_err(|e| JobError {
            code: "transaction_commit_failed".to_string(),
            message: format!("failed to commit merge transaction: {e}"),
        })?;

        Ok(())
    }

    /// Override an individual word's speaker assignment.
    ///
    /// Validates that the target speaker belongs to the same project as the job.
    /// Preserves the original speaker assignment in original_speaker_id.
    pub async fn override_word_speaker(
        &self,
        input: OverrideWordSpeakerInput,
    ) -> Result<(), JobError> {
        let repo = SpeakerRepository::new(self.pool.clone());

        // Validate the target speaker belongs to the same project as the job
        let speaker = repo
            .get(&input.speaker_id)
            .await
            .map_err(|e| JobError {
                code: "speaker_lookup_failed".to_string(),
                message: format!("failed to look up speaker: {e}"),
            })?
            .ok_or_else(|| JobError {
                code: "speaker_not_found".to_string(),
                message: format!("speaker {} not found", input.speaker_id),
            })?;

        // Get the job to validate project membership
        let job_repo = crate::job::repository::JobRepository::new(self.pool.clone());
        let job = job_repo
            .get(&input.job_id)
            .await
            .map_err(|e| JobError {
                code: "job_lookup_failed".to_string(),
                message: format!("failed to look up job: {e}"),
            })?
            .ok_or_else(|| JobError {
                code: "job_not_found".to_string(),
                message: format!("job {} not found", input.job_id),
            })?;

        if speaker.project_id != job.project_id {
            return Err(JobError {
                code: "cross_project_reference".to_string(),
                message: format!(
                    "speaker {} belongs to project {} but job {} belongs to project {}",
                    input.speaker_id, speaker.project_id, input.job_id, job.project_id
                ),
            });
        }

        // Get the existing word assignment (if any)
        let existing = repo
            .get_word_assignment(&input.job_id, input.segment_index, input.word_index)
            .await
            .map_err(|e| JobError {
                code: "word_lookup_failed".to_string(),
                message: format!("failed to look up word assignment: {e}"),
            })?;

        // Get old speaker name for history
        let old_speaker_name = match &existing {
            Some(a) => {
                let speaker_id = a
                    .corrected_speaker_id
                    .as_deref()
                    .unwrap_or(&a.original_speaker_id);
                match repo.get(speaker_id).await {
                    Ok(Some(s)) => s.name,
                    Ok(None) => speaker_id.to_string(),
                    Err(_) => speaker_id.to_string(),
                }
            }
            None => "Unknown".to_string(),
        };

        let new_speaker_name = speaker.name.clone();

        // Upsert the word assignment
        repo.upsert_word_assignment(
            &job.project_id,
            &input.job_id,
            input.segment_index,
            input.word_index,
            &existing
                .map(|a| a.original_speaker_id)
                .unwrap_or_else(|| input.speaker_id.clone()),
            Some(&input.speaker_id),
        )
        .await
        .map_err(|e| JobError {
            code: "word_override_failed".to_string(),
            message: format!("failed to override word speaker: {e}"),
        })?;

        // Record history
        repo.insert_correction_history(
            &job.project_id,
            Some(&input.job_id),
            Some(&input.speaker_id),
            Some(input.segment_index),
            Some(input.word_index),
            &old_speaker_name,
            &new_speaker_name,
            "word_override",
        )
        .await
        .map_err(|e| JobError {
            code: "history_record_failed".to_string(),
            message: format!("failed to record correction history: {e}"),
        })?;

        Ok(())
    }

    /// Resolve the effective speaker identity for a word.
    ///
    /// Resolution chain:
    /// 1. If corrected_speaker_id is set, resolve that speaker (following merged_into chain)
    /// 2. Otherwise, resolve original_speaker_id (following merged_into chain)
    /// 3. If the speaker is superseded, follow merged_into recursively
    pub async fn resolve_speaker_for_word(
        &self,
        job_id: &str,
        segment_index: i32,
        word_index: i32,
    ) -> Result<Option<ResolvedSpeaker>, JobError> {
        let repo = SpeakerRepository::new(self.pool.clone());

        let assignment = repo
            .get_word_assignment(job_id, segment_index, word_index)
            .await
            .map_err(|e| JobError {
                code: "word_lookup_failed".to_string(),
                message: format!("failed to look up word assignment: {e}"),
            })?;

        let Some(assignment) = assignment else {
            return Ok(None);
        };

        // Determine which speaker ID to resolve
        let speaker_id = assignment
            .corrected_speaker_id
            .as_deref()
            .unwrap_or(&assignment.original_speaker_id);

        let is_override = assignment.corrected_speaker_id.is_some();

        // Resolve through merged_into chain
        let mut current_id = speaker_id.to_string();
        let mut visited = std::collections::HashSet::new();
        let mut final_speaker = None;

        for _ in 0..100 {
            // Prevent infinite loops
            if !visited.insert(current_id.clone()) {
                break;
            }

            let speaker = repo.get(&current_id).await.map_err(|e| JobError {
                code: "speaker_lookup_failed".to_string(),
                message: format!("failed to look up speaker {current_id}: {e}"),
            })?;

            match speaker {
                Some(s) if s.is_superseded == 0 => {
                    final_speaker = Some(s);
                    break;
                }
                Some(s) if s.is_superseded == 1 => {
                    match &s.merged_into {
                        Some(next_id) => current_id = next_id.clone(),
                        None => {
                            // Superseded but no merge target — use this speaker
                            final_speaker = Some(s);
                            break;
                        }
                    }
                }
                Some(_) => break, // Unexpected is_superseded value — stop
                None => break,
            }
        }

        let speaker = final_speaker.ok_or_else(|| JobError {
            code: "speaker_resolution_failed".to_string(),
            message: "failed to resolve speaker through merge chain".to_string(),
        })?;

        Ok(Some(ResolvedSpeaker {
            speaker_id: speaker.id,
            speaker_name: speaker.name,
            is_override,
        }))
    }
}
