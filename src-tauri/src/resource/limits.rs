use crate::resource::detector::ResourceSnapshot;

/// Conservative resource limits for job scheduling.
///
/// Start conservatively with one heavy GPU task at a time, as recommended
/// by CLIPPER_MASTER_SPEC.md §15.1.
#[derive(Debug, Clone)]
pub struct ResourceLimits {
    /// Maximum number of concurrent GPU tasks.
    pub max_concurrent_gpu_tasks: usize,
    /// Maximum number of concurrent CPU tasks.
    pub max_concurrent_cpu_tasks: usize,
    /// Safety reserve in MB that must remain free on the GPU.
    pub vram_safety_reserve_mb: u64,
    /// Safety reserve in MB that must remain free in system RAM.
    pub ram_safety_reserve_mb: u64,
}

impl Default for ResourceLimits {
    fn default() -> Self {
        Self {
            max_concurrent_gpu_tasks: 1,
            max_concurrent_cpu_tasks: num_cpus::get().max(1),
            vram_safety_reserve_mb: 512,
            ram_safety_reserve_mb: 512,
        }
    }
}

/// Resource requirements for a job.
#[derive(Debug, Clone, Default)]
pub struct JobResourceRequirements {
    /// Whether the job requires a GPU.
    pub requires_gpu: bool,
    /// Required VRAM in MB.
    pub vram_required_mb: u64,
    /// Required CPU threads.
    pub cpu_threads: usize,
    /// Required RAM in MB.
    pub ram_required_mb: u64,
}

impl ResourceLimits {
    /// Check if a GPU job can be scheduled given current usage.
    pub fn can_schedule_gpu(&self, snapshot: &ResourceSnapshot) -> bool {
        let Some(gpu) = &snapshot.gpu else {
            return false;
        };

        let available_vram = gpu.vram_total_mb.saturating_sub(gpu.vram_used_mb);
        available_vram >= self.vram_safety_reserve_mb
    }

    /// Check if a CPU job can be scheduled given current usage.
    pub fn can_schedule_cpu(&self) -> bool {
        true // CPU scheduling is handled by the worker's concurrency counter
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resource::detector::{GpuInfo, ResourceSnapshot};

    fn snapshot_with_gpu(total: u64, used: u64) -> ResourceSnapshot {
        ResourceSnapshot {
            cpu_count: 8,
            total_ram_mb: 16384,
            available_ram_mb: 8192,
            gpu: Some(GpuInfo {
                name: "RTX 4050".to_string(),
                vram_total_mb: total,
                vram_used_mb: used,
            }),
            nvenc_encoders: vec![],
        }
    }

    fn snapshot_without_gpu() -> ResourceSnapshot {
        ResourceSnapshot {
            cpu_count: 8,
            total_ram_mb: 16384,
            available_ram_mb: 8192,
            gpu: None,
            nvenc_encoders: vec![],
        }
    }

    #[test]
    fn test_default_limits_conservative_gpu() {
        let limits = ResourceLimits::default();
        // Spec §15.1: start conservatively with one heavy GPU task at a time.
        assert_eq!(limits.max_concurrent_gpu_tasks, 1);
        assert!(limits.max_concurrent_cpu_tasks >= 1);
        assert!(limits.vram_safety_reserve_mb > 0);
    }

    #[test]
    fn test_can_schedule_gpu_with_sufficient_vram() {
        let limits = ResourceLimits::default();
        let snapshot = snapshot_with_gpu(6144, 1000); // 5144 MB free
        assert!(limits.can_schedule_gpu(&snapshot));
    }

    #[test]
    fn test_cannot_schedule_gpu_with_insufficient_vram() {
        let limits = ResourceLimits::default();
        // 6144 total - 6000 used = 144 MB free < 512 MB reserve
        let snapshot = snapshot_with_gpu(6144, 6000);
        assert!(!limits.can_schedule_gpu(&snapshot));
    }

    #[test]
    fn test_cannot_schedule_gpu_when_detection_fails() {
        let limits = ResourceLimits::default();
        // No GPU detected → never assume GPU availability.
        let snapshot = snapshot_without_gpu();
        assert!(!limits.can_schedule_gpu(&snapshot));
    }
}
