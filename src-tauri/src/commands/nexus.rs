use std::path::Path;
use std::time::Duration;
use tauri::State;

use crate::commands::config::ConfigState;
use crate::models::config::NexusConfig;
use crate::models::deploy::{DeployAction, DeployVersion};
use crate::models::nexus::NexusAsset;
use crate::services::minio::MinioService;
use crate::services::nexus::{
    build_http_client, deploy_version_from_file_name, encode_path, normalize_base_url,
    parse_asset_path, NexusService,
};
use crate::utils::archive;

/// 拼接 Nexus 状态探测地址；base_url 只允许 http/https，避免命令收到非法地址后 panic
fn nexus_status_url(base_url: &str) -> Result<String, String> {
    let base = base_url.trim().trim_end_matches('/');
    if base.is_empty() {
        return Err("Nexus 地址不能为空".to_string());
    }
    if !(base.starts_with("http://") || base.starts_with("https://")) {
        return Err("Nexus 地址必须以 http:// 或 https:// 开头".to_string());
    }
    Ok(format!("{}/service/rest/v1/status", base))
}

/// 将上游 HTTP 状态映射为可读的成功/失败信息。
///
/// 失败时错误文本必须包含 HTTP 状态码，便于用户判定是地址、权限还是网络问题；
/// `test_nexus_connection` 复用该函数，单测可直接覆盖 404 等错误映射。
fn map_status_result(status: u16, body: &str) -> Result<String, String> {
    if (200..300).contains(&status) {
        return Ok(format!("Nexus 连接成功（HTTP {}）", status));
    }

    let detail: String = body.chars().take(200).collect();
    let detail = detail.trim();
    if detail.is_empty() {
        Err(format!("Nexus 连接失败: HTTP {}", status))
    } else {
        Err(format!("Nexus 连接失败: HTTP {} {}", status, detail))
    }
}

/// 测试 Nexus 连接：匿名或 Basic Auth 调用 /service/rest/v1/status
#[tauri::command]
pub async fn test_nexus_connection(nexus: NexusConfig) -> Result<String, String> {
    let url = nexus_status_url(&nexus.base_url)?;

    let client = build_http_client(&nexus, Duration::from_secs(10))?;

    let mut request = client.get(&url);
    if !nexus.username.is_empty() {
        request = request.basic_auth(&nexus.username, Some(&nexus.password));
    }

    let response = request
        .send()
        .await
        .map_err(|e| format!("连接 Nexus 失败: {} ({})", url, e))?;

    let status = response.status().as_u16();
    let body = response.text().await.unwrap_or_default();

    map_status_result(status, &body)
}

/// 校验 Nexus 配置是否可用（未配置时返回明确提示，供前端展示）
fn ensure_nexus_configured(config: &NexusConfig) -> Result<(), String> {
    if config.base_url.trim().is_empty() {
        return Err("请先配置 Nexus（地址不能为空）".to_string());
    }
    Ok(())
}

/// 从已保存配置或调用方传入的配置中取出 Nexus 配置
fn resolve_nexus_config(
    nexus: Option<NexusConfig>,
    state: &State<'_, ConfigState>,
) -> Result<NexusConfig, String> {
    match nexus {
        Some(config) => Ok(config),
        None => {
            let service = state
                .service
                .lock()
                .map_err(|e| format!("读取配置失败: {}", e))?;
            let app_config = service.load_config()?;
            app_config.nexus.ok_or_else(|| "请先配置 Nexus".to_string())
        }
    }
}

