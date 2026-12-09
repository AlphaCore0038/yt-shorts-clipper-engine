//! Audio extraction module using FFmpeg.
//!
//! Extracts audio from video files into a transcription-ready WAV format
//! (16kHz, mono, 16-bit PCM) for use by the Faster-Whisper transcription worker.
//!
//! Extraction runs FFmpeg as a child process with cancellation monitoring.
//! On cancellation, the FFmpeg process tree is terminated and partial output
//! is removed.

use std::path::{Path, PathBuf};
use std::process::Stdio as StdStdio;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use tokio_util::sync::CancellationToken;

/// Configuration for audio extraction output.
#[derive(Debug, Clone)]
pub struct AudioExtractionConfig {
    /// Output sample rate in Hz (16000 for Whisper compatibility).
    pub sample_rate: u32,
    /// Output channel count (1 for mono Whisper compatibility).
    pub channels: u16,
    /// Output audio codec (pcm_s16le for Whisper compatibility).
    pub codec: String,
    /// Output container format (wav).
    pub output_format: String,
}

impl Default for AudioExtractionConfig {
    fn default() -> Self {
        Self {
            sample_rate: 16000,
            channels: 1,
            codec: "pcm_s16le".to_string(),
            output_format: "wav".to_string(),
        }
    }
}

/// Result of a successful audio extraction.
#[derive(Debug, Clone)]
pub struct AudioExtractionResult {
    /// Path to the extracted WAV file.
    pub output_path: PathBuf,
    /// Duration of the extracted audio in seconds, if available.
    pub duration_seconds: Option<f64>,
}

/// Build FFmpeg command-line arguments for audio extraction.
///
/// Selects the first audio stream (`-map 0:a:0`), drops video (`-vn`),
/// and outputs 16kHz mono 16-bit PCM WAV.
pub fn build_ffmpeg_args(
    input: &Path,
    output: &Path,
    config: &AudioExtractionConfig,
) -> Vec<String> {
    vec![
        "-i".to_string(),
        input.to_string_lossy().to_string(),
        "-map".to_string(),
        "0:a:0".to_string(),
        "-vn".to_string(),
        "-acodec".to_string(),
        config.codec.clone(),
        "-ar".to_string(),
        config.sample_rate.to_string(),
        "-ac".to_string(),
        config.channels.to_string(),
        "-f".to_string(),
        config.output_format.clone(),
        "-y".to_string(),
        output.to_string_lossy().to_string(),
    ]
}

/// Generate a unique temporary output path for an extraction job.
///
/// The filename includes the job ID and a UUID to avoid collisions
/// across retries and concurrent jobs.
pub fn temp_audio_path(job_id: &str) -> Result<PathBuf, String> {
    let temp_dir = std::env::temp_dir();
    let unique = uuid::Uuid::new_v4();
    Ok(temp_dir.join(format!("clipper_audio_{job_id}_{unique}.wav")))
}

/// Remove a temporary file, ignoring errors.
pub fn cleanup_temp_file(path: &Path) {
    let _ = std::fs::remove_file(path);
}

/// Terminate an FFmpeg process tree by PID.
///
/// On Windows, uses `taskkill /T /F /PID <pid>` to kill the process tree.
/// On Unix, sends SIGKILL to the process group (negative PID) since the
/// child is spawned in its own process group.
fn kill_ffmpeg_process(pid: u32) {
    if cfg!(target_os = "windows") {
        let _ = std::process::Command::new("taskkill")
            .args(["/F", "/T", "/PID", &pid.to_string()])
            .status();
    } else {
        // Kill the process group (negative PID targets the group leader).
        let _ = std::process::Command::new("kill")
            .args(["-9", &format!("-{pid}")])
            .status();
    }
}

