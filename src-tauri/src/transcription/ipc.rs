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
    /// Transcribe an audio file (future slice).
    Transcribe(TranscribeRequest),
    /// Cancel an in-progress transcription (future slice).
    Cancel(CancelRequest),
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

/// Transcribe request payload (future slice).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranscribeRequest {
    pub job_id: String,
    pub audio_path: String,
    pub language: Option<String>,
}

/// Cancel request payload (future slice).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CancelRequest {
    pub job_id: String,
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
            })),
            IpcMessage::Request(IpcRequest::Cancel(CancelRequest {
                job_id: "job-1".to_string(),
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
            })),
            IpcMessage::Response(IpcResponse::Error(WorkerError {
                code: "e".to_string(),
                message: "m".to_string(),
            })),
        ];

        for message in kinds {
            let json = serialize_message(&message).unwrap();
            let deserialized: IpcMessage = deserialize_message(&json).unwrap();
            assert_eq!(format!("{message:?}"), format!("{deserialized:?}"));
        }
    }
}
