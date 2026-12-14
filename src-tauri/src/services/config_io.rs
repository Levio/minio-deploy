use std::collections::HashMap;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::models::config::{AppConfig, EnvironmentConfig, ValidationResult};
use crate::services::config::ConfigService;

/// 导出文件的格式标识，导入时据此识别「环境导出包」。
pub const EXPORT_FORMAT: &str = "frontend-deploy-env-export";
/// 导出文件格式版本。
pub const EXPORT_VERSION: u32 = 1;

/// 环境导出文件的顶层结构。
///
/// 导出时 `environments[*].minio.secret_key` 为明文（`load_config` 已解密），
/// 便于换机后直接导入；落盘配置本身仍由 `ConfigService` 加密存储。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnvironmentExportPayload {
    pub format: String,
    pub version: u32,
    pub exported_at: String,
    pub environments: Vec<EnvironmentConfig>,
}

/// 按用户勾选的环境 id 从当前配置中取出环境（保持勾选顺序，重复 id 去重）。
///
/// 空选择或 id 不存在都返回明确错误，避免导出空文件或静默漏项。
pub fn collect_environments(
    config: &AppConfig,
    env_ids: &[String],
) -> Result<Vec<EnvironmentConfig>, String> {
    if env_ids.is_empty() {
        return Err("请至少选择一个环境进行导出".to_string());
    }

    let mut selected = Vec::with_capacity(env_ids.len());
    for id in env_ids {
        if selected.iter().any(|env: &EnvironmentConfig| env.id == *id) {
            continue;
        }
        let env = config
            .environments
            .get(id)
            .ok_or_else(|| format!("环境不存在: {}", id))?;
        selected.push(env.clone());
    }

    Ok(selected)
}

/// 把选中的环境序列化为带格式标识的导出 JSON 字符串。
pub fn serialize_export_payload(environments: &[EnvironmentConfig]) -> Result<String, String> {
    if environments.is_empty() {
        return Err("请至少选择一个环境进行导出".to_string());
    }

    let payload = EnvironmentExportPayload {
        format: EXPORT_FORMAT.to_string(),
        version: EXPORT_VERSION,
        exported_at: chrono::Utc::now().to_rfc3339(),
        environments: environments.to_vec(),
    };

    serde_json::to_string_pretty(&payload).map_err(|e| format!("导出配置序列化失败: {}", e))
}

/// 把选中的环境写入指定文件（导出内容为空时返回 Err）。
pub fn write_export_file(
    environments: &[EnvironmentConfig],
    file_path: &Path,
) -> Result<(), String> {
    let content = serialize_export_payload(environments)?;
    fs::write(file_path, content).map_err(|e| format!("写入导出文件失败: {}", e))
}

/// 导入预览中的一条冲突：导入项与现有环境的 `minio.host + minio.port` 完全相同。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportConflict {
    pub imported: EnvironmentConfig,
    pub existing: EnvironmentConfig,
}

/// 导入预览中校验失败的环境及原因。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvalidImportEnvironment {
    /// 在导入 JSON 环境数组中的下标，便于前端定位。
    pub index: usize,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub reason: String,
}

/// 导入预览：只做解析/校验/冲突检测，不写配置。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportPreview {
    /// 可直接新增的环境。
    pub environments: Vec<EnvironmentConfig>,
    /// 与现有环境主机+端口相同的环境。
    pub conflicts: Vec<ImportConflict>,
    /// 校验失败、不会导入的环境。
    pub invalid: Vec<InvalidImportEnvironment>,
}

