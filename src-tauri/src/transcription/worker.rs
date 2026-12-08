//! Management of the Python transcription worker subprocess.
//!
//! Spawns the worker, sends IPC requests over stdin, and reads responses from stdout.
//! The worker process is killed on drop if not explicitly closed.

use crate::transcription::ipc::*;
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

/// A managed Python transcription worker subprocess.
pub struct TranscriptionWorker {
    child: Option<Child>,
    stdin: Option<ChildStdin>,
    stdout: Option<BufReader<ChildStdout>>,
}

impl TranscriptionWorker {
    /// Spawn the Python worker process.
    pub async fn spawn() -> Result<Self, String> {
        let python = std::env::var("CLIPPER_PYTHON").unwrap_or_else(|_| "python3".to_string());
        let worker_path = std::env::var("CLIPPER_WORKER_PY").unwrap_or_else(|_| {
            if let Ok(manifest_dir) = std::env::var("CARGO_MANIFEST_DIR") {
                std::path::Path::new(&manifest_dir)
                    .join("../workers/python/transcribe_worker.py")
                    .to_string_lossy()
                    .to_string()
            } else {
                "workers/python/transcribe_worker.py".to_string()
            }
        });

        let mut child = Command::new(&python)
            .arg(&worker_path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("failed to spawn Python worker ({python}): {e}"))?;

        // Discard stderr in a background task so the worker never blocks on it.
        if let Some(stderr) = child.stderr.take() {
            let reader = BufReader::new(stderr);
            tokio::spawn(async move {
                let mut reader = reader;
                while let Ok(n) = reader.read_line(&mut String::new()).await {
                    if n == 0 {
                        break; // EOF
                    }
                    // discard stderr diagnostics
                }
            });
        }

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "failed to take worker stdin".to_string())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "failed to take worker stdout".to_string())?;
        let stdout_reader = BufReader::new(stdout);

        Ok(Self {
            child: Some(child),
            stdin: Some(stdin),
            stdout: Some(stdout_reader),
        })
    }

    /// Send a request and wait for a structured response.
    pub async fn send_request(&mut self, request: IpcRequest) -> Result<IpcResponse, String> {
        let stdin = self
            .stdin
            .as_mut()
            .ok_or_else(|| "worker stdin not available".to_string())?;
        let stdout = self
            .stdout
            .as_mut()
            .ok_or_else(|| "worker stdout not available".to_string())?;

        let message = IpcMessage::Request(request);
        let line =
            serialize_message(&message).map_err(|e| format!("failed to serialize request: {e}"))?;
        stdin
            .write_all(line.as_bytes())
            .await
            .map_err(|e| format!("failed to write request: {e}"))?;
        stdin
            .write_all(b"\n")
            .await
            .map_err(|e| format!("failed to write newline: {e}"))?;
        stdin
            .flush()
            .await
            .map_err(|e| format!("failed to flush stdin: {e}"))?;

        let mut response_line = String::new();
        stdout
            .read_line(&mut response_line)
            .await
            .map_err(|e| format!("failed to read response: {e}"))?;

        if response_line.trim().is_empty() {
            return Err("worker closed connection without response".to_string());
        }

        let envelope: IpcMessage = deserialize_message(&response_line)
            .map_err(|e| format!("failed to parse response JSON: {e}"))?;

        match envelope {
            IpcMessage::Response(response) => Ok(response),
            IpcMessage::Request(_) => {
                Err("worker sent a request instead of a response".to_string())
            }
        }
    }

    /// Gracefully close the worker: signal EOF on stdin and wait for exit.
    pub async fn close(&mut self) -> Result<(), String> {
        // Close stdin to signal EOF to the worker.
        self.stdin.take();

        if let Some(mut child) = self.child.take() {
            let status = child
                .wait()
                .await
                .map_err(|e| format!("failed to wait for worker: {e}"))?;
            if !status.success() {
                return Err(format!("worker exited with non-zero status: {status}"));
            }
        }

        Ok(())
    }

    /// Force-kill the worker process without waiting for a clean exit.
    pub fn kill(&mut self) {
        if let Some(child) = self.child.take() {
            let pid = child.id().expect("worker process has a valid PID");
            // Release the child handle so the OS can reap it after kill.
            drop(child);
            // Kill by PID using platform-specific command (synchronous, no async needed).
            if cfg!(target_os = "windows") {
                let _ = std::process::Command::new("taskkill")
                    .args(["/F", "/PID", &pid.to_string()])
                    .status();
            } else {
                let _ = std::process::Command::new("kill")
                    .args(["-9", &pid.to_string()])
                    .status();
            }
        }
    }
}

