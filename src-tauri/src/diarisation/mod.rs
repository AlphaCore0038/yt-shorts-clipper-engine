//! Diarisation module — IPC types and handler for speaker diarisation jobs.
//!
//! Reuses the existing [`crate::transcription::worker::TranscriptionWorker`]
//! subprocess infrastructure; no second subprocess framework is created.
//! Real diarisation model inference is NOT implemented — a model selection
//! prerequisite must be resolved first.

pub mod handler;
