#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::collections::HashMap;
use std::io;
use std::sync::Arc;
use tokio::sync::Mutex;

use clipper_lib::db::init_database;
use clipper_lib::diarisation::handler::register_handlers as register_diarisation_handlers;
use clipper_lib::job::HandlerRegistry;
use clipper_lib::job::service::JobService;
use clipper_lib::job::worker::{JobWorker, ResourcePool};
use clipper_lib::resource::detector::ResourceDetector;
use clipper_lib::resource::limits::ResourceLimits;
use clipper_lib::single_instance::SingleInstanceGuard;
use clipper_lib::transcription::handler::register_handlers;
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

            // 1. Acquire single-instance lock before anything else.
            let app_data_dir = app_handle
                .path()
                .app_data_dir()
                .expect("failed to resolve app data dir");
            let lock_path = app_data_dir.join("clipper.lock");
            let _guard = SingleInstanceGuard::acquire(&lock_path).map_err(|e| {
                tauri::Error::from(io::Error::other(format!(
                    "failed to acquire single-instance lock: {e}"
                )))
            })?;

            // 2. Detect system resources.
            let resource_snapshot = ResourceDetector::detect();
            let resource_limits = ResourceLimits::default();

            // 3. Initialize the database.
            let db_path = app_data_dir.join("clipper.db");
            let parent = db_path.parent().expect("failed to get parent dir");
            std::fs::create_dir_all(parent).expect("failed to create app data dir");

            let rt = tokio::runtime::Runtime::new().expect("failed to create tokio runtime");
            let pool = rt
                .block_on(init_database(&db_path))
                .expect("failed to initialize database");

            // 4. Initialize the job service.
            let active_tokens = Arc::new(Mutex::new(HashMap::new()));
            let job_service = JobService::new_with_tokens(pool.clone(), active_tokens.clone());
            app_handle.manage(job_service);

            // 5. Create resource pool and register transcription handlers
            //    synchronously before wrapping in a shared mutex.
            let resource_pool = ResourcePool::new(
                resource_limits.max_concurrent_gpu_tasks,
                resource_limits.max_concurrent_cpu_tasks,
            );
            let mut registry = HandlerRegistry::new();
            register_handlers(&mut registry, pool.clone());
            register_diarisation_handlers(&mut registry, pool.clone());
            let handler_registry = Arc::new(Mutex::new(registry));
            app_handle.manage(handler_registry.clone());

            let worker = JobWorker::new(
                pool.clone(),
                handler_registry.clone(),
                resource_limits,
                resource_snapshot,
                resource_pool,
                active_tokens,
            );

            // Start the worker in a background task.
            tokio::spawn(async move {
                if let Err(e) = worker.run().await {
                    tracing::error!("Job worker error: {e}");
                }
            });

            app_handle.manage(app_handle.clone());
            app_handle.manage(pool);

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            create_project,
            list_projects,
            open_project,
            clipper_lib::commands::probe_media,
            clipper_lib::commands::validate_media,
            clipper_lib::commands::associate_source,
            clipper_lib::commands::list_jobs,
            clipper_lib::commands::get_job,
            clipper_lib::commands::create_job,
            clipper_lib::commands::cancel_job,
            clipper_lib::commands::retry_job,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