/// 搜索 Nexus 制品：调用 /service/rest/v1/search/assets，
/// 按关键词（默认由前端填当前功能包 key）过滤，跟随 continuationToken 分页。
#[tauri::command]
pub async fn search_nexus_assets(
    keyword: Option<String>,
    nexus: Option<NexusConfig>,
    state: State<'_, ConfigState>,
) -> Result<Vec<NexusAsset>, String> {
    let mut config = resolve_nexus_config(nexus, &state)?;
    ensure_nexus_configured(&config)?;

    // 未显式传密码时，沿用已保存配置中的密码（ConfigService 返回的是解密后的明文）
    if config.password.is_empty() {
        if let Ok(service) = state.service.lock() {
            if let Ok(saved) = service.load_config() {
                if let Some(saved_nexus) = saved.nexus {
                    if saved_nexus.username == config.username && !saved_nexus.password.is_empty() {
                        config.password = saved_nexus.password;
                    }
                }
            }
        }
    }

    let service = NexusService::new(&config)?;
    let keyword = keyword.unwrap_or_default();
    let mut assets = service.search_assets(&keyword).await?;

    // 优先使用 Nexus 返回的完整 downloadUrl（跨仓库搜索时仓库名未知）；
    // 缺失且配置了仓库名时，再按 <base>/repository/<repo>/<path> 兜底拼接。
    let base = config.base_url.trim().trim_end_matches('/');
    let repository = config.repository.trim();
    for asset in assets.iter_mut() {
        if asset.download_url.trim().is_empty() && !repository.is_empty() {
            asset.download_url = format!(
                "{}/repository/{}/{}",
                base,
                repository,
                encode_path(&asset.path)
            );
        }
    }

    // 最新发布的版本排在前面（Nexus 的 lastModified 为 ISO 时间字符串）
    assets.sort_by(|a, b| b.last_modified.cmp(&a.last_modified));

    Ok(assets)
}

/// 下载 Nexus 制品的超时时间（制品可能较大，比搜索接口更宽松）
const NEXUS_DOWNLOAD_TIMEOUT_SECS: u64 = 300;

/// 去掉路径上的 query/fragment
fn strip_query(path: &str) -> &str {
    path.split(['?', '#']).next().unwrap_or(path)
}

/// 从相对路径或下载地址中提取文件名（忽略 query/fragment）
fn file_name_from_path(path: &str) -> Option<String> {
    let cleaned = strip_query(path);
    let name = cleaned.trim_end_matches('/').rsplit('/').next()?;
    if name.is_empty() || name == "." || name == ".." {
        None
    } else {
        Some(name.to_string())
    }
}

/// 解析部署所需的「文件名 + 版本号」。
///
/// 版本未填时从资产路径的末级目录解析（样例路径 → `45`）；路径层级不足
/// 时返回包含「路径」字样的错误，不 panic。
fn resolve_asset_identity(
    asset_path: Option<&str>,
    download_url: Option<&str>,
    version_input: Option<&str>,
) -> Result<(String, String), String> {
    let asset_path = asset_path.map(str::trim).filter(|value| !value.is_empty());
    let download_url = download_url
        .map(str::trim)
        .filter(|value| !value.is_empty());

    let file_name = asset_path
        .and_then(file_name_from_path)
        .or_else(|| download_url.and_then(file_name_from_path))
        .ok_or_else(|| "缺少 Nexus 资产路径（assetPath 或 downloadUrl）".to_string())?;

    let version = match version_input
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(version) => version.to_string(),
        // 未填版本时优先从文件名推断「分支-版号」；解析不出分支时回退路径末级目录
        None => {
            let path = asset_path.or(download_url);
            // 资产路径形如 .../<包名>-<分支>-<semver>/<版号>/<文件名>：
            // 取「版本目录」的父目录名，用于识别文件名中没有分支的情况。
            let version_dir_parent = path.and_then(|raw| {
                let cleaned = strip_query(raw).trim_end_matches('/');
                let mut segments = cleaned.rsplit('/');
                let _file = segments.next()?;
                let _version_dir = segments.next()?;
                segments.next()
            });

            match deploy_version_from_file_name(&file_name, version_dir_parent) {
                Some(inferred) if !inferred.is_empty() => inferred,
                _ => match path {
                    Some(path) => parse_asset_path(strip_query(path))?.version,
                    None => return Err(format!("无法从资产路径解析版本号: {}", file_name)),
                },
            }
        }
    };

    Ok((version, file_name))
}

