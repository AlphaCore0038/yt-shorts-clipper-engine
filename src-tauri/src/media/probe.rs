use serde::{Deserialize, Serialize};
use std::path::Path;

/// Media stream information extracted by FFprobe.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StreamInfo {
    pub index: i32,
    pub codec_type: String,
    pub codec_name: String,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub sample_rate: Option<String>,
    pub channels: Option<i32>,
}

/// Media container/duration information.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FormatInfo {
    pub duration: Option<f64>,
    pub size: Option<i64>,
    pub bit_rate: Option<i64>,
    pub format_name: String,
}

/// Complete probe result for a media file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProbeResult {
    pub path: String,
    pub duration: Option<f64>,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub fps: Option<f64>,
    pub has_video: bool,
    pub has_audio: bool,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub format: FormatInfo,
    pub streams: Vec<StreamInfo>,
}

/// Probe a media file with FFprobe and return structured metadata.
pub fn probe<P: AsRef<Path>>(path: P) -> Result<ProbeResult, String> {
    let path_str = path.as_ref().to_string_lossy().to_string();

    let output = std::process::Command::new("ffprobe")
        .args([
            "-v",
            "quiet",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
            &path_str,
        ])
        .output()
        .map_err(|e| format!("failed to run ffprobe: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("ffprobe failed: {stderr}"));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let probe_data: serde_json::Value = serde_json::from_str(&stdout)
        .map_err(|e| format!("failed to parse ffprobe output: {e}"))?;

    let format = probe_data
        .get("format")
        .and_then(|f| serde_json::from_value::<FormatInfo>(f.clone()).ok())
        .unwrap_or_default();

    let streams: Vec<StreamInfo> = probe_data
        .get("streams")
        .and_then(|s| s.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|s| serde_json::from_value::<StreamInfo>(s.clone()).ok())
                .collect()
        })
        .unwrap_or_default();

    let has_video = streams.iter().any(|s| s.codec_type == "video");
    let has_audio = streams.iter().any(|s| s.codec_type == "audio");

    let video_stream = streams.iter().find(|s| s.codec_type == "video");
    let audio_stream = streams.iter().find(|s| s.codec_type == "audio");

    // Estimate FPS from stream or use a reasonable default
    let fps = if let Some(_vs) = video_stream {
        // Try to extract r_frame_rate from the raw stream data
        probe_data
            .get("streams")
            .and_then(|s| s.as_array())
            .and_then(|arr| {
                arr.iter()
                    .find(|s| s.get("codec_type").and_then(|ct| ct.as_str()) == Some("video"))
            })
            .and_then(|s| s.get("r_frame_rate").and_then(|fr| fr.as_str()))
            .and_then(|fr| {
                let parts: Vec<&str> = fr.split('/').collect();
                if parts.len() == 2 {
                    if let (Ok(num), Ok(den)) = (parts[0].parse::<f64>(), parts[1].parse::<f64>()) {
                        if den > 0.0 {
                            return Some(num / den);
                        }
                    }
                }
                None
            })
            .or(Some(30.0))
    } else {
        None
    };

    Ok(ProbeResult {
        path: path_str,
        duration: format.duration,
        width: video_stream.and_then(|s| s.width),
        height: video_stream.and_then(|s| s.height),
        fps,
        has_video,
        has_audio,
        video_codec: video_stream.and_then(|s| Some(s.codec_name.clone())),
        audio_codec: audio_stream.and_then(|s| Some(s.codec_name.clone())),
        format,
        streams,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_probe_nonexistent_file() {
        let result = probe("/nonexistent/path/to/video.mp4");
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(err.contains("does not exist") || err.contains("failed to run ffprobe"));
    }

    #[test]
    fn test_format_info_default() {
        let fmt = FormatInfo::default();
        assert!(fmt.duration.is_none());
        assert!(fmt.size.is_none());
        assert!(fmt.bit_rate.is_none());
        assert_eq!(fmt.format_name, "");
    }

    #[test]
    fn test_probe_result_serialization() {
        let result = ProbeResult {
            path: "test.mp4".to_string(),
            duration: Some(10.5),
            width: Some(1920),
            height: Some(1080),
            fps: Some(30.0),
            has_video: true,
            has_audio: true,
            video_codec: Some("h264".to_string()),
            audio_codec: Some("aac".to_string()),
            format: FormatInfo {
                duration: Some(10.5),
                size: Some(1000000),
                bit_rate: Some(800000),
                format_name: "mov,mp4,m4a,3gp,3g2,mj2".to_string(),
            },
            streams: vec![],
        };
        let json = serde_json::to_string(&result).unwrap();
        let deserialized: ProbeResult = serde_json::from_str(&json).unwrap();
        assert_eq!(result.path, deserialized.path);
        assert_eq!(result.duration, deserialized.duration);
        assert_eq!(result.width, deserialized.width);
        assert_eq!(result.height, deserialized.height);
        assert_eq!(result.has_video, deserialized.has_video);
        assert_eq!(result.has_audio, deserialized.has_audio);
    }

    #[test]
    #[ignore = "requires ffmpeg to create a test video"]
    fn test_probe_real_video() {
        // Create a small test video using ffmpeg
        let temp_file = std::env::temp_dir().join("clipper_test_probe.mp4");
        let _ = std::process::Command::new("ffmpeg")
            .args([
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc=duration=1:size=320x240:rate=30",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=1",
                "-c:v",
                "libx264",
                "-c:a",
                "aac",
                "-shortest",
                temp_file.to_str().unwrap(),
            ])
            .output();

        if temp_file.exists() {
            let result = probe(&temp_file);
            assert!(result.is_ok());
            let probe = result.unwrap();
            assert!(probe.has_video);
            assert!(probe.has_audio);
            assert!(probe.duration.is_some());
            assert!(probe.duration.unwrap() > 0.0);
            assert_eq!(probe.width, Some(320));
            assert_eq!(probe.height, Some(240));
            let _ = std::fs::remove_file(&temp_file);
        }
    }
}
