pub mod auth;
pub mod commands;
pub mod etl;
pub mod export;
pub mod graph;
pub mod ml;
pub mod models;
pub mod resources;
pub mod storage;

use std::sync::Mutex;
use tauri::Manager;
use commands::AppState;
use storage::Storage;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| std::env::temp_dir().join("arthchakra"));
            let resource_dir = app.path().resource_dir().ok();
            let store = Storage::open(&data_dir)?;
            auth::ensure_schema(store.conn())?;
            app.manage(AppState {
                storage: Mutex::new(store),
                resource_dir,
                session: auth::SessionState::default(),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::auth_status,
            commands::auth_setup,
            commands::auth_login,
            commands::auth_logout,
            commands::auth_list_officers,
            commands::auth_create_officer,
            commands::auth_set_officer_active,
            commands::auth_set_officer_role,
            commands::auth_reset_password,
            commands::auth_unlock_officer,
            commands::auth_change_password,
            commands::create_case,
            commands::list_cases,
            commands::ingest_evidence_paths,
            commands::list_evidence_files,
            commands::get_ocr_qa_queue,
            commands::submit_ocr_correction,
            commands::get_unified_ledger,
            commands::run_flow_analysis,
            commands::run_mule_scoring,
            commands::set_mule_disposition,
            commands::export_statutory_bundle,
            commands::get_case_analysis,
            commands::verify_case_audit_chain,
        ])
        .run(tauri::generate_context!())
        .expect("error while running ArthChakra application");
}