/// 拼接制品下载地址：`<base>/repository/<repo>/<encoded path>`
fn build_download_url(config: &NexusConfig, asset_path: &str) -> Result<String, String> {
    let base = normalize_base_url(&config.base_url)?;
    let repository = config.repository.trim();
    if repository.is_empty() {
        return Err(
            "缺少下载地址：请填写 Nexus 仓库名，或从搜索结果里带 downloadUrl 的制品部署"
                .to_string(),
        );
    }
    let encoded_path = encode_path(asset_path);
    if encoded_path.is_empty() {
        return Err("缺少 Nexus 资产路径（assetPath 或 downloadUrl）".to_string());
    }
    Ok(format!(
        "{}/repository/{}/{}",
        base, repository, encoded_path
    ))
}

/// 用已保存配置补全调用方未传入的 Nexus 密码
/// （ConfigService 返回解密后的明文；匿名时保持空字符串）
fn fill_saved_password(config: &mut NexusConfig, state: &State<'_, ConfigState>) {
    if !config.password.is_empty() {
        return;
    }
    if let Ok(service) = state.service.lock() {
        if let Ok(saved) = service.load_config() {
            if let Some(saved_nexus) = saved.nexus {
                if saved_nexus.username == config.username && !saved_nexus.password.is_empty() {
                    config.password = saved_nexus.password;
                }
            }
        }
    }
}

/// 流式下载 Nexus 制品到本地文件，返回下载字节数。
///
/// HTTP 非 2xx 时错误信息必须包含状态码与响应体摘要；
/// 空文件视为失败，避免后续解压时报难懂的错误。
async fn download_asset_to_file(
    client: &reqwest::Client,
    url: &str,
    config: &NexusConfig,
    dest: &Path,
) -> Result<u64, String> {
    use tokio::io::AsyncWriteExt;

    let mut request = client.get(url);
    if !config.username.trim().is_empty() {
        request = request.basic_auth(&config.username, Some(&config.password));
    }

    let mut response = request
        .send()
        .await
        .map_err(|e| format!("下载 Nexus 制品失败: {}（{}）", url, e))?;

    let status = response.status();
    if !status.is_success() {
        let body = response.text().await.unwrap_or_default();
        let detail: String = body.chars().take(200).collect();
        return Err(format!(
            "下载 Nexus 制品失败: HTTP {} {}（{}）",
            status.as_u16(),
            status.canonical_reason().unwrap_or(""),
            detail.trim()
        ));
    }

    let mut file = tokio::fs::File::create(dest)
        .await
        .map_err(|e| format!("创建临时文件失败: {}（{}）", dest.display(), e))?;

    let mut total: u64 = 0;
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|e| format!("读取 Nexus 制品数据失败: {}", e))?
    {
        file.write_all(&chunk)
            .await
            .map_err(|e| format!("写入临时文件失败: {}（{}）", dest.display(), e))?;
        total += chunk.len() as u64;
    }
    file.flush()
        .await
        .map_err(|e| format!("写入临时文件失败: {}（{}）", dest.display(), e))?;

    if total == 0 {
        return Err(format!("下载的 Nexus 制品为空文件: {}", url));
    }

    Ok(total)
}

