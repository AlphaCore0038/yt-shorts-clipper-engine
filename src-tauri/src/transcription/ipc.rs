//! JSON-over-stdio IPC protocol between the Rust backend and the Python transcription worker.
//!
//! Every message is a single JSON object written to stdout/stdin as a newline-delimited line.
//! Stdout is reserved exclusively for structured IPC messages; all diagnostics go to stderr.

use serde::{Deserialize, Serialize};

/// Top-level IPC envelope, distinguishing requests (Rust -> Python) from responses (Python -> Rust).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload", rename_all = "lowercase")]
pub enum IpcMessage {
    Request(IpcRequest),
    Response(IpcResponse),
}

/// Requests that Rust can send to the Python worker.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", content = "data", rename_all = "lowercase")]
pub enum IpcRequest {
    /// Connectivity check.
    Echo(EchoRequest),
    /// Transcribe an audio file.
    Transcribe(TranscribeRequest),
    /// Cancel an in-progress transcription.
    Cancel(CancelRequest),
    /// Diarise an audio file (speaker segmentation).
    Diarise(DiariseRequest),
    /// Execution mode change request — sent by the Python worker to request a
    /// switch from GPU to CPU inference.
    ExecutionModeChange(ExecutionModeChangeRequest),
}

/// Responses that the Python worker sends back to Rust.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", content = "data", rename_all = "lowercase")]
pub enum IpcResponse {
    /// Echo reply.
    Echo(EchoResponse),
    /// Progress event during transcription.
    Progress(ProgressEvent),
    /// Final transcription result.
    Result(TranscribeResult),
    /// Worker error.
    Error(WorkerError),
    /// Response to an ExecutionModeChange request.
    ExecutionModeChanged {
        job_id: String,
        request_id: u64,
        accepted: bool,
        error: Option<String>,
    },
    /// Diarisation result — speaker segments aligned to audio timeline.
    DiariseResult(DiariseResult),
}

/// Echo request payload.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EchoRequest {
    pub message: String,
}

/// Echo response payload.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EchoResponse {
    pub message: String,
    pub echoed: bool,
}

/// Transcribe request payload.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranscribeRequest {
    pub job_id: String,
    pub audio_path: String,
    pub language: Option<String>,
    pub model: Option<String>,
    pub execution_mode: String,
}

/// Cancel request payload.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CancelRequest {
    pub job_id: String,
}

/// Execution mode change request — sent by the Python worker to request a
/// switch from GPU to CPU inference.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutionModeChangeRequest {
    pub job_id: String,
    pub request_id: u64,
    pub requested_mode: String,
}

/// Progress event payload.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProgressEvent {
    pub job_id: String,
    pub progress: u8,
    pub detail: Option<String>,
}

/// Final transcription result payload.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranscribeResult {
    pub job_id: String,
    pub status: String,
    pub execution_mode: String,
    pub language: String,
    pub language_probability: f32,
    pub duration: f64,
    pub segments: Vec<Segment>,
}

/// A single transcription segment.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Segment {
    pub id: u32,
    pub start: f64,
    pub end: f64,
    pub text: String,
    pub words: Vec<Word>,
}

/// A single word-level timestamp entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Word {
    pub start: f64,
    pub end: f64,
    pub word: String,
    pub probability: Option<f32>,
}

/// A single speaker segment produced by diarisation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpeakerSegment {
    pub id: u32,
    pub start: f64,
    pub end: f64,
    pub speaker_id: String,
    pub confidence: Option<f32>,
}

/// Diarisation request — sent by Rust to the Python worker.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiariseRequest {
    pub job_id: String,
    pub audio_path: String,
    pub execution_mode: String,
    pub word_timestamps: Vec<WordTimestampInput>,
}

/// A word timestamp as input to diarisation (from transcription result).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WordTimestampInput {
    pub segment_index: u32,
    pub word_index: u32,
    pub start: f64,
    pub end: f64,
}

/// Diarisation result — speaker segments returned by the Python worker.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiariseResult {
    pub job_id: String,
    pub status: String,
    pub execution_mode: String,
    pub segments: Vec<SpeakerSegment>,
    pub exclusive_segments: Vec<SpeakerSegment>,
    pub num_speakers_detected: u32,
}

/// Worker error payload.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkerError {
    pub code: String,
    pub message: String,
}

/// Serialize an IPC message to a JSON string (one line, no trailing newline).
pub fn serialize_message(message: &IpcMessage) -> Result<String, serde_json::Error> {
    serde_json::to_string(message)
}