/// 解析导入 JSON，得到候选环境列表（不校验、不落盘）。
///
/// 支持三种输入：
/// - 导出包 `{ "format": "frontend-deploy-env-export", ... }`；
/// - 整个 AppConfig JSON（`environments` 为对象）；
/// - 旧的单环境 JSON（顶层直接是 EnvironmentConfig）。
///
/// 解析失败或格式不符返回明确 Err（信息含「配置」或「格式」）。
pub fn parse_import_environments(json_str: &str) -> Result<Vec<EnvironmentConfig>, String> {
    let value: serde_json::Value =
        serde_json::from_str(json_str).map_err(|e| format!("配置格式解析失败: {}", e))?;

    let object = value
        .as_object()
        .ok_or_else(|| "无法识别的配置格式：顶层必须是 JSON 对象".to_string())?;

    // 1) 带格式标识的导出包
    if let Some(format_value) = object.get("format") {
        let format = format_value.as_str().unwrap_or_default();
        if format != EXPORT_FORMAT {
            return Err(format!("不支持的配置格式: {}", format));
        }
        if let Some(version) = object.get("version").and_then(|v| v.as_u64()) {
            if version > EXPORT_VERSION as u64 {
                return Err(format!(
                    "不支持的配置格式版本: {}（当前支持 {}）",
                    version, EXPORT_VERSION
                ));
            }
        }
        let payload: EnvironmentExportPayload =
            serde_json::from_value(value).map_err(|e| format!("配置格式不正确: {}", e))?;
        return Ok(payload.environments);
    }

    // 2) 旧的整体 AppConfig（environments 为对象）或导出包的 environments 数组
    match object.get("environments") {
        Some(serde_json::Value::Array(items)) => {
            let environments: Vec<EnvironmentConfig> =
                serde_json::from_value(serde_json::Value::Array(items.clone()))
                    .map_err(|e| format!("配置格式不正确: {}", e))?;
            Ok(environments)
        }
        Some(serde_json::Value::Object(map)) => {
            let environments: HashMap<String, EnvironmentConfig> =
                serde_json::from_value(serde_json::Value::Object(map.clone()))
                    .map_err(|e| format!("配置格式不正确: {}", e))?;
            let mut list: Vec<EnvironmentConfig> = environments.into_values().collect();
            // HashMap 顺序不稳定，按 id 排序保证预览/导入顺序可预期
            list.sort_by(|a, b| a.id.cmp(&b.id));
            Ok(list)
        }
        Some(_) => Err("无法识别的配置格式：environments 字段不是数组或对象".to_string()),
        None => {
            // 3) 旧的单环境 JSON：顶层直接是一个 EnvironmentConfig
            if object.contains_key("id") && object.contains_key("minio") {
                let env: EnvironmentConfig =
                    serde_json::from_value(value).map_err(|e| format!("配置格式不正确: {}", e))?;
                return Ok(vec![env]);
            }
            Err("无法识别的配置格式：缺少 environments 字段".to_string())
        }
    }
}

/// 在现有配置中查找与导入项主机+端口相同的环境（多命中时按 id 排序取第一个）。
fn find_conflict<'a>(
    existing: &'a AppConfig,
    imported: &EnvironmentConfig,
) -> Option<&'a EnvironmentConfig> {
    let mut matched: Vec<&EnvironmentConfig> = existing
        .environments
        .values()
        .filter(|env| {
            env.minio.host == imported.minio.host && env.minio.port == imported.minio.port
        })
        .collect();
    matched.sort_by(|a, b| a.id.cmp(&b.id));
    matched.into_iter().next()
}

/// 用现有配置 + 校验函数构建导入预览（纯计算，不写磁盘）。
pub fn build_import_preview<F>(
    existing: &AppConfig,
    environments: Vec<EnvironmentConfig>,
    validate: F,
) -> ImportPreview
where
    F: Fn(&EnvironmentConfig) -> ValidationResult,
{
    let mut addable = Vec::new();
    let mut conflicts = Vec::new();
    let mut invalid = Vec::new();

    for (index, env) in environments.into_iter().enumerate() {
        let validation = validate(&env);
        if !validation.valid {
            invalid.push(InvalidImportEnvironment {
                index,
                name: env.name.clone(),
                host: env.minio.host.clone(),
                port: env.minio.port,
                reason: validation.errors.join("；"),
            });
            continue;
        }

        match find_conflict(existing, &env) {
            Some(existing_env) => conflicts.push(ImportConflict {
                imported: env,
                existing: existing_env.clone(),
            }),
            None => addable.push(env),
        }
    }

    ImportPreview {
        environments: addable,
        conflicts,
        invalid,
    }
}

/// 解析并预览导入内容：不写配置，只返回可新增/冲突/非法三项。
///
/// 每个环境都复用 [`ConfigService::validate_environment`] 校验。
pub fn preview_import_config(
    service: &ConfigService,
    json_str: &str,
) -> Result<ImportPreview, String> {
    let environments = parse_import_environments(json_str)?;
    let existing = service.load_config()?;
    Ok(build_import_preview(&existing, environments, |env| {
        service.validate_environment(env)
    }))
}

/// 一次导入的执行结果：新增数 / 覆盖数 / 跳过数（非法项 + 未勾选覆盖的冲突项）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportResult {
    pub added: usize,
    pub overwritten: usize,
    pub skipped: usize,
}