/// 从 Nexus 下载指定版本 → 解压 → 复用现有上传链路部署到当前环境。
///
/// 链路：临时目录下载制品 → 解压（.tar / .tar.gz/.tgz / .zip）→ 定位包根目录
/// → 上传解压目录到 static 桶 → 打包 zip 到 zip 桶（保证回滚/迁移可用）
/// → 写版本记录与最新版本（来源固定为 `DeployAction::Nexus`）。
///
/// 任何一步失败都会返回包含具体原因的错误，前端据此恢复按钮状态并提示。
#[tauri::command]
pub async fn deploy_nexus_asset(
    env_id: String,
    package_name: String,
    asset_path: Option<String>,
    version: Option<String>,
    description: Option<String>,
    download_url: Option<String>,
    nexus: Option<NexusConfig>,
    state: State<'_, ConfigState>,
) -> Result<DeployVersion, String> {
    let package_name = package_name.trim().to_string();
    if package_name.is_empty() {
        return Err("功能包名不能为空".to_string());
    }

    let mut config = resolve_nexus_config(nexus, &state)?;
    ensure_nexus_configured(&config)?;
    fill_saved_password(&mut config, &state);

    let (version, file_name) = resolve_asset_identity(
        asset_path.as_deref(),
        download_url.as_deref(),
        version.as_deref(),
    )?;
    if version.trim().is_empty() {
        return Err("版本号不能为空".to_string());
    }

    let url = match download_url
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(url) => url.to_string(),
        None => build_download_url(&config, asset_path.as_deref().unwrap_or_default())?,
    };

    // 获取目标环境配置（与环境列表页一致，按 env_id 定位）
    let env = {
        let service = state
            .service
            .lock()
            .map_err(|e| format!("读取配置失败: {}", e))?;
        let app_config = service.load_config()?;
        app_config
            .environments
            .get(&env_id)
            .cloned()
            .ok_or_else(|| format!("环境不存在: {}", env_id))?
    };

    // 临时目录在函数结束时自动清理（成功或失败都会回收）
    let temp_dir = tempfile::tempdir().map_err(|e| format!("创建临时目录失败: {}", e))?;
    let download_path = temp_dir.path().join(&file_name);

    let client = build_http_client(&config, Duration::from_secs(NEXUS_DOWNLOAD_TIMEOUT_SECS))?;

    let downloaded_size = download_asset_to_file(&client, &url, &config, &download_path).await?;

    let extract_dir = temp_dir.path().join("extract");
    let format = archive::extract_archive(&download_path, &extract_dir)?;
    let package_root = archive::find_package_root(&extract_dir)?;

    // 复用现有 MinioService 上传链路（与环境前缀绑定）
    let minio = MinioService::new_with_prefix(&env.minio, &env.minio.prefix).await?;

    // 与 upload_folder 一致：解压目录上传 static 桶，同时保留 zip 到 zip 桶，
    // 这样从 Nexus 部署的版本也能被现有的回滚/复制/迁移路径复用。
    let zip_path = temp_dir
        .path()
        .join(format!("{}-{}.zip", package_name, version));
    MinioService::create_zip(&package_root, &zip_path)
        .map_err(|e| format!("打包解压目录失败: {}", e))?;

    let file_hash =
        MinioService::calculate_file_hash(&zip_path).unwrap_or_else(|_| "unknown".to_string());
    let file_size = std::fs::metadata(&zip_path)
        .map(|meta| meta.len())
        .unwrap_or(downloaded_size);

    let remote_prefix = format!("/{}", package_name);
    let remote_zip_prefix = format!("{}/{}.zip", &remote_prefix, &version);

    minio
        .upload_folder_parallel("static", &package_root, &remote_prefix, 8)
        .await
        .map_err(|e| {
            format!(
                "上传解压目录到 static 桶失败（{} 格式）: {}",
                format.as_str(),
                e
            )
        })?;
    minio
        .upload_file("zip", &zip_path, &remote_zip_prefix)
        .await
        .map_err(|e| format!("上传 zip 包到 zip 桶失败: {}", e))?;

    let deploy_version = DeployVersion {
        package_name: package_name.clone(),
        version: version.clone(),
        file_hash,
        file_size,
        description: description.filter(|value| !value.trim().is_empty()),
        action: DeployAction::Nexus,
        deploy_time: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        deploy_user: std::env::var("USERNAME").unwrap_or_else(|_| "unknown".to_string()),
    };

    // 写版本记录 + 最新版本（与现有上传/回滚路径完全一致）
    let save1 = minio.save_version_info(&package_name, &deploy_version);
    let save2 = minio.save_latest_version_info(&package_name, &deploy_version);
    let (res1, res2) = tokio::join!(save1, save2);
    res1?;
    res2?;

    Ok(deploy_version)
}

