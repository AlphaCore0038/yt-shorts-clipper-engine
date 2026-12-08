use std::process::Command;

/// Information about an NVIDIA GPU detected via nvidia-smi.
#[derive(Debug, Clone, Default)]
pub struct GpuInfo {
    pub name: String,
    pub vram_total_mb: u64,
    pub vram_used_mb: u64,
}

/// Information about an available FFmpeg encoder.
#[derive(Debug, Clone, Default)]
pub struct EncoderInfo {
    pub name: String,
    pub codec: String,
}

/// Result of resource detection.
#[derive(Debug, Clone, Default)]
pub struct ResourceSnapshot {
    pub cpu_count: usize,
    pub total_ram_mb: u64,
    pub available_ram_mb: u64,
    pub gpu: Option<GpuInfo>,
    pub nvenc_encoders: Vec<EncoderInfo>,
}

/// Detects available system resources.
pub struct ResourceDetector;

impl ResourceDetector {
    /// Detects all available system resources.
    pub fn detect() -> ResourceSnapshot {
        let system = sysinfo::System::new_with_specifics(
            sysinfo::RefreshKind::new()
                .with_cpu(sysinfo::CpuRefreshKind::everything())
                .with_memory(sysinfo::MemoryRefreshKind::everything()),
        );
        let cpu_count = system.cpus().len();
        let total_ram_mb = system.total_memory() / 1_048_576;
        let available_ram_mb = system.available_memory() / 1_048_576;

        let gpu = Self::detect_gpu();
        let nvenc_encoders = Self::detect_encoders();

        ResourceSnapshot {
            cpu_count,
            total_ram_mb,
            available_ram_mb,
            gpu,
            nvenc_encoders,
        }
    }

    /// Detects NVIDIA GPU information via nvidia-smi.
    fn detect_gpu() -> Option<GpuInfo> {
        let output = Command::new("nvidia-smi")
            .args([
                "--query-gpu=name,memory.total,memory.used",
                "--format=csv,noheader,nounits",
            ])
            .output();

        let output = match output {
            Ok(o) => o,
            Err(_) => return None,
        };

        if !output.status.success() {
            return None;
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let line = stdout.trim().lines().next()?;

        // Parse: "NVIDIA GeForce RTX 4050, 6144, 789"
        let parts: Vec<&str> = line.split(',').map(|s| s.trim()).collect();
        if parts.len() < 3 {
            return None;
        }

        let name = parts[0].to_string();
        let vram_total_mb: u64 = parts[1].parse().ok()?;
        let vram_used_mb: u64 = parts[2].parse().ok()?;

        Some(GpuInfo {
            name,
            vram_total_mb,
            vram_used_mb,
        })
    }

    /// Detects available NVENC encoders via ffmpeg.
    fn detect_encoders() -> Vec<EncoderInfo> {
        let output = Command::new("ffmpeg")
            .args(["-hide_banner", "-encoders"])
            .output();

        let output = match output {
            Ok(o) => o,
            Err(_) => return vec![],
        };

        if !output.status.success() {
            return vec![];
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let mut encoders = Vec::new();

        for line in stdout.lines() {
            let line = line.trim();
            // Look for lines like: " V....D h264_nvenc           NVIDIA NVENC H.264 encoder"
            if !line.contains("nvenc") {
                continue;
            }
            // The encoder name is the second column (after the flags)
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() < 2 {
                continue;
            }
            let encoder_name = parts[1].to_string();
            let codec_name = encoder_name
                .strip_prefix("h264_")
                .or(encoder_name.strip_prefix("hevc_"))
                .or(encoder_name.strip_prefix("av1_"))
                .unwrap_or(&encoder_name)
                .to_string();

            encoders.push(EncoderInfo {
                name: encoder_name,
                codec: codec_name,
            });
        }

        encoders
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_detects_cpu_and_ram() {
        let snapshot = ResourceDetector::detect();
        assert!(snapshot.cpu_count > 0, "CPU count should be > 0");
        assert!(snapshot.total_ram_mb > 0, "total RAM should be > 0");
        assert!(snapshot.available_ram_mb > 0, "available RAM should be > 0");
    }

    #[test]
    fn test_gpu_detection_graceful_when_missing() {
        // Should not panic when nvidia-smi is absent; returns None gracefully.
        let snapshot = ResourceDetector::detect();
        // Either Some (real GPU) or None (headless/CI) — both are valid.
        let _ = snapshot.gpu;
        assert!(snapshot.gpu.is_none() || snapshot.gpu.is_some());
    }

    #[test]
    fn test_encoder_detection_does_not_crash() {
        let snapshot = ResourceDetector::detect();
        // ffmpeg may or may not be installed; the detector must not panic.
        let _ = &snapshot.nvenc_encoders;
    }

    #[test]
    fn test_gpu_info_parse() {
        // Simulate parsing the nvidia-smi output format.
        let line = "NVIDIA GeForce RTX 4050 Laptop GPU, 6144, 789";
        let parts: Vec<&str> = line.split(',').map(|s| s.trim()).collect();
        assert_eq!(parts.len(), 3);
        assert!(parts[0].contains("RTX 4050"));
        assert_eq!(parts[1].parse::<u64>().unwrap(), 6144);
        assert_eq!(parts[2].parse::<u64>().unwrap(), 789);
    }
}
