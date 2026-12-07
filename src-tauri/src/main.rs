#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use clipper_lib::{
    commands::{create_project, list_projects, open_project},
    db::init_database,
};
use tauri::Manager;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

fn main() {
    tracing_subscriber::registry()
        .with(tracing_subscriber::EnvFilter::new(
            std::env::var("RUST_LOG").unwrap_or_else(|_| "info".into()),
        ))
        .with(tracing_subscriber::fmt::layer())
        .init();

    tauri::Builder::default()
        .plugin(tauri_plugin_log::Builder::new().build())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let app_handle = app.handle();
            let db_path = app_handle
                .path_resolver()
                .app_data_dir()
                .expect("failed to resolve app data dir");

            std::fs::create_dir_all(&db_path).expect("failed to create app data dir");
            let db_path = db_path.join("clipper.db");

            let pool = init_database(&db_path).expect("failed to initialize database");
            app_handle.manage(pool);

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            create_project,
            list_projects,
            open_project,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