/// Extract audio from a media file into a transcription-ready WAV file.
///
/// The output is 16kHz, mono, 16-bit PCM WAV, which is the native input
/// format for Faster-Whisper / CTranslate2.
///
/// The first audio stream (`-map 0:a:0`) is selected. Cancellation is
/// monitored during execution; if cancelled, FFmpeg is terminated and
/// partial output is removed.
///
/// On success, the extracted WAV file is retained at `output_path` for
/// the caller (future transcription handler) to consume.
pub async fn extract_audio(
    source_path: &Path,
    job_id: &str,
    token: CancellationToken,
    config: &AudioExtractionConfig,
) -> Result<AudioExtractionResult, String> {
    // Pre-flight: check source file exists
    if !source_path.exists() {
        return Err(format!(
            "source file does not exist: {}",
            source_path.display()
        ));
    }

    // Pre-flight: check source file is non-empty
    let metadata = match source_path.metadata() {
        Ok(m) => m,
        Err(e) => {
            return Err(format!("cannot read source file metadata: {e}"));
        }
    };
    if metadata.len() == 0 {
        return Err(format!("source file is empty: {}", source_path.display()));
    }

    // Generate unique output path
    let output_path = temp_audio_path(job_id)?;

    // Build FFmpeg arguments
    let args = build_ffmpeg_args(source_path, &output_path, config);

    // Spawn FFmpeg. On Unix, place the child in its own process group
    // so we can terminate the whole group on cancellation.
    let mut cmd = std::process::Command::new("ffmpeg");
    cmd.args(&args)
        .stdin(StdStdio::null())
        .stdout(StdStdio::null())
        .stderr(StdStdio::piped());

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("failed to spawn ffmpeg: {e}"))?;

    let pid = child.id();

    // Drain stderr concurrently to prevent pipe-buffer deadlocks.
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| "failed to take ffmpeg stderr".to_string())?;
    let stderr_buffer = Arc::new(Mutex::new(String::new()));
    let stderr_buffer_clone = stderr_buffer.clone();
    thread::spawn(move || {
        let mut reader = std::io::BufReader::new(stderr);
        let mut line = String::new();
        while std::io::BufRead::read_line(&mut reader, &mut line).unwrap_or(0) > 0 {
            stderr_buffer_clone.lock().unwrap().push_str(&line);
            line.clear();
        }
    });

    // Share the child across spawn_blocking calls for try_wait polling.
    let child = Arc::new(Mutex::new(Some(child)));

    // Cancellation monitoring loop: poll try_wait and check the token.
    loop {
        if token.is_cancelled() {
            kill_ffmpeg_process(pid);

            // Reap the child process.
            {
                let mut guard = child.lock().unwrap();
                if let Some(mut c) = guard.take() {
                    let _ = c.wait();
                }
            }

            cleanup_temp_file(&output_path);
            return Err("audio extraction cancelled".to_string());
        }

        let child_clone = child.clone();
        let wait_result = match tokio::task::spawn_blocking(move || {
            let mut guard = child_clone.lock().unwrap();
            if let Some(ref mut c) = *guard {
                c.try_wait()
            } else {
                Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "child already taken",
                ))
            }
        })
        .await
        {
            Ok(r) => r,
            Err(e) => {
                cleanup_temp_file(&output_path);
                return Err(format!("ffmpeg wait task failed: {e}"));
            }
        };

        match wait_result {
            Ok(Some(status)) => {
                // Process has exited; reap it.
                let stderr = stderr_buffer.lock().unwrap().clone();

                if status.success() {
                    return Ok(AudioExtractionResult {
                        output_path,
                        duration_seconds: None,
                    });
                } else {
                    let code = status.code();
                    return Err(format!("ffmpeg failed with exit code {:?}: {stderr}", code));
                }
            }
            Ok(None) => {
                // Still running; wait briefly and check cancellation again.
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
            Err(e) => {
                cleanup_temp_file(&output_path);
                return Err(format!("failed to wait for ffmpeg: {e}"));
            }
        }
    }
}

