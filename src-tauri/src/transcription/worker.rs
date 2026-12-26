//! Management of the Python transcription worker subprocess.
//!
//! Spawns the worker, sends IPC requests over stdin, and reads responses from stdout.
//! The worker process is killed on drop if not explicitly closed.

use crate::transcription::ipc::*;
use std::pin::Pin;
use std::process::Stdio as StdStdio;
use std::time::Duration;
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
            .stdin(StdStdio::piped())
            .stdout(StdStdio::piped())
            .stderr(StdStdio::piped())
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

    /// Send a transcription request and read multiple responses from the same stdout stream.
    ///
    /// Sends the request once, then loops reading newline-delimited JSON IPC messages
    /// from stdout. Each `ProgressEvent` is passed to the `on_progress` callback.
    /// Returns only when a terminal `TranscribeResult` or `WorkerError` is received.
    pub async fn send_transcribe_request_with_progress(
        &mut self,
        request: IpcRequest,
        mut on_progress: Box<
            dyn FnMut(&ProgressEvent) -> Pin<Box<dyn Future<Output = Result<(), String>> + Send>>
                + Send,
        >,
    ) -> Result<IpcResponse, String> {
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

        loop {
            let mut response_line = String::new();
            stdout
                .read_line(&mut response_line)
                .await
                .map_err(|e| format!("failed to read response: {e}"))?;

            if response_line.trim().is_empty() {
                return Err("worker closed connection without terminal response".to_string());
            }

            let envelope: IpcMessage = deserialize_message(&response_line)
                .map_err(|e| format!("failed to parse response JSON: {e}"))?;

            match envelope {
                IpcMessage::Response(IpcResponse::Progress(progress)) => {
                    on_progress(&progress).await?;
                    continue; // Keep reading for more responses
                }
                IpcMessage::Response(IpcResponse::Result(result)) => {
                    return Ok(IpcResponse::Result(result));
                }
                IpcMessage::Response(IpcResponse::Error(error)) => {
                    return Ok(IpcResponse::Error(error));
                }
                IpcMessage::Response(IpcResponse::Echo(_)) => {
                    return Err("worker sent unexpected echo response".to_string());
                }
                IpcMessage::Response(IpcResponse::ExecutionModeChanged { .. }) => {
                    // The worker is informing us of a mode change; this method
                    // doesn't handle mode changes, so skip this message and
                    // continue reading.
                    continue;
                }
                IpcMessage::Response(IpcResponse::DiariseResult(_)) => {
                    // DiariseResult is handled by the diarisation handler,
                    // not by send_transcribe_request_with_progress.
                    continue;
                }
                IpcMessage::Request(_) => {
                    return Err("worker sent a request instead of a response".to_string());
                }
            }
        }
    }

    /// Send a single IPC request to the worker.
    ///
    /// Does not read a response; use [`read_response`] to receive it.
    pub async fn send_request(&mut self, request: IpcRequest) -> Result<(), String> {
        let stdin = self
            .stdin
            .as_mut()
            .ok_or_else(|| "worker stdin not available".to_string())?;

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
        Ok(())
    }

    /// Read a single IPC response from the worker's stdout.
    pub async fn read_response(&mut self) -> Result<IpcResponse, String> {
        let stdout = self
            .stdout
            .as_mut()
            .ok_or_else(|| "worker stdout not available".to_string())?;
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

    /// Read a single IPC message (request or response) from the worker's stdout.
    pub async fn read_message(&mut self) -> Result<IpcMessage, String> {
        let stdout = self
            .stdout
            .as_mut()
            .ok_or_else(|| "worker stdout not available".to_string())?;
        let mut line = String::new();
        stdout
            .read_line(&mut line)
            .await
            .map_err(|e| format!("failed to read message: {e}"))?;

        if line.trim().is_empty() {
            return Err("worker closed connection without message".to_string());
        }

        deserialize_message(&line).map_err(|e| format!("failed to parse message JSON: {e}"))
    }

    /// Send a single IPC response to the worker.
    pub async fn send_response(&mut self, response: IpcResponse) -> Result<(), String> {
        let stdin = self
            .stdin
            .as_mut()
            .ok_or_else(|| "worker stdin not available".to_string())?;

        let message = IpcMessage::Response(response);
        let line = serialize_message(&message)
            .map_err(|e| format!("failed to serialize response: {e}"))?;
        stdin
            .write_all(line.as_bytes())
            .await
            .map_err(|e| format!("failed to write response: {e}"))?;
        stdin
            .write_all(b"\n")
            .await
            .map_err(|e| format!("failed to write newline: {e}"))?;
        stdin
            .flush()
            .await
            .map_err(|e| format!("failed to flush stdin: {e}"))?;
        Ok(())
    }

    /// Gracefully close the worker: signal EOF on stdin and wait for exit.
    ///
    /// Uses a bounded graceful wait. If the worker does not exit within the
    /// timeout, falls back to forced termination via [`terminate_and_wait`].
    pub async fn close(&mut self) -> Result<(), String> {
        // Signal EOF on stdin.
        self.stdin.take();

        if let Some(mut child) = self.child.take() {
            match tokio::time::timeout(Duration::from_secs(5), child.wait()).await {
                Ok(Ok(status)) => {
                    if !status.success() {
                        return Err(format!("worker exited with non-zero status: {status}"));
                    }
                }
                Ok(Err(e)) => return Err(format!("failed to wait for worker: {e}")),
                Err(_) => {
                    // Graceful wait timed out — force terminate.
                    self.child = Some(child);
                    return self.terminate_and_wait().await;
                }
            }
        }

        Ok(())
    }

    /// Terminate the worker process tree and reap the child.
    ///
    /// Uses platform-specific process-tree termination (taskkill on Windows,
    /// process-group kill on Linux) followed by a bounded wait for the child
    /// to exit. Returns an error if termination or reaping cannot be confirmed.
    pub async fn terminate_and_wait(&mut self) -> Result<(), String> {
        if let Some(mut child) = self.child.take() {
            let pid = match child.id() {
                Some(p) => p,
                None => match tokio::time::timeout(Duration::from_secs(10), child.wait()).await {
                    Ok(Ok(_)) => return Ok(()),
                    Ok(Err(e)) => return Err(format!("failed to reap worker child (no PID): {e}")),
                    Err(_) => {
                        return Err(
                            "worker child did not exit within bounded wait (no PID)".to_string()
                        );
                    }
                },
            };

            // Attempt process-group termination; preserve outcome for diagnostics
            let (group_ok, group_diag) = if cfg!(target_os = "windows") {
                match tokio::time::timeout(
                    Duration::from_secs(5),
                    tokio::process::Command::new("taskkill")
                        .kill_on_drop(true)
                        .args(["/F", "/T", "/PID", &pid.to_string()])
                        .status(),
                )
                .await
                {
                    Ok(Ok(status)) => (
                        status.success(),
                        format!("group termination exit status: {status}"),
                    ),
                    Ok(Err(e)) => (false, format!("group termination command error: {e}")),
                    Err(_) => (false, "group termination command timed out".to_string()),
                }
            } else {
                match tokio::time::timeout(
                    Duration::from_secs(5),
                    tokio::process::Command::new("kill")
                        .kill_on_drop(true)
                        .args(["-KILL", "--", &format!("-{pid}")])
                        .status(),
                )
                .await
                {
                    Ok(Ok(status)) => (
                        status.success(),
                        format!("group termination exit status: {status}"),
                    ),
                    Ok(Err(e)) => (false, format!("group termination command error: {e}")),
                    Err(_) => (false, "group termination command timed out".to_string()),
                }
            };

            // If group termination did not succeed, try direct child kill
            let direct_kill_ok = if !group_ok {
                match child.start_kill() {
                    Ok(()) => true,
                    Err(e) => {
                        // Direct child kill failed; try to reap anyway
                        match tokio::time::timeout(Duration::from_secs(10), child.wait()).await {
                            Ok(Ok(_)) => return Ok(()),
                            Ok(Err(reap_err)) => {
                                return Err(format!(
                                    "process-group termination returned non-success: {group_diag}; direct child start_kill failed: {e}; failed to reap: {reap_err}"
                                ));
                            }
                            Err(_) => {
                                return Err(format!(
                                    "process-group termination returned non-success: {group_diag}; direct child start_kill failed: {e}; child did not exit within bounded wait"
                                ));
                            }
                        }
                    }
                }
            } else {
                true
            };

            // Reap the direct child (group termination succeeded or direct kill succeeded)
            match tokio::time::timeout(Duration::from_secs(10), child.wait()).await {
                Ok(Ok(_status)) => Ok(()),
                Ok(Err(e)) => {
                    let direct_diag = if !group_ok {
                        match direct_kill_ok {
                            true => "direct child kill succeeded".to_string(),
                            false => "direct child kill failed".to_string(),
                        }
                    } else {
                        "direct child kill not attempted (group termination succeeded)".to_string()
                    };
                    Err(format!(
                        "worker cleanup failed: {}; {}; reap error: {e}",
                        group_diag, direct_diag
                    ))
                }
                Err(_) => {
                    let direct_diag = if !group_ok {
                        match direct_kill_ok {
                            true => "direct child kill succeeded".to_string(),
                            false => "direct child kill failed".to_string(),
                        }
                    } else {
                        "direct child kill not attempted (group termination succeeded)".to_string()
                    };
                    Err(format!(
                        "worker cleanup failed: {}; {}; child did not exit within bounded wait",
                        group_diag, direct_diag
                    ))
                }
            }
        } else {
            Ok(())
        }
    }
}

impl Drop for TranscriptionWorker {
    fn drop(&mut self) {
        // Kill the worker if it hasn't been explicitly closed.
        if self.child.is_some() {
            // Best-effort kill; ignore errors during drop.
            let _ = self.terminate_and_wait();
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
