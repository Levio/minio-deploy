pub mod commands;
mod models;
mod services;
mod utils;

use std::sync::Mutex;
use tauri::Manager;
use tauri_plugin_dialog;
use tauri_plugin_opener;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            // 在应用启动时初始化配置服务
            let config_service =
                services::config::ConfigService::new(app.handle()).map_err(|e| {
                    eprintln!("Failed to initialize config service: {}", e);
                    e
                })?;

            // 将配置服务添加到应用状态中
            app.manage(commands::config::ConfigState {
                service: Mutex::new(config_service),
            });

            // 更新相关的状态：check_update 找到更新后放这里，install_update 取走
            app.manage(commands::update::PendingUpdate(Mutex::new(None)));

            Ok(())
        })
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .invoke_handler(tauri::generate_handler![
            commands::config::get_config,
            commands::config::save_config,
            commands::config::add_environment,
            commands::config::update_environment,
            commands::config::delete_environment,
            commands::config::export_config,
            commands::config::export_environments_to_file,
            commands::config::import_config,
            commands::config::preview_import_config,
            commands::config::apply_import_config,
            commands::nexus::test_nexus_connection,
            commands::nexus::search_nexus_assets,
            commands::nexus::deploy_nexus_asset,
            commands::deploy::test_minio_connection,
            commands::deploy::test_minio_prefix,
            commands::deploy::list_minio_directories,
            commands::deploy::upload_folder,
            commands::deploy::upload_zip,
            commands::deploy::get_environment_versions,
            commands::deploy::copy_environment,
            commands::deploy::rollback_version,
            commands::deploy::get_history_records,
            commands::deploy::uninstall_package,
            commands::deploy::download_snapshot,
            commands::deploy::restore_environment,
            commands::deploy::download_package_zip,
            commands::deploy::download_folder,
            commands::deploy::upload_folder_without_version,
            commands::deploy::read_json_file,
            commands::deploy::edit_json_file,
            commands::deploy::upload_file,
            commands::update::check_update,
            commands::update::install_update,
            commands::update::get_app_version,
            // commands::deploy::list_files_and_dirs,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