/// Deserialize an IPC message from a JSON string.
pub fn deserialize_message(line: &str) -> Result<IpcMessage, serde_json::Error> {
    serde_json::from_str(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_echo_request_serialization() {
        let request = IpcRequest::Echo(EchoRequest {
            message: "hello".to_string(),
        });
        let message = IpcMessage::Request(request);
        let json = serialize_message(&message).unwrap();

        assert!(json.contains("\"type\":\"request\""));
        assert!(json.contains("\"kind\":\"echo\""));
        assert!(json.contains("\"message\":\"hello\""));

        // Round-trip
        let deserialized: IpcMessage = deserialize_message(&json).unwrap();
        match deserialized {
            IpcMessage::Request(IpcRequest::Echo(e)) => {
                assert_eq!(e.message, "hello");
            }
            _ => panic!("expected echo request"),
        }
    }

    #[test]
    fn test_error_response_serialization() {
        let error = WorkerError {
            code: "test_error".to_string(),
            message: "something went wrong".to_string(),
        };
        let response = IpcResponse::Error(error);
        let message = IpcMessage::Response(response);
        let json = serialize_message(&message).unwrap();

        assert!(json.contains("\"type\":\"response\""));
        assert!(json.contains("\"kind\":\"error\""));
        assert!(json.contains("\"code\":\"test_error\""));

        let deserialized: IpcMessage = deserialize_message(&json).unwrap();
        match deserialized {
            IpcMessage::Response(IpcResponse::Error(e)) => {
                assert_eq!(e.code, "test_error");
                assert_eq!(e.message, "something went wrong");
            }
            _ => panic!("expected error response"),
        }
    }

    #[test]
    fn test_deserialize_malformed_json() {
        let result = deserialize_message("not valid json");
        assert!(result.is_err());
    }

    #[test]
    fn test_deserialize_empty_string() {
        let result = deserialize_message("");
        assert!(result.is_err());
    }

    #[test]
    fn test_all_request_kinds_serialize() {
        let kinds = vec![
            IpcMessage::Request(IpcRequest::Echo(EchoRequest {
                message: "x".to_string(),
            })),
            IpcMessage::Request(IpcRequest::Transcribe(TranscribeRequest {
                job_id: "job-1".to_string(),
                audio_path: "/tmp/audio.wav".to_string(),
                language: Some("en".to_string()),
                model: None,
                execution_mode: "gpu".to_string(),
            })),
            IpcMessage::Request(IpcRequest::Cancel(CancelRequest {
                job_id: "job-1".to_string(),
            })),
            IpcMessage::Request(IpcRequest::ExecutionModeChange(
                ExecutionModeChangeRequest {
                    job_id: "job-1".to_string(),
                    request_id: 1,
                    requested_mode: "cpu".to_string(),
                },
            )),
            IpcMessage::Request(IpcRequest::Diarise(DiariseRequest {
                job_id: "job-1".to_string(),
                audio_path: "/tmp/audio.wav".to_string(),
                execution_mode: "gpu".to_string(),
                word_timestamps: vec![],
            })),
        ];

        for message in kinds {
            let json = serialize_message(&message).unwrap();
            let deserialized: IpcMessage = deserialize_message(&json).unwrap();
            assert_eq!(format!("{message:?}"), format!("{deserialized:?}"));
        }
    }

    #[test]
    fn test_all_response_kinds_serialize() {
        let kinds = vec![
            IpcMessage::Response(IpcResponse::Echo(EchoResponse {
                message: "x".to_string(),
                echoed: true,
            })),
            IpcMessage::Response(IpcResponse::Progress(ProgressEvent {
                job_id: "job-1".to_string(),
                progress: 50,
                detail: Some("processing".to_string()),
            })),
            IpcMessage::Response(IpcResponse::Result(TranscribeResult {
                job_id: "job-1".to_string(),
                status: "completed".to_string(),
                execution_mode: "gpu".to_string(),
                language: "en".to_string(),
                language_probability: 0.99,
                duration: 10.0,
                segments: vec![],
            })),
            IpcMessage::Response(IpcResponse::Error(WorkerError {
                code: "e".to_string(),
                message: "m".to_string(),
            })),
            IpcMessage::Response(IpcResponse::ExecutionModeChanged {
                job_id: "job-1".to_string(),
                request_id: 1,
                accepted: true,
                error: None,
            }),
            IpcMessage::Response(IpcResponse::DiariseResult(DiariseResult {
                job_id: "job-1".to_string(),
                status: "completed".to_string(),
                execution_mode: "cpu".to_string(),
                segments: vec![],
                exclusive_segments: vec![],
                num_speakers_detected: 2,
            })),
        ];

        for message in kinds {
            let json = serialize_message(&message).unwrap();
            let deserialized: IpcMessage = deserialize_message(&json).unwrap();
            assert_eq!(format!("{message:?}"), format!("{deserialized:?}"));
        }
    }
}