/// 判断某条冲突是否被用户勾选覆盖。
///
/// 前端复选框可传导入项 id、现有环境 id，或 `host:port`，三者任一命中即视为勾选。
fn is_conflict_selected(conflict: &ImportConflict, chosen_conflicts: &[String]) -> bool {
    let host_port = format!(
        "{}:{}",
        conflict.imported.minio.host, conflict.imported.minio.port
    );

    chosen_conflicts.iter().any(|key| {
        let key = key.trim();
        !key.is_empty()
            && (key == conflict.imported.id || key == conflict.existing.id || key == host_port)
    })
}

/// 为「id 与现有环境重复但 host+port 不同」的导入项生成新的唯一 id。
fn regenerate_environment_id(
    existing: &HashMap<String, EnvironmentConfig>,
    original_id: &str,
) -> String {
    let stem = match original_id.trim() {
        "" => "env",
        value => value,
    };
    let seed = chrono::Utc::now().timestamp_millis();

    let mut candidate = format!("{}-{}", stem, seed);
    let mut counter = 1;
    while existing.contains_key(&candidate) {
        counter += 1;
        candidate = format!("{}-{}-{}", stem, seed, counter);
    }
    candidate
}

/// 应用导入：先按 [`preview_import_config`] 的同一套规则解析/校验/冲突检测，再落盘。
///
/// 规则：
/// - 勾选覆盖的冲突项保留现有环境 id，用导入项的 name/minio/description 等替换并刷新 `updated_at`；
/// - 未勾选的冲突项保持现有环境不动（计入 `skipped`）；
/// - 非冲突项作为新环境追加；若 id 与现有环境重复但 host+port 不同，重新生成 id 避免覆盖；
/// - 校验失败的环境不导入并计入 `skipped`。
pub fn apply_import_config(
    service: &ConfigService,
    json_str: &str,
    chosen_conflicts: &[String],
) -> Result<ImportResult, String> {
    let environments = parse_import_environments(json_str)?;
    let mut config = service.load_config()?;
    let preview = build_import_preview(&config, environments, |env| {
        service.validate_environment(env)
    });

    let mut result = ImportResult {
        added: 0,
        overwritten: 0,
        skipped: preview.invalid.len(),
    };
    let now = chrono::Utc::now().to_rfc3339();

    // 1) 冲突项：勾选的覆盖（保留现有 id 与创建时间），未勾选的保持不动
    for conflict in &preview.conflicts {
        if !is_conflict_selected(conflict, chosen_conflicts) {
            result.skipped += 1;
            continue;
        }

        let mut replacement = conflict.imported.clone();
        replacement.id = conflict.existing.id.clone();
        replacement.created_at = conflict.existing.created_at.clone();
        replacement.updated_at = now.clone();

        config
            .environments
            .insert(replacement.id.clone(), replacement);
        result.overwritten += 1;
    }

    // 2) 非冲突项：追加；id 撞车但主机+端口不同时重生成 id
    for environment in preview.environments {
        let mut environment = environment;
        if config.environments.contains_key(&environment.id) {
            environment.id =
                regenerate_environment_id(&config.environments, &environment.id);
        }
        config
            .environments
            .insert(environment.id.clone(), environment);
        result.added += 1;
    }

    service.save_config(config)?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::config::MinioConfig;
    use std::collections::HashMap;
    use tempfile::tempdir;

    fn sample_env(
        id: &str,
        name: &str,
        secret_key: &str,
        host: &str,
        port: u16,
    ) -> EnvironmentConfig {
        EnvironmentConfig {
            id: id.to_string(),
            name: name.to_string(),
            minio: MinioConfig {
                host: host.to_string(),
                port,
                access_key: format!("{}-access", id),
                secret_key: secret_key.to_string(),
                bucket: Some("static".to_string()),
                prefix: "dev".to_string(),
                region: None,
                use_ssl: false,
            },
            description: Some(format!("{} 描述", name)),
            created_at: "2026-01-01T00:00:00Z".to_string(),
            updated_at: "2026-01-01T00:00:00Z".to_string(),
        }
    }

    // T-1-a1：两个环境导出后可解析，格式标识/版本/数量/id/secret_key 均保持原样。
    #[test]
    fn t1_a1_export_payload_keeps_format_version_and_secrets() {
        let envs = vec![
            sample_env("env-a", "环境A", "s1", "10.0.0.1", 9000),
            sample_env("env-b", "环境B", "s2", "10.0.0.2", 9001),
        ];

        let json = serialize_export_payload(&envs).expect("两个环境应能正常序列化");
        let payload: EnvironmentExportPayload =
            serde_json::from_str(&json).expect("导出内容应能反序列化");

        assert_eq!(payload.format, "frontend-deploy-env-export");
        assert_eq!(payload.version, 1);
        assert_eq!(payload.environments.len(), 2);
        assert_eq!(payload.environments[0].id, "env-a");
        assert_eq!(payload.environments[0].minio.secret_key, "s1");
        assert_eq!(payload.environments[1].id, "env-b");
        assert_eq!(payload.environments[1].minio.secret_key, "s2");
    }

    // T-1-a2：空选择必须报错，且错误信息包含「环境」。
    #[test]
    fn t1_a2_empty_selection_returns_error_containing_environment() {
        let err = serialize_export_payload(&[]).expect_err("空选择必须返回错误");
        assert!(err.contains("环境"), "错误信息应包含「环境」: {}", err);
    }

    // T-1-a2 补充：按 id 收集时，空 id 列表同样报错且包含「环境」。
    #[test]
    fn t1_a2_collect_empty_ids_returns_error_containing_environment() {
        let config = AppConfig {
            version: "0.0.1".to_string(),
            environments: HashMap::new(),
            default_environment: None,
            auto_backup: None,
            log_level: None,
            pkgs: Vec::new(),
            nexus: None,
        };

        let err = collect_environments(&config, &[]).expect_err("空 id 列表必须返回错误");
        assert!(err.contains("环境"), "错误信息应包含「环境」: {}", err);
    }

    // T-1-a2 补充：写文件入口在空选择时同样报错，且不会留下空的导出文件。
    #[test]
    fn t1_a2_write_export_file_rejects_empty_selection() {
        let dir = tempdir().unwrap();
        let file_path = dir.path().join("empty-export.json");

        let err = write_export_file(&[], &file_path).expect_err("空选择写文件必须返回错误");
        assert!(err.contains("环境"), "错误信息应包含「环境」: {}", err);
        assert!(!file_path.exists(), "空选择不应创建导出文件");
    }

    // T-1-a3：按 1 个环境 id 选中的环境写入临时文件，读回后可解析且只含该环境。
    #[test]
    fn t1_a3_write_export_file_creates_parseable_json() {
        let dir = tempdir().unwrap();
        let file_path = dir.path().join("environments-export.json");
        let env = sample_env("env-a", "环境A", "s1", "10.0.0.1", 9000);
        let mut environments = HashMap::new();
        environments.insert(env.id.clone(), env);
        let config = AppConfig {
            version: "0.0.1".to_string(),
            environments,
            default_environment: None,
            auto_backup: None,
            log_level: None,
            pkgs: Vec::new(),
            nexus: None,
        };

        let selected =
            collect_environments(&config, &["env-a".to_string()]).expect("选中环境应能取到");
        write_export_file(&selected, &file_path).expect("写导出文件应成功");

        let raw = fs::read_to_string(&file_path).expect("应能读回导出文件");
        let payload: EnvironmentExportPayload =
            serde_json::from_str(&raw).expect("文件内容应为合法导出 JSON");
        assert_eq!(payload.format, "frontend-deploy-env-export");
        assert_eq!(payload.environments.len(), 1);
        assert_eq!(payload.environments[0].id, "env-a");
        assert_eq!(payload.environments[0].minio.secret_key, "s1");
    }

    /// 在临时目录建一个 ConfigService，并把给定环境写入落盘配置。
    fn service_with_environments(
        dir: &tempfile::TempDir,
        environments: Vec<EnvironmentConfig>,
    ) -> ConfigService {
        let service =
            ConfigService::from_dir(dir.path().to_path_buf()).expect("临时配置服务应能创建");
        let mut config = AppConfig::default();
        for env in environments {
            config.environments.insert(env.id.clone(), env);
        }
        service.save_config(config).expect("初始配置应能保存");
        service
    }

    // T-2-a1：现有 A(10.1.1.1:9000)，导入 A'(同 host+port) 与 B(10.1.1.2:9000)
    // → 冲突 1 条（A 与 A'），可新增 1 条（仅 B）。
    #[test]
    fn t2_a1_preview_splits_conflicts_and_addable_environments() {
        let dir = tempdir().unwrap();
        let existing = sample_env("env-a", "环境A", "secret-a", "10.1.1.1", 9000);
        let service = service_with_environments(&dir, vec![existing]);

        let incoming = vec![
            sample_env(
                "env-a-imported",
                "环境A-导入",
                "secret-a2",
                "10.1.1.1",
                9000,
            ),
            sample_env("env-b", "环境B", "secret-b", "10.1.1.2", 9000),
        ];
        let json = serialize_export_payload(&incoming).expect("导入数据应能序列化");

        let preview = preview_import_config(&service, &json).expect("预览应成功");

        assert_eq!(
            preview.conflicts.len(),
            1,
            "host+port 相同的 A 与 A' 应只产生 1 条冲突"
        );
        assert_eq!(preview.conflicts[0].existing.id, "env-a");
        assert_eq!(preview.conflicts[0].imported.id, "env-a-imported");
        assert_eq!(preview.conflicts[0].imported.minio.host, "10.1.1.1");
        assert_eq!(preview.conflicts[0].imported.minio.port, 9000);

        assert_eq!(
            preview.environments.len(),
            1,
            "只有 B 能直接新增，冲突项不应出现在 environments"
        );
        assert_eq!(preview.environments[0].id, "env-b");
        assert!(preview.invalid.is_empty(), "两套数据本身都合法");
    }

    // T-2-a2：name 为空的环境进入 invalid（原因含「环境名称」），且不出现在
    // environments / conflicts 中。
    #[test]
    fn t2_a2_preview_marks_invalid_environment_name() {
        let dir = tempdir().unwrap();
        let service = service_with_environments(&dir, vec![]);

        let bad = sample_env("env-bad", "", "secret-bad", "10.9.9.9", 9000);
        let good = sample_env("env-ok", "环境OK", "secret-ok", "10.9.9.8", 9000);
        let json = serialize_export_payload(&[bad, good]).expect("导入数据应能序列化");

        let preview = preview_import_config(&service, &json).expect("预览应成功");

        assert_eq!(preview.invalid.len(), 1, "name 为空的环境应恰好 1 条");
        assert!(
            preview.invalid[0].reason.contains("环境名称"),
            "invalid 原因应包含「环境名称」: {}",
            preview.invalid[0].reason
        );
        assert_eq!(preview.invalid[0].name, "");
        assert!(preview.invalid[0].reason.contains("不能为空"));
        assert!(
            preview.environments.iter().all(|env| env.id != "env-bad"),
            "非法环境不应出现在 environments"
        );
        assert!(
            preview
                .conflicts
                .iter()
                .all(|conflict| conflict.imported.id != "env-bad"),
            "非法环境不应出现在 conflicts"
        );
        assert_eq!(preview.environments.len(), 1);
        assert_eq!(preview.environments[0].id, "env-ok");
    }

    // T-2-a3：旧的单环境 JSON（无 format 字段）也能预览，environments=1 且 invalid 为空。
    #[test]
    fn t2_a3_preview_accepts_legacy_single_environment_json() {
        let dir = tempdir().unwrap();
        let service = service_with_environments(&dir, vec![]);

        let env = sample_env("env-legacy", "旧环境", "secret-legacy", "10.2.2.2", 9000);
        let json = serde_json::to_string_pretty(&env).expect("单环境 JSON 应能序列化");
        assert!(!json.contains("\"format\""), "旧格式不应含 format 字段");

        let preview = preview_import_config(&service, &json).expect("旧格式应能预览");

        assert_eq!(preview.environments.len(), 1);
        assert!(preview.invalid.is_empty(), "旧格式单环境应通过校验");
        assert!(preview.conflicts.is_empty(), "空配置下不存在冲突");
        assert_eq!(preview.environments[0].id, "env-legacy");
        assert_eq!(preview.environments[0].minio.secret_key, "secret-legacy");
    }

    // T-2 补充：整个 AppConfig JSON（environments 为对象）也能预览并识别冲突。
    #[test]
    fn t2_extra_preview_accepts_legacy_app_config_json() {
        let dir = tempdir().unwrap();
        let existing = sample_env("env-a", "环境A", "secret-a", "10.3.3.3", 9000);
        let service = service_with_environments(&dir, vec![existing]);

        let incoming = sample_env("env-a2", "环境A2", "secret-a2", "10.3.3.3", 9000);
        let mut config = AppConfig::default();
        config.environments.insert(incoming.id.clone(), incoming);
        let json = serde_json::to_string_pretty(&config).expect("AppConfig JSON 应能序列化");

        let preview = preview_import_config(&service, &json).expect("整体配置应能预览");

        assert_eq!(preview.conflicts.len(), 1);
        assert_eq!(preview.conflicts[0].existing.id, "env-a");
        assert_eq!(preview.conflicts[0].imported.id, "env-a2");
        assert!(preview.environments.is_empty());
    }

    // T-2 补充：空对象 `{}` 无法识别，返回含「配置」的明确错误。
    #[test]
    fn t2_extra_preview_rejects_unknown_format() {
        let dir = tempdir().unwrap();
        let service = service_with_environments(&dir, vec![]);

        let err = preview_import_config(&service, "{}").expect_err("空对象不能作为导入数据");
        assert!(err.contains("配置"), "错误信息应包含「配置」: {}", err);
    }

    // T-2 补充：预览只读——调用前后落盘配置逐字节不变，冲突/可新增项都不落地。
    #[test]
    fn t2_extra_preview_does_not_write_config() {
        let dir = tempdir().unwrap();
        let existing = sample_env("env-a", "环境A", "secret-a", "10.1.1.1", 9000);
        let service = service_with_environments(&dir, vec![existing]);

        let config_path = dir.path().join("config.json");
        let before = fs::read_to_string(&config_path).expect("初始配置应已落盘");

        let imported_a = sample_env(
            "env-a-imported",
            "环境A-导入",
            "secret-a2",
            "10.1.1.1",
            9000,
        );
        let imported_b = sample_env("env-b", "环境B", "secret-b", "10.1.1.2", 9000);
        let json = serialize_export_payload(&[imported_a, imported_b]).expect("导入数据应能序列化");

        let preview = preview_import_config(&service, &json).expect("预览应成功");
        assert_eq!(preview.conflicts.len(), 1, "A' 应被识别为冲突");
        assert_eq!(preview.environments.len(), 1, "B 应为可新增项");

        let after = fs::read_to_string(&config_path).expect("预览后配置应仍存在");
        assert_eq!(after, before, "预览不应改写落盘配置");

        let config = service.load_config().expect("应能加载配置");
        assert_eq!(config.environments.len(), 1, "预览不应新增环境");
        let a = config.environments.get("env-a").expect("原环境应保留");
        assert_eq!(a.name, "环境A", "预览不应覆盖原环境 name");
        assert_eq!(a.updated_at, "2026-01-01T00:00:00Z", "预览不应更新原环境");
        assert!(
            !config.environments.contains_key("env-b"),
            "预览不应把可新增项直接写入配置"
        );
    }

    /// 按 id 取已加载配置里的环境（不存在则 panic）。
    fn loaded_env(service: &ConfigService, id: &str) -> EnvironmentConfig {
        service
            .load_config()
            .expect("应能加载配置")
            .environments
            .remove(id)
            .unwrap_or_else(|| panic!("配置中应存在环境 {}", id))
    }

    // T-3-a1：勾选覆盖冲突 A' 后，现有 A 的 id 保留，name/access_key 换成 A' 的值；
    // 非冲突项 B 新增。
    #[test]
    fn t3_a1_apply_overwrites_selected_conflict_keeping_existing_id() {
        let dir = tempdir().unwrap();
        let existing = sample_env("env-a", "环境A", "secret-a", "10.1.1.1", 9000);
        let service = service_with_environments(&dir, vec![existing]);

        let mut imported_a = sample_env(
            "env-a-imported",
            "环境A-导入",
            "secret-a2",
            "10.1.1.1",
            9000,
        );
        imported_a.minio.access_key = "access-key-a-imported".to_string();
        imported_a.description = Some("导入后的描述".to_string());
        let imported_b = sample_env("env-b", "环境B", "secret-b", "10.1.1.2", 9000);

        let json = serialize_export_payload(&[imported_a, imported_b]).expect("导入数据应能序列化");

        let result = apply_import_config(&service, &json, &["env-a-imported".to_string()])
            .expect("导入应成功");

        assert_eq!(result.overwritten, 1, "只应覆盖 1 条冲突");
        assert_eq!(result.added, 1, "只应新增 B");
        assert_eq!(result.skipped, 0, "没有非法项、冲突项已勾选");

        let config = service.load_config().expect("应能重新加载配置");
        let a = config
            .environments
            .get("env-a")
            .expect("覆盖后应保留现有环境 id env-a");
        assert_eq!(a.minio.host, "10.1.1.1");
        assert_eq!(a.minio.port, 9000);
        assert_eq!(a.name, "环境A-导入", "name 应换成导入项的值");
        assert_eq!(
            a.minio.access_key, "access-key-a-imported",
            "minio.access_key 应换成导入项的值"
        );
        assert_eq!(
            a.description,
            Some("导入后的描述".to_string()),
            "description 应换成导入项的值"
        );
        assert_eq!(a.minio.secret_key, "secret-a2", "密钥应换成导入项的值");
        assert_eq!(
            a.created_at, "2026-01-01T00:00:00Z",
            "覆盖应保留现有环境的创建时间"
        );
        assert_ne!(
            a.updated_at, "2026-01-01T00:00:00Z",
            "覆盖应更新 updated_at"
        );
        assert!(
            !config.environments.contains_key("env-a-imported"),
            "冲突项不应以导入 id 另存一份"
        );

        let b = config
            .environments
            .get("env-b")
            .expect("非冲突项 B 应新增");
        assert_eq!(b.minio.host, "10.1.1.2");
        assert_eq!(config.environments.len(), 2);
    }

    // T-3-a2：不勾选任何覆盖项时，现有 A 保持原 name，仅 B 新增（环境数 +1）。
    #[test]
    fn t3_a2_apply_without_overwrite_keeps_existing_and_adds_only_new() {
        let dir = tempdir().unwrap();
        let existing = sample_env("env-a", "环境A", "secret-a", "10.1.1.1", 9000);
        let service = service_with_environments(&dir, vec![existing]);
        let before = service.load_config().unwrap().environments.len();

        let imported_a = sample_env(
            "env-a-imported",
            "环境A-导入",
            "secret-a2",
            "10.1.1.1",
            9000,
        );
        let imported_b = sample_env("env-b", "环境B", "secret-b", "10.1.1.2", 9000);
        let json = serialize_export_payload(&[imported_a, imported_b]).expect("导入数据应能序列化");

        let result = apply_import_config(&service, &json, &[]).expect("导入应成功");

        assert_eq!(result.added, 1, "只有 B 属于非冲突项");
        assert_eq!(result.overwritten, 0, "未勾选覆盖不应覆盖任何环境");
        assert_eq!(result.skipped, 1, "未勾选的冲突项应计入跳过");

        let config = service.load_config().expect("应能重新加载配置");
        assert_eq!(
            config.environments.len(),
            before + 1,
            "环境总数应只 +1（仅 B 新增）"
        );
        let a = config.environments.get("env-a").expect("原 A 应保留");
        assert_eq!(a.name, "环境A", "未勾选的冲突项不应改动原 name");
        assert_eq!(a.minio.secret_key, "secret-a");
        assert_eq!(a.updated_at, "2026-01-01T00:00:00Z", "原环境不应被更新");
        assert!(
            !config.environments.contains_key("env-a-imported"),
            "未勾选的冲突项不应导入"
        );
        assert!(config.environments.contains_key("env-b"), "B 应已新增");
    }

    // T-3-a3：导入项 id 与现有环境相同但 host+port 不同 → 重生成 id，两条并存，
    // 原环境 name 不被替换。
    #[test]
    fn t3_a3_apply_regenerates_id_when_id_collides_but_host_differs() {
        let dir = tempdir().unwrap();
        let existing = sample_env("env-a", "原环境", "secret-old", "10.4.4.4", 9000);
        let service = service_with_environments(&dir, vec![existing]);
        let before = service.load_config().unwrap().environments.len();

        let imported = sample_env("env-a", "导入同名环境", "secret-new", "10.4.4.5", 9000);
        let json = serialize_export_payload(&[imported]).expect("导入数据应能序列化");

        let result = apply_import_config(&service, &json, &[]).expect("导入应成功");
        assert_eq!(result.added, 1);
        assert_eq!(result.overwritten, 0, "host 不同不应视为冲突覆盖");

        let config = service.load_config().expect("应能重新加载配置");
        assert_eq!(
            config.environments.len(),
            before + 1,
            "应并存原环境与重生成 id 的新环境（数量 +1）"
        );

        let original = config
            .environments
            .get("env-a")
            .expect("原环境 id 应保留");
        assert_eq!(original.name, "原环境", "原环境 name 不应被替换");
        assert_eq!(original.minio.host, "10.4.4.4");
        assert_eq!(
            original.minio.secret_key, "secret-old",
            "原环境 minio.secret_key 不应被替换"
        );

        let new_entries: Vec<&EnvironmentConfig> = config
            .environments
            .values()
            .filter(|env| env.id != "env-a")
            .collect();
        assert_eq!(new_entries.len(), 1, "应有且仅有 1 条重生成 id 的新环境");
        assert_ne!(new_entries[0].id, "env-a", "新环境 id 必须重新生成");
        assert_eq!(new_entries[0].name, "导入同名环境");
        assert_eq!(new_entries[0].minio.host, "10.4.4.5");
        assert_eq!(new_entries[0].minio.secret_key, "secret-new");
    }

    // T-3 补充：勾选冲突时也接受现有环境 id 作为键（前端复选框可能用它），
    // 避免因键形式不同导致「勾选了却没覆盖」。
    #[test]
    fn t3_extra_apply_accepts_existing_id_as_conflict_key() {
        let dir = tempdir().unwrap();
        let existing = sample_env("env-a", "环境A", "secret-a", "10.1.1.1", 9000);
        let service = service_with_environments(&dir, vec![existing]);

        let imported_a = sample_env(
            "env-a-imported",
            "环境A-导入",
            "secret-a2",
            "10.1.1.1",
            9000,
        );
        let json = serialize_export_payload(&[imported_a]).expect("导入数据应能序列化");

        let result = apply_import_config(&service, &json, &["env-a".to_string()])
            .expect("导入应成功");

        assert_eq!(result.overwritten, 1);
        assert_eq!(result.added, 0);
        assert_eq!(result.skipped, 0);
        let a = loaded_env(&service, "env-a");
        assert_eq!(a.name, "环境A-导入", "按现有环境 id 勾选也应覆盖");
    }

    // T-6-a1 兼容回归：旧的单环境 JSON（顶层直接是 EnvironmentConfig、无 format 字段）
    // 不仅能预览，也能完整走导入落盘，id/secret_key/主机端口原样保留。
    #[test]
    fn t6_a1_legacy_single_environment_json_applies_without_field_loss() {
        let dir = tempdir().unwrap();
        let service = service_with_environments(&dir, vec![]);

        let env = sample_env("env-legacy", "旧环境", "secret-legacy", "10.6.6.6", 9000);
        let json = serde_json::to_string_pretty(&env).expect("单环境 JSON 应能序列化");
        assert!(!json.contains("\"format\""), "旧格式不应含 format 字段");

        let preview = preview_import_config(&service, &json).expect("旧格式应能预览");
        assert_eq!(preview.environments.len(), 1);
        assert!(preview.invalid.is_empty(), "旧格式单环境应通过校验");

        let result = apply_import_config(&service, &json, &[]).expect("旧格式应能导入");
        assert_eq!(result.added, 1);
        assert_eq!(result.overwritten, 0);
        assert_eq!(result.skipped, 0);

        let loaded = loaded_env(&service, "env-legacy");
        assert_eq!(loaded.name, "旧环境");
        assert_eq!(loaded.minio.host, "10.6.6.6");
        assert_eq!(loaded.minio.port, 9000);
        assert_eq!(
            loaded.minio.secret_key, "secret-legacy",
            "旧格式导入应原样保留 secret_key"
        );
    }

    // T-6-a2 兼容回归：整个 AppConfig JSON（environments 为对象）可一次性预览并导入
    // 全部环境，不会被当成单环境或报格式错误。
    #[test]
    fn t6_a2_legacy_app_config_json_applies_all_environments() {
        let dir = tempdir().unwrap();
        let service = service_with_environments(&dir, vec![]);

        let mut legacy = AppConfig::default();
        for env in [
            sample_env("env-a2a", "环境A2", "secret-a2a", "10.7.7.1", 9000),
            sample_env("env-a2b", "环境B2", "secret-b2b", "10.7.7.2", 9001),
        ] {
            legacy.environments.insert(env.id.clone(), env);
        }
        let json = serde_json::to_string_pretty(&legacy).expect("AppConfig JSON 应能序列化");
        assert!(
            json.contains("\"environments\""),
            "整体配置应把 environments 序列化为对象"
        );

        let preview = preview_import_config(&service, &json).expect("整体配置应能预览");
        assert_eq!(preview.environments.len(), 2);
        assert!(preview.conflicts.is_empty(), "空配置下不应有冲突");
        assert!(preview.invalid.is_empty(), "整体配置中的环境应全部合法");

        let result = apply_import_config(&service, &json, &[]).expect("整体配置应能导入");
        assert_eq!(result.added, 2);
        assert_eq!(result.overwritten, 0);
        assert_eq!(result.skipped, 0);

        let config = service.load_config().expect("应能重新加载配置");
        assert_eq!(config.environments.len(), 2);
        let a = config
            .environments
            .get("env-a2a")
            .expect("env-a2a 应已导入");
        assert_eq!(a.minio.host, "10.7.7.1");
        assert_eq!(a.minio.port, 9000);
        assert_eq!(a.minio.secret_key, "secret-a2a");
        let b = config
            .environments
            .get("env-a2b")
            .expect("env-a2b 应已导入");
        assert_eq!(b.minio.host, "10.7.7.2");
        assert_eq!(b.minio.port, 9001);
        assert_eq!(b.minio.secret_key, "secret-b2b");
    }
}
