#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use clipper_lib::db::init_database;
use tauri::Manager;

#[tauri::command]
async fn create_project(
    pool: tauri::State<'_, clipper_lib::DbPool>,
    input: clipper_lib::db::models::project::CreateProjectInput,
) -> Result<clipper_lib::db::models::project::ProjectSummary, String> {
    let repo = clipper_lib::db::repositories::ProjectRepository::new(pool.inner().clone());
    repo.create(input)
        .await
        .map(|p| p.to_summary())
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn list_projects(
    pool: tauri::State<'_, clipper_lib::DbPool>,
) -> Result<Vec<clipper_lib::db::models::project::ProjectSummary>, String> {
    let repo = clipper_lib::db::repositories::ProjectRepository::new(pool.inner().clone());
    repo.list().await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn open_project(
    pool: tauri::State<'_, clipper_lib::DbPool>,
    id: String,
) -> Result<Option<clipper_lib::db::models::project::Project>, String> {
    let repo = clipper_lib::db::repositories::ProjectRepository::new(pool.inner().clone());
    repo.get(&id).await.map_err(|e| e.to_string())
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_log::Builder::new().build())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let app_handle = app.handle();
            let db_path = app_handle
                .path()
                .app_data_dir()
                .expect("failed to resolve app data dir")
                .join("clipper.db");

            let parent = db_path.parent().expect("failed to get parent dir");
            std::fs::create_dir_all(parent).expect("failed to create app data dir");

            let rt = tokio::runtime::Runtime::new().expect("failed to create tokio runtime");
            let pool = rt
                .block_on(init_database(&db_path))
                .expect("failed to initialize database");
            app_handle.manage(pool);
            app_handle.manage(app_handle.clone());

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            create_project,
            list_projects,
            open_project,
            clipper_lib::commands::probe_media,
            clipper_lib::commands::validate_media,
            clipper_lib::commands::associate_source,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