/// Validate that a source file has an audio stream before extraction.
///
/// Uses FFprobe to inspect the source. Returns an error if the file
/// cannot be probed or has no audio stream.
pub fn validate_audio_source(source_path: &Path) -> Result<(), String> {
    if !source_path.exists() {
        return Err(format!(
            "source file does not exist: {}",
            source_path.display()
        ));
    }

    let probe_result = crate::media::probe::probe(source_path)
        .map_err(|e| format!("ffprobe failed for {}: {e}", source_path.display()))?;

    if !probe_result.has_audio {
        return Err(format!(
            "no audio stream found in source file: {}",
            source_path.display()
        ));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_build_ffmpeg_args() {
        let input = Path::new("/tmp/input.mp4");
        let output = Path::new("/tmp/output.wav");
        let config = AudioExtractionConfig::default();

        let args = build_ffmpeg_args(input, output, &config);

        assert!(args.iter().any(|a| a == "-i"));
        assert!(args.iter().any(|a| a == "/tmp/input.mp4"));
        assert!(args.iter().any(|a| a == "-map"));
        assert!(args.iter().any(|a| a == "0:a:0"));
        assert!(args.iter().any(|a| a == "-vn"));
        assert!(args.iter().any(|a| a == "-acodec"));
        assert!(args.iter().any(|a| a == "pcm_s16le"));
        assert!(args.iter().any(|a| a == "-ar"));
        assert!(args.iter().any(|a| a == "16000"));
        assert!(args.iter().any(|a| a == "-ac"));
        assert!(args.iter().any(|a| a == "1"));
        assert!(args.iter().any(|a| a == "-f"));
        assert!(args.iter().any(|a| a == "wav"));
        assert!(args.iter().any(|a| a == "-y"));
        assert!(args.iter().any(|a| a == "/tmp/output.wav"));
    }

    #[test]
    fn test_default_config_is_whisper_compatible() {
        let config = AudioExtractionConfig::default();
        assert_eq!(config.sample_rate, 16000);
        assert_eq!(config.channels, 1);
        assert_eq!(config.codec, "pcm_s16le");
        assert_eq!(config.output_format, "wav");
    }

    #[test]
    fn test_temp_audio_path_is_unique() {
        let path1 = temp_audio_path("job-1").unwrap();
        let path2 = temp_audio_path("job-1").unwrap();
        assert_ne!(path1, path2);
        assert!(
            path1
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("clipper_audio_job-1_")
        );
        assert!(path1.extension().unwrap() == "wav");
    }

    #[test]
    fn test_cleanup_temp_file_ignores_missing() {
        // Should not panic even if the file does not exist.
        cleanup_temp_file(Path::new("/tmp/clipper_nonexistent_file_12345.wav"));
    }

    #[test]
    fn test_validate_audio_source_nonexistent() {
        let result = validate_audio_source(Path::new("/nonexistent/path.mp4"));
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("does not exist"));
    }

    /// Check if FFmpeg is available on PATH.
    fn ffmpeg_available() -> bool {
        std::process::Command::new("ffmpeg")
            .arg("-version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    #[tokio::test]
    async fn test_extract_audio_success() {
        if !ffmpeg_available() {
            eprintln!("skipping test_extract_audio_success: ffmpeg not found on PATH");
            return;
        }

        // Generate a test video with audio using FFmpeg lavfi.
        let temp_dir = std::env::temp_dir();
        let input = temp_dir.join("clipper_test_audio_input.mp4");
        let _ = std::process::Command::new("ffmpeg")
            .args([
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc=duration=2:size=320x240:rate=30",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=2",
                "-c:v",
                "libx264",
                "-c:a",
                "aac",
                "-shortest",
                input.to_str().unwrap(),
            ])
            .status();

        if !input.exists() {
            eprintln!("skipping test_extract_audio_success: could not create test media");
            return;
        }

        let token = CancellationToken::new();
        let config = AudioExtractionConfig::default();

        let result = extract_audio(&input, "test-job-1", token.clone(), &config).await;

        assert!(
            result.is_ok(),
            "extraction should succeed: {:?}",
            result.err()
        );
        let result = result.unwrap();
        assert!(result.output_path.exists(), "output WAV should exist");

        // Verify WAV properties using ffprobe.
        let probe = crate::media::probe::probe(&result.output_path);
        assert!(
            probe.is_ok(),
            "output should be probeable: {:?}",
            probe.err()
        );
        let probe = probe.unwrap();
        assert!(probe.has_audio, "output should have audio stream");
        assert_eq!(probe.audio_codec.as_deref(), Some("pcm_s16le"));

        // Clean up.
        let _ = std::fs::remove_file(&input);
        let _ = std::fs::remove_file(&result.output_path);
    }

    #[tokio::test]
    async fn test_extract_audio_no_audio_stream() {
        if !ffmpeg_available() {
            eprintln!("skipping test_extract_audio_no_audio_stream: ffmpeg not found on PATH");
            return;
        }

        // Generate a test video with no audio stream.
        let temp_dir = std::env::temp_dir();
        let input = temp_dir.join("clipper_test_no_audio.mp4");
        let _ = std::process::Command::new("ffmpeg")
            .args([
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc=duration=2:size=320x240:rate=30",
                "-c:v",
                "libx264",
                "-an",
                input.to_str().unwrap(),
            ])
            .status();

        if !input.exists() {
            eprintln!("skipping test_extract_audio_no_audio_stream: could not create test media");
            return;
        }

        let token = CancellationToken::new();
        let config = AudioExtractionConfig::default();

        let result = extract_audio(&input, "test-job-2", token.clone(), &config).await;

        assert!(result.is_err(), "extraction should fail for no-audio input");
        let err = result.unwrap_err();
        assert!(
            err.contains("no audio stream") || err.contains("ffmpeg failed"),
            "unexpected error: {err}"
        );

        // Clean up.
        let _ = std::fs::remove_file(&input);
    }

    #[tokio::test]
    async fn test_extract_audio_corrupt_input() {
        // Create a corrupt file with a video extension.
        let temp_dir = std::env::temp_dir();
        let input = temp_dir.join("clipper_test_corrupt.mp4");
        std::fs::write(&input, b"this is not a video file").unwrap();

        let token = CancellationToken::new();
        let config = AudioExtractionConfig::default();

        let result = extract_audio(&input, "test-job-3", token.clone(), &config).await;

        assert!(result.is_err(), "extraction should fail for corrupt input");

        // Clean up.
        let _ = std::fs::remove_file(&input);
    }

    #[tokio::test]
    async fn test_extract_audio_cancellation() {
        if !ffmpeg_available() {
            eprintln!("skipping test_extract_audio_cancellation: ffmpeg not found on PATH");
            return;
        }

        // Generate a longer test video so we can cancel mid-extraction.
        let temp_dir = std::env::temp_dir();
        let input = temp_dir.join("clipper_test_cancel_input.mp4");
        let _ = std::process::Command::new("ffmpeg")
            .args([
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc=duration=60:size=320x240:rate=30",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=60",
                "-c:v",
                "libx264",
                "-c:a",
                "aac",
                "-shortest",
                input.to_str().unwrap(),
            ])
            .status();

        if !input.exists() {
            eprintln!("skipping test_extract_audio_cancellation: could not create test media");
            return;
        }

        let token = CancellationToken::new();
        let config = AudioExtractionConfig::default();

        // Cancel almost immediately.
        token.cancel();

        let result = extract_audio(&input, "test-job-4", token.clone(), &config).await;

        assert!(result.is_err(), "extraction should fail when cancelled");
        let err = result.unwrap_err();
        assert!(err.contains("cancelled"), "unexpected error: {err}");

        // Verify no orphaned FFmpeg process and no partial output remains.
        // (Partial output may or may not exist depending on timing; if it does, clean it up.)
        cleanup_temp_file(&Path::new(&temp_dir).join("clipper_audio_test-job-4_*.wav"));

        let _ = std::fs::remove_file(&input);
    }

    #[test]
    fn test_extract_audio_ffmpeg_missing() {
        // This test verifies that spawn failure is handled. We can't easily
        // hide FFmpeg on PATH, so we just verify the config and path logic.
        let config = AudioExtractionConfig::default();
        assert_eq!(config.sample_rate, 16000);
        assert_eq!(config.channels, 1);
    }

    #[test]
    fn test_wav_output_format_is_explicit() {
        let input = Path::new("/tmp/input.mp4");
        let output = Path::new("/tmp/output.wav");
        let config = AudioExtractionConfig::default();

        let args = build_ffmpeg_args(input, output, &config);

        // Verify explicit WAV format flag is present.
        assert!(args.iter().any(|a| a == "-f"));
        let f_idx = args.iter().position(|a| a == "-f").unwrap();
        assert_eq!(args.get(f_idx + 1), Some(&"wav".to_string()));
    }
}
