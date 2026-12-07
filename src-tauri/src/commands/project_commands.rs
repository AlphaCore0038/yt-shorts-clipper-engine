use crate::DbPool;
use crate::db::models::project::{CreateProjectInput, ProjectSummary};
use crate::db::repositories::ProjectRepository;
use tauri::State;

#[tauri::command]
pub async fn create_project(
    pool: State<'_, DbPool>,
    input: CreateProjectInput,
) -> Result<ProjectSummary, String> {
    let repo = ProjectRepository::new(pool.inner().clone());
    repo.create(input)
        .await
        .map(|p| p.to_summary())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn list_projects(pool: State<'_, DbPool>) -> Result<Vec<ProjectSummary>, String> {
    let repo = ProjectRepository::new(pool.inner().clone());
    repo.list().await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn open_project(
    pool: State<'_, DbPool>,
    id: String,
) -> Result<Option<crate::db::models::project::Project>, String> {
    let repo = ProjectRepository::new(pool.inner().clone());
    repo.get(&id).await.map_err(|e| e.to_string())
}
