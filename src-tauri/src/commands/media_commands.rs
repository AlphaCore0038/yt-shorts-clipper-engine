use crate::DbPool;
use crate::db::models::project::ProjectSummary;
use crate::media::probe::probe;
use crate::media::validator::{ValidationResult, has_supported_extension, validate};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri::State;

/// Input for associating a source file with a project.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssociateSourceInput {
    pub project_id: String,
    pub path: String,
}

/// Result of source association.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssociateSourceResult {
    pub project: ProjectSummary,
    pub probe: crate::media::probe::ProbeResult,
}

/// Probe a media file and return its metadata.
#[tauri::command]
pub async fn probe_media(path: String) -> Result<crate::media::probe::ProbeResult, String> {
    let path = PathBuf::from(path);
    probe(&path).map_err(|e| e.to_string())
}

/// Validate a media file before associating it with a project.
#[tauri::command]
pub async fn validate_media(path: String) -> Result<ValidationResult, String> {
    let path = PathBuf::from(path);
    Ok(validate(&path))
}

/// Associate a validated source file with a project.
#[tauri::command]
pub async fn associate_source(
    pool: State<'_, DbPool>,
    input: AssociateSourceInput,
) -> Result<AssociateSourceResult, String> {
    let repo = crate::db::repositories::ProjectRepository::new(pool.inner().clone());

    // Validate the file extension
    if !has_supported_extension(&input.path) {
        return Err(format!("Unsupported file extension: {}", input.path));
    }

    // Probe the file
    let probe_result = probe(&input.path).map_err(|e| format!("Probe failed: {e}"))?;

    // Get the project
    let project = repo
        .get(&input.project_id)
        .await
        .map_err(|e| format!("Failed to fetch project: {e}"))?
        .ok_or_else(|| format!("Project not found: {}", input.project_id))?;

    // Update project with source metadata (clone probe_result fields before move)
    let mut updated = project.clone();
    updated.source_path = Some(input.path.clone());
    updated.source_url = None;
    updated.source_duration = probe_result.duration;
    updated.source_width = probe_result.width;
    updated.source_height = probe_result.height;
    updated.source_fps = probe_result.fps;
    updated.source_codec = probe_result.video_codec.clone();
    updated.updated_at = chrono::Utc::now().to_rfc3339();

    repo.update(&updated)
        .await
        .map_err(|e| format!("Failed to update project: {e}"))?;

    let summary = updated.to_summary();

    Ok(AssociateSourceResult {
        project: summary,
        probe: probe_result,
    })
}