impl Drop for TranscriptionWorker {
    fn drop(&mut self) {
        // Kill the worker if it hasn't been explicitly closed.
        if self.child.is_some() {
            self.kill();
        }
    }
}

/// Test-only helpers for raw IPC access.
#[cfg(test)]
impl TranscriptionWorker {
    /// Send raw bytes to the worker's stdin (for testing malformed input handling).
    pub async fn send_raw(&mut self, bytes: &[u8]) -> Result<(), String> {
        let stdin = self
            .stdin
            .as_mut()
            .ok_or_else(|| "stdin not available".to_string())?;
        stdin
            .write_all(bytes)
            .await
            .map_err(|e| format!("failed to write raw bytes: {e}"))?;
        stdin
            .flush()
            .await
            .map_err(|e| format!("failed to flush: {e}"))?;
        Ok(())
    }

    /// Read a raw line from the worker's stdout (for testing).
    pub async fn read_raw_line(&mut self) -> Result<String, String> {
        let stdout = self
            .stdout
            .as_mut()
            .ok_or_else(|| "stdout not available".to_string())?;
        let mut line = String::new();
        stdout
            .read_line(&mut line)
            .await
            .map_err(|e| format!("failed to read line: {e}"))?;
        Ok(line)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Check if a real Python interpreter is available on PATH.
    ///
    /// On Windows, `python3`/`python` may be a Store app-execution alias that
    /// spawns but is not a usable interpreter. Validate by checking exit status
    /// and output content.
    fn python_available() -> bool {
        for cmd in ["python3", "python"] {
            if let Ok(output) = std::process::Command::new(cmd).arg("--version").output() {
                let stdout = String::from_utf8_lossy(&output.stdout);
                let stderr = String::from_utf8_lossy(&output.stderr);
                if output.status.success()
                    && (stdout.starts_with("Python ") || stderr.starts_with("Python "))
                {
                    return true;
                }
            }
        }
        false
    }

    #[tokio::test]
    async fn test_echo_round_trip() {
        if !python_available() {
            eprintln!("skipping test_echo_round_trip: python3/python not found on PATH");
            return;
        }
        let mut worker = TranscriptionWorker::spawn()
            .await
            .expect("worker should spawn");

        let response = worker
            .send_request(IpcRequest::Echo(EchoRequest {
                message: "hello world".to_string(),
            }))
            .await
            .expect("echo should succeed");

        match response {
            IpcResponse::Echo(echo) => {
                assert_eq!(echo.message, "hello world");
                assert!(echo.echoed);
            }
            other => panic!("expected echo response, got {other:?}"),
        }

        worker.close().await.expect("worker should close cleanly");
    }

    #[tokio::test]
    async fn test_worker_handles_malformed_input() {
        if !python_available() {
            eprintln!(
                "skipping test_worker_handles_malformed_input: python3/python not found on PATH"
            );
            return;
        }
        let mut worker = TranscriptionWorker::spawn()
            .await
            .expect("worker should spawn");

        // Send invalid JSON directly to stdin.
        worker
            .send_raw(b"{not valid json\n")
            .await
            .expect("raw write should succeed");

        // The worker should respond with an error message, not crash.
        let line = worker
            .read_raw_line()
            .await
            .expect("should receive a response");
        let envelope: IpcMessage =
            serde_json::from_str(&line).expect("response should be valid JSON");

        match envelope {
            IpcMessage::Response(IpcResponse::Error { .. }) => {
                // Expected: worker handled malformed input gracefully.
            }
            other => panic!("expected error response, got {other:?}"),
        }

        worker.close().await.expect("worker should close cleanly");
    }

    #[tokio::test]
    async fn test_worker_termination_on_kill() {
        if !python_available() {
            eprintln!("skipping test_worker_termination_on_kill: python3/python not found on PATH");
            return;
        }
        let mut worker = TranscriptionWorker::spawn()
            .await
            .expect("worker should spawn");
        worker.kill();
        // After kill, dropping the worker should not panic.
    }

    #[tokio::test]
    async fn test_multiple_echo_requests() {
        if !python_available() {
            eprintln!("skipping test_multiple_echo_requests: python3/python not found on PATH");
            return;
        }
        let mut worker = TranscriptionWorker::spawn()
            .await
            .expect("worker should spawn");

        for i in 0..3 {
            let response = worker
                .send_request(IpcRequest::Echo(EchoRequest {
                    message: format!("msg-{i}"),
                }))
                .await
                .expect("echo should succeed");

            match response {
                IpcResponse::Echo(echo) => {
                    assert_eq!(echo.message, format!("msg-{i}"));
                    assert!(echo.echoed);
                }
                other => panic!("expected echo response, got {other:?}"),
            }
        }

        worker.close().await.expect("worker should close cleanly");
    }
}
