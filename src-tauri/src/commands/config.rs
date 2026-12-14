use std::sync::Mutex;
use tauri::State;

use crate::models::config::{AppConfig, EnvironmentConfig};
use crate::services::config::ConfigService;

pub struct ConfigState {
    pub service: Mutex<ConfigService>,
}

/// 获取所有配置
#[tauri::command]
pub async fn get_config(state: State<'_, ConfigState>) -> Result<AppConfig, String> {
    let service = state.service.lock().map_err(|e| e.to_string())?;
    service.load_config()
}

// 保存配置
#[tauri::command]
pub async fn save_config(config: AppConfig, state: State<'_, ConfigState>) -> Result<(), String> {
    let service = state.service.lock().map_err(|e| e.to_string())?;
    service.save_config(config)
}

// 添加环境
#[tauri::command]
pub async fn add_environment(
    env: EnvironmentConfig,
    state: State<'_, ConfigState>,
) -> Result<(), String> {
    let service = state.service.lock().map_err(|e| e.to_string())?;
    println!("add_environment: {:?}", env);
    // 验证环境配置合法性
    let validation = service.validate_environment(&env);
    if !validation.valid {
        return Err(validation.errors.join(", "));
    }

    let mut config = service.load_config()?;
    config.environments.insert(env.id.clone(), env);
    service.save_config(config)
}

// 更新环境
#[tauri::command]
pub async fn update_environment(
    env: EnvironmentConfig,
    state: State<'_, ConfigState>,
) -> Result<(), String> {
    let service = state.service.lock().map_err(|e| e.to_string())?;

    let validation = service.validate_environment(&env);
    if !validation.valid {
        return Err(validation.errors.join(", "));
    }

    let mut config = service.load_config()?;

    if !config.environments.contains_key(&env.id) {
        return Err("环境不存在".to_string());
    }

    config.environments.insert(env.id.clone(), env);
    service.save_config(config)
}

// 删除环境
#[tauri::command]
pub async fn delete_environment(
    env_id: String,
    state: State<'_, ConfigState>,
) -> Result<(), String> {
    let service = state.service.lock().map_err(|e| e.to_string())?;

    let mut config = service.load_config()?;

    if config.environments.remove(&env_id).is_none() {
        return Err("环境不存在".to_string());
    }

    service.save_config(config)
}

// 导出配置
#[tauri::command]
pub async fn export_config(
    env_id: Option<String>,
    state: State<'_, ConfigState>,
) -> Result<String, String> {
    let service = state.service.lock().map_err(|e| e.to_string())?;

    let config = service.load_config()?;

    let export_data = match env_id {
        Some(id) => {
            let env = config.environments.get(&id).ok_or("环境不存在")?;
            serde_json::to_string_pretty(env)
        }
        None => serde_json::to_string_pretty(&config),
    };

    export_data.map_err(|e| e.to_string())
}

/// 导出选中的环境到指定文件（路径来自系统保存对话框）。
///
/// 空选择或环境 id 不存在时返回 Err，错误信息包含「环境」。
#[tauri::command]
pub async fn export_environments_to_file(
    env_ids: Vec<String>,
    file_path: String,
    state: State<'_, ConfigState>,
) -> Result<(), String> {
    let service = state.service.lock().map_err(|e| e.to_string())?;
    let config = service.load_config()?;

    let environments = crate::services::config_io::collect_environments(&config, &env_ids)?;
    crate::services::config_io::write_export_file(&environments, std::path::Path::new(&file_path))
}

// 导入配置
#[tauri::command]
pub async fn import_config(json_str: String, state: State<'_, ConfigState>) -> Result<(), String> {
    let service = state.service.lock().map_err(|e| e.to_string())?;

    let mut config = service.load_config()?;

    // 作为环境导入
    if let Ok(env) = serde_json::from_str::<EnvironmentConfig>(&json_str) {
        let validation = service.validate_environment(&env);
        if !validation.valid {
            return Err(validation.errors.join(", "));
        }
        config.environments.insert(env.id.clone(), env);
    } else if let Ok(app) = serde_json::from_str::<AppConfig>(&json_str) {
        for (id, env) in app.environments {
            config.environments.insert(id, env);
        }
    } else {
        return Err("无效的配置数据".to_string());
    }

    service.save_config(config)
}

/// 预览导入内容：解析 JSON、复用 `ConfigService::validate_environment` 校验，
/// 并与现有环境做 host+port 冲突检测；不写配置。
#[tauri::command]
pub async fn preview_import_config(
    json_str: String,
    state: State<'_, ConfigState>,
) -> Result<crate::services::config_io::ImportPreview, String> {
    let service = state.service.lock().map_err(|e| e.to_string())?;
    crate::services::config_io::preview_import_config(&service, &json_str)
}

/// 应用导入：按用户勾选的冲突项覆盖、未勾选保持不动、非冲突项追加。
///
/// `overwrite_conflicts` 为冲突选择键，可传导入项 id、现有环境 id 或 `host:port`
/// （对应预览 `conflicts[*].imported.id` / `.existing.id` / 主机+端口）。
/// 返回新增/覆盖/跳过数量，供前端提示。
#[tauri::command]
pub async fn apply_import_config(
    json_str: String,
    overwrite_conflicts: Vec<String>,
    state: State<'_, ConfigState>,
) -> Result<crate::services::config_io::ImportResult, String> {
    let service = state.service.lock().map_err(|e| e.to_string())?;
    crate::services::config_io::apply_import_config(&service, &json_str, &overwrite_conflicts)
}