#[cfg(test)]
mod tests {
    use super::{
        build_download_url, download_asset_to_file, ensure_nexus_configured, map_status_result,
        nexus_status_url, resolve_asset_identity, test_nexus_connection,
    };
    use crate::models::config::NexusConfig;
    use crate::services::nexus::build_http_client;
    use std::time::Duration;

    #[test]
    fn nexus_status_url_builds_from_base_url() {
        assert_eq!(
            nexus_status_url("https://nexus.xxx.cn/").unwrap(),
            "https://nexus.xxx.cn/service/rest/v1/status"
        );
    }

    #[test]
    fn nexus_status_url_rejects_empty_or_invalid_base_url() {
        let empty = nexus_status_url("   ").unwrap_err();
        assert!(empty.contains("不能为空"));

        let invalid = nexus_status_url("nexus.xxx.cn").unwrap_err();
        assert!(invalid.contains("http:// 或 https://"));
    }

    /// 起一个只响应一次的本地假 Nexus：无论请求路径，一律返回 HTTP 404
    fn spawn_fake_nexus_404() -> (String, std::sync::mpsc::Receiver<()>) {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::sync::mpsc;

        let listener = TcpListener::bind("127.0.0.1:0").expect("绑定本地端口失败");
        let addr = listener.local_addr().expect("读取本地端口失败");
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 2048];
                let _ = stream.read(&mut buf);
                let body = "Not Found";
                let response = format!(
                    "HTTP/1.1 404 Not Found\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(response.as_bytes());
                let _ = stream.flush();
            }
            let _ = tx.send(());
        });

        (format!("http://{}", addr), rx)
    }

    #[test]
    fn nexus_http_error_contains_status() {
        // 纯映射：上游 404 → Err 且文本包含状态码
        let err = map_status_result(404, "Not Found").unwrap_err();
        assert!(
            err.contains("404"),
            "错误文本应包含 HTTP 状态码 404，实际: {}",
            err
        );
        assert!(err.contains("Not Found"), "错误文本应保留响应体: {}", err);

        // 空响应体同样必须包含状态码
        let empty_body = map_status_result(500, "").unwrap_err();
        assert!(empty_body.contains("500"), "实际: {}", empty_body);

        // 成功状态不应返回 Err
        let ok = map_status_result(200, "").unwrap();
        assert!(ok.contains("200"), "实际: {}", ok);

        // 走 test_nexus_connection 实际的请求路径：本地假上游返回 404，
        // 结果必须是 Err 且错误文本包含 404，不允许 panic 或返回成功。
        let (base_url, server_done) = spawn_fake_nexus_404();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let nexus = NexusConfig {
            base_url,
            repository: "aseit-magnet-usekit".to_string(),
            ..Default::default()
        };
        let err = rt.block_on(test_nexus_connection(nexus)).unwrap_err();
        let _ = server_done.recv_timeout(Duration::from_secs(5));
        assert!(
            err.contains("404"),
            "test_nexus_connection 的错误应包含 404，实际: {}",
            err
        );
    }

    fn nexus_config() -> NexusConfig {
        NexusConfig {
            base_url: "https://nexus.xxx.cn".to_string(),
            repository: "aseit-magnet-usekit".to_string(),
            path_prefix: "com/aseit".to_string(),
            ca_cert_path: String::new(),
            username: String::new(),
            password: String::new(),
        }
    }

    /// 真实下载验证（默认跳过）：需要 NEXUS_TEST_ASSET_URL，内部 CA 再设 NEXUS_TEST_CA。
    #[tokio::test]
    #[ignore = "需要真实 Nexus 制品：NEXUS_TEST_ASSET_URL / NEXUS_TEST_CA"]
    async fn nexus_live_download_streams_asset() {
        let Ok(url) = std::env::var("NEXUS_TEST_ASSET_URL") else {
            return;
        };
        let config = NexusConfig {
            base_url: std::env::var("NEXUS_TEST_BASE_URL").unwrap_or_default(),
            repository: std::env::var("NEXUS_TEST_REPOSITORY").unwrap_or_default(),
            ca_cert_path: std::env::var("NEXUS_TEST_CA").unwrap_or_default(),
            ..Default::default()
        };
        let client = build_http_client(&config, Duration::from_secs(300)).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("asset.tar");
        let bytes = download_asset_to_file(&client, &url, &config, &dest)
            .await
            .unwrap();
        assert!(bytes > 1_000_000, "下载字节数异常: {}", bytes);
        assert_eq!(std::fs::metadata(&dest).unwrap().len(), bytes);
    }

    #[test]
    fn configured_nexus_passes_validation() {
        assert!(ensure_nexus_configured(&nexus_config()).is_ok());
    }

    #[test]
    fn missing_base_url_returns_configure_prompt() {
        let mut config = nexus_config();
        config.base_url = "  ".to_string();
        let err = ensure_nexus_configured(&config).unwrap_err();
        assert!(err.contains("请先配置 Nexus"), "err = {}", err);
    }

    #[test]
    #[test]
    fn repository_is_optional_for_cross_repository_search() {
        let mut config = nexus_config();
        config.repository = String::new();
        assert!(ensure_nexus_configured(&config).is_ok());
    }

    const SAMPLE_ASSET_PATH: &str =
        "com/aseit/aseit-magnet-usekit-dev-1.0.0/45/aseit-magnet-usekit-dev-1.0.0-45.tar";

    #[test]
    fn deploy_identity_defaults_to_branch_and_build() {
        let (version, file_name) =
            resolve_asset_identity(Some(SAMPLE_ASSET_PATH), None, None).unwrap();
        assert_eq!(version, "dev-45");
        assert_eq!(file_name, "aseit-magnet-usekit-dev-1.0.0-45.tar");
    }

    #[test]
    fn deploy_identity_composes_main_branch() {
        let path = "com/aseit/aseit-magnet-usekit-main-1.0.0/2/aseit-magnet-usekit-main-1.0.0-2.tar";
        let (version, file_name) = resolve_asset_identity(Some(path), None, None).unwrap();
        assert_eq!(version, "main-2");
        assert_eq!(file_name, "aseit-magnet-usekit-main-1.0.0-2.tar");
    }

    #[test]
    fn deploy_identity_falls_back_to_version_dir_without_branch() {
        let path = "com/aseit/aseit-magnet-usekit/7/aseit-magnet-usekit-7.tar";
        let (version, _) = resolve_asset_identity(Some(path), None, None).unwrap();
        assert_eq!(version, "7");
    }

    #[test]
    fn deploy_identity_prefers_explicit_version() {
        let (version, _) =
            resolve_asset_identity(Some(SAMPLE_ASSET_PATH), None, Some("46")).unwrap();
        assert_eq!(version, "46");
    }

    #[test]
    fn deploy_identity_falls_back_to_download_url() {
        let url = format!(
            "https://nexus.xxx.cn/repository/aseit-magnet-usekit/{}",
            SAMPLE_ASSET_PATH
        );
        let (version, file_name) = resolve_asset_identity(None, Some(&url), None).unwrap();
        assert_eq!(version, "dev-45");
        assert_eq!(file_name, "aseit-magnet-usekit-dev-1.0.0-45.tar");
    }

    #[test]
    fn deploy_identity_rejects_path_without_version_directory() {
        let err = resolve_asset_identity(Some("x.tar"), None, None).unwrap_err();
        assert!(err.contains("路径"), "err = {}", err);
    }

    #[test]
    fn deploy_download_url_encodes_asset_path() {
        let url = build_download_url(&nexus_config(), SAMPLE_ASSET_PATH).unwrap();
        assert_eq!(
            url,
            format!(
                "https://nexus.xxx.cn/repository/aseit-magnet-usekit/{}",
                SAMPLE_ASSET_PATH
            )
        );
    }
}
