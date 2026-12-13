use std::path::PathBuf;
// use std::sync::Mutex;
use tauri::State;

use crate::commands::config::ConfigState;
use crate::models::config::EnvironmentConfig;
use crate::models::deploy::{DeployAction, DeployVersion, EnvironmentVersions, Manifest};
use crate::services::minio::MinioService;
use crate::utils::remote_path;

// 测试MinIO连接
#[tauri::command]
pub async fn test_minio_connection(env: EnvironmentConfig) -> Result<bool, String> {
    // 使用环境配置中的目录前缀，目录不存在时会自动创建
    let service = MinioService::new_with_prefix(&env.minio, &env.minio.prefix).await?;
    service.test_connection().await
}
// 测试目录前缀（目录不存在则新建），返回规范化后的前缀
#[tauri::command]
pub async fn test_minio_prefix(env: EnvironmentConfig, prefix: String) -> Result<String, String> {
    let normalized = remote_path::validate_prefix(&prefix)?;
    let service = MinioService::new_with_prefix(&env.minio, &normalized).await?;
    service.test_connection().await?;
    Ok(normalized)
}

// 列出 static 桶下的目录（用于选择环境目录），dir 为空表示桶根目录
#[tauri::command]
pub async fn list_minio_directories(
    env_id: String,
    dir: Option<String>,
    state: State<'_, ConfigState>,
) -> Result<Vec<String>, String> {
    let env = {
        let service = state.service.lock().map_err(|e| e.to_string())?;
        let config = service.load_config()?;
        config
            .environments
            .get(&env_id)
            .cloned()
            .ok_or("环境不存在")?
    };
    let dir = remote_path::normalize_prefix(dir.as_deref().unwrap_or(""));
    // 这里只看指定目录的直接子目录，不受当前环境的目录前缀限制，也不创建目录
    let service = MinioService::new_with_prefix_no_create(&env.minio, &dir).await?;
    service.list_sub_directories().await
}

// 根据环境配置创建MinIO服务（自动绑定环境目录前缀）
async fn create_service(env: &EnvironmentConfig) -> Result<MinioService, String> {
    MinioService::new_with_prefix(&env.minio, &env.minio.prefix).await
}

// 上传文件夹
#[tauri::command]
pub async fn upload_folder(
    env_id: String,
    package_name: String,
    version_input: Option<String>,
    folder_path: String,
    action: DeployAction,
    description: Option<String>,
    state: State<'_, ConfigState>,
) -> Result<DeployVersion, String> {
    // 获取环境配置
    let env = {
        let service = state.service.lock().map_err(|e| e.to_string())?;
        let config = service.load_config()?;
        config
            .environments
            .get(&env_id)
            .cloned() // 克隆出 Env 对象
            .ok_or("环境不存在")?
    };
    // 创建minio服务
    let minio = create_service(&env).await?;
    let folder = PathBuf::from(&folder_path);
    // 读取folder中 manifest文件
    let (version, change_log) = match version_input {
        Some(v) => (v, "".to_string()),
        None => read_manifest_version(folder_path).await?,
    };
    // 压缩文件夹到zip包
    let zip_path = tempfile::tempdir().map_err(|e| e.to_string())?;
    let zip_file = zip_path
        .path()
        .join(format!("{}-{}.zip", package_name, version));
    println!("zip_file: {:?}", zip_file);
    MinioService::create_zip(&folder, &zip_file)?;

    // 计算zip哈希
    let file_hash =
        MinioService::calculate_file_hash(&zip_file).unwrap_or_else(|_| "unknown".to_string());

    // 计算文件大小
    let file_size = std::fs::metadata(&zip_file).map(|m| m.len()).unwrap_or(0);

    // 上传
    let remote_prefix = format!("/{}", package_name);
    let remote_zip_prefix = format!("{}/{}.zip", &remote_prefix, &version);
    // let remote_zip_prefix = format!("/{}", package_name);
    minio
        .upload_folder_parallel("static", &folder, &remote_prefix, 8)
        .await?;
    minio
        .upload_file("zip", &zip_file, &remote_zip_prefix)
        .await?;
    let description = match description {
        Some(d) => d,
        None => change_log,
    };
    let deploy_version = DeployVersion {
        package_name: package_name.clone(),
        version: version.clone(),
        file_hash,
        file_size,
        description: Some(description),
        action,
        deploy_time: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        deploy_user: std::env::var("USERNAME").unwrap_or_else(|_| "unknown".to_string()),
    };

    // 保存版本信息
    let save1 = minio.save_version_info(&package_name, &deploy_version);
    let save2 = minio.save_latest_version_info(&package_name, &deploy_version);
    let (res1, res2) = tokio::join!(save1, save2);
    res1?;
    res2?;

    Ok(deploy_version)
}

// 上传zip包
#[tauri::command]
pub async fn upload_zip(
    env_id: String,
    package_name: String,
    version_input: Option<String>,
    zip_path: String,
    action: DeployAction,
    description: Option<String>,
    state: State<'_, ConfigState>,
) -> Result<DeployVersion, String> {
    // 获取环境配置
    let env = {
        let service = state.service.lock().map_err(|e| e.to_string())?;
        let config = service.load_config()?;
        config
            .environments
            .get(&env_id)
            .cloned() // 克隆出 Env 对象
            .ok_or("环境不存在")?
    };
    // 创建minio服务
    let minio = create_service(&env).await?;

    let zip_file = PathBuf::from(&zip_path);
    let file_hash = MinioService::calculate_file_hash(&zip_file)?;
    let file_size = std::fs::metadata(&zip_file).map(|m| m.len()).unwrap_or(0);
    // 临时目录在上传成功后删除
    let (unzip_path, manifest_dir) = MinioService::unzip_to_temp_dir(&zip_file)?;

    if !manifest_dir.exists() {
        println!("临时目录不存在")
    }
    // let folder = unzip_path.join(&package_name);

    // 读取folder中 manifest文件
    let (version, change_log) = match version_input {
        Some(v) => (v, "".to_string()),
        None => read_manifest_version(manifest_dir.to_string_lossy().to_string()).await?,
    };

    // 上传
    let remote_prefix = format!("/{}", package_name);
    let remote_zip_prefix = format!("{}/{}.zip", &remote_prefix, &version);
    minio
        .upload_folder_parallel("static", &manifest_dir, &remote_prefix, 8)
        .await?;
    minio
        .upload_file("zip", &zip_file, &remote_zip_prefix)
        .await?;
    let description = match description {
        Some(d) => d,
        None => change_log,
    };
    let deploy_version = DeployVersion {
        package_name: package_name.clone(),
        version: version.clone(),
        file_hash,
        file_size,
        description: Some(description),
        action,
        deploy_time: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        deploy_user: std::env::var("USERNAME").unwrap_or_else(|_| "unknown".to_string()),
    };

    // 保存版本信息
    let save1 = minio.save_version_info(&package_name, &deploy_version);
    let save2 = minio.save_latest_version_info(&package_name, &deploy_version);
    let (res1, res2) = tokio::join!(save1, save2);
    res1?;
    res2?;
    // 临时目录在上传成功后删除
    std::fs::remove_dir_all(unzip_path).map_err(|e| e.to_string())?;
    Ok(deploy_version)
}

// 上传zip包
#[tauri::command]
pub async fn upload_file(
    env_id: String,
    bucket: String,
    file_path: String,
    remote_path: String,
    state: State<'_, ConfigState>,
) -> Result<(), String> {
    // 获取环境配置
    let env = {
        let service = state.service.lock().map_err(|e| e.to_string())?;
        let config = service.load_config()?;
        config
            .environments
            .get(&env_id)
            .cloned() // 克隆出 Env 对象
            .ok_or("环境不存在")?
    };
    // 创建minio服务
    let minio = create_service(&env).await?;

    let file = PathBuf::from(&file_path);

    // 上传
    minio.upload_file(&bucket, &file, &remote_path).await?;

    Ok(())
}

// 获取当前版本
#[tauri::command]
pub async fn get_environment_versions(
    env_id: String,
    state: State<'_, ConfigState>,
) -> Result<EnvironmentVersions, String> {
    // 获取环境配置
    let env = {
        let service = state.service.lock().map_err(|e| e.to_string())?;
        let config = service.load_config()?;
        config
            .environments
            .get(&env_id)
            .cloned() // 克隆出 Env 对象
            .ok_or("环境不存在")?
    };
    // 创建minio服务
    let minio = create_service(&env).await?;
    let versions = minio
        .get_environment_versions(&env.id.clone(), &env.name.clone())
        .await?;
    Ok(versions)
}

// 复制版本
#[tauri::command]
pub async fn copy_environment(
    source_env_id: String,
    target_env_id: String,
    package_names: Option<Vec<String>>,
    state: State<'_, ConfigState>,
) -> Result<(), String> {
    // 获取环境配置
    let (source_env, target_env) = {
        let service = state.service.lock().map_err(|e| e.to_string())?;
        let config = service.load_config()?;
        (
            config
                .environments
                .get(&source_env_id)
                .cloned()
                .ok_or("源环境不存在")?,
            config
                .environments
                .get(&target_env_id)
                .cloned()
                .ok_or("目标环境不存在")?,
        )
    };

    // 创建minio服务
    let source_minio = create_service(&source_env).await?;
    let target_minio = create_service(&target_env).await?;

    let environment_versions = source_minio
        .get_environment_versions(&source_env.id.clone(), &source_env.name.clone())
        .await?;
    let source_packages = environment_versions.packages.clone();
    let tempdir = tempfile::tempdir().map_err(|e| e.to_string())?;
    if let Some(package_names) = package_names {
        for package_name in package_names {
            let pkg_info = source_packages.get(&package_name).ok_or("版本不存在")?;
            let local_path = tempdir.path().join(format!("{}.zip", &package_name));
            let remote_zip_path = format!("/{}/{}.zip", &package_name, &pkg_info.version);
            source_minio
                .download_file("zip", &remote_zip_path, &local_path)
                .await?;
            let desc = format!("复制自{}环境", source_env.name);
            upload_zip(
                target_env_id.clone(),
                package_name,
                Some(pkg_info.version.clone()),
                local_path.to_string_lossy().to_string(),
                DeployAction::Copy,
                Some(desc),
                state.clone(),
            )
            .await?;
        }
    } else {
        target_minio
            .save_latest_versions_force(source_packages.values().cloned().collect())
            .await?;
        for (package_name, pkg_info) in &source_packages {
            target_minio
                .save_version_info(package_name, &pkg_info)
                .await?;

            let pkg_info = source_packages.get(package_name).ok_or("版本不存在")?;
            let local_path = tempdir.path().join(format!("{}.zip", &package_name));
            let remote_zip_path = format!("/{}/{}.zip", &package_name, &pkg_info.version);
            source_minio
                .download_file("zip", &remote_zip_path, &local_path)
                .await?;
            target_minio
                .upload_file("zip", &local_path, &remote_zip_path)
                .await?;
        }
        target_minio.clear_static_bucket().await?;
        MinioService::copy_bucket(&source_minio, &target_minio).await?;
    }

    Ok(())
}

// 回滚版本
#[tauri::command]
pub async fn rollback_version(
    env_id: String,
    package_name: String,
    target_version: String,
    state: State<'_, ConfigState>,
) -> Result<(), String> {
    // 获取环境配置
    let env = {
        let service = state.service.lock().map_err(|e| e.to_string())?;
        let config = service.load_config()?;
        config
            .environments
            .get(&env_id)
            .cloned() // 克隆出 Env 对象
            .ok_or("环境不存在")?
    };
    // 创建minio服务
    let minio = create_service(&env).await?;
    let tempdir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let local_path = tempdir.path().join(format!("{}.zip", &package_name));
    let remote_zip_path = format!("/{}/{}.zip", &package_name, &target_version);
    minio
        .download_file("zip", &remote_zip_path, &local_path)
        .await?;
    upload_zip(
        env_id.clone(),
        package_name,
        Some(target_version.clone()),
        local_path.to_string_lossy().to_string(),
        DeployAction::Rollback,
        None,
        state.clone(),
    )
    .await?;

    Ok(())
}

// 获取历史记录
#[tauri::command]
pub async fn get_history_records(
    env_id: String,
    timestamp: String,
    package_name: String,
    state: State<'_, ConfigState>,
) -> Result<Vec<DeployVersion>, String> {
    // 获取环境配置
    let env = {
        let service = state.service.lock().map_err(|e| e.to_string())?;
        let config = service.load_config()?;
        config
            .environments
            .get(&env_id)
            .cloned() // 克隆出 Env 对象
            .ok_or("环境不存在")?
    };

    // 创建minio服务
    let minio = create_service(&env).await?;
    let records = minio.get_version_info(&timestamp, &package_name).await?;
    Ok(records)
}

// 下载pkg当前版本zip包
#[tauri::command]
pub async fn download_package_zip(
    env_id: String,
    package_name: String,
    verison: String,
    local_path_str: String,
    state: State<'_, ConfigState>,
) -> Result<(), String> {
    // 获取环境配置
    let env = {
        let service = state.service.lock().map_err(|e| e.to_string())?;
        let config = service.load_config()?;
        config
            .environments
            .get(&env_id)
            .cloned() // 克隆出 Env 对象
            .ok_or("环境不存在")?
    };
    // 创建minio服务
    let minio = create_service(&env).await?;
    let local_path =
        PathBuf::from(&local_path_str).join(format!("{}-{}.zip", &package_name, &verison));
    minio
        .download_file(
            "zip",
            &format!("/{}/{}.zip", &package_name, &verison),
            &local_path,
        )
        .await?;
    Ok(())
}

// 卸载package
#[tauri::command]
pub async fn uninstall_package(
    env_id: String,
    package_name: String,
    state: State<'_, ConfigState>,
) -> Result<(), String> {
    // 获取环境配置
    let env = {
        let service = state.service.lock().map_err(|e| e.to_string())?;
        let config = service.load_config()?;
        config
            .environments
            .get(&env_id)
            .cloned() // 克隆出 Env 对象
            .ok_or("环境不存在")?
    };
    // 创建minio服务
    let minio = create_service(&env).await?;
    minio
        .delete_folder_parallel("static", &format!("/{}/", &package_name), 8)
        .await?;

    let deploy_version = DeployVersion {
        version: "".to_string(),
        package_name: package_name.to_string(),
        deploy_time: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        deploy_user: std::env::var("USERNAME").unwrap_or_else(|_| "unknown".to_string()),
        file_hash: "".to_string(),
        file_size: 0,
        action: DeployAction::Delete,
        description: None,
    };

    let save1 = minio.save_version_info(&package_name, &deploy_version);
    let save2 = minio.save_latest_version_info(&package_name, &deploy_version);
    let (res1, res2) = tokio::join!(save1, save2);
    res1?;
    res2?;

    Ok(())
}

// 读取manifest文件
pub async fn read_manifest_version(folder_path: String) -> Result<(String, String), String> {
    let folder = PathBuf::from(&folder_path);
    let mut manifest_path = folder.join("manifest.json");
    if !manifest_path.exists() {
        manifest_path = folder.join("manifast.json");
    }
    if !manifest_path.exists() {
        return Err("manifest.json文件不存在".to_string());
    }
    let manifest_content = std::fs::read_to_string(manifest_path).map_err(|e| e.to_string())?;
    let manifest: Manifest = serde_json::from_str(&manifest_content).map_err(|e| e.to_string())?;
    let branch = manifest.version.branch;
    let hash = manifest.version.hash;
    let change_log = manifest.version.change_log;
    let hash_str = &hash[..6];
    let branch_list = branch.split(",").collect::<Vec<&str>>();
    let ver = if branch_list.len() > 2 {
        branch_list
            .get(1)
            .unwrap_or(&"")
            .split("/")
            .last()
            .unwrap_or(&"")
            .split(" ")
            .last()
            .unwrap_or(&"")
            .to_string()
    } else {
        branch_list
            .get(0)
            .unwrap_or(&"")
            .split(" ")
            .last()
            .unwrap_or(&"")
            .to_string()
    };
    Ok((format!("{}-{}", ver, hash_str), change_log))
}

#[tauri::command]
pub async fn download_folder(
    env_id: String,
    folder_name: String,
    local_path_str: String,
    state: State<'_, ConfigState>,
) -> Result<(), String> {
    let env = {
        let service = state.service.lock().map_err(|e| e.to_string())?;
        let config = service.load_config()?;
        config
            .environments
            .get(&env_id)
            .cloned() // 克隆出 Env 对象
            .ok_or("环境不存在")?
    };
    let minio = create_service(&env).await?;
    let local_path = PathBuf::from(&local_path_str);
    minio
        .download_folder_parallel("static", &format!("/{}/", &folder_name), &local_path, 8)
        .await?;

    Ok(())
}

#[tauri::command]
pub async fn upload_folder_without_version(
    env_id: String,
    folder_name: String,
    local_path_str: String,
    state: State<'_, ConfigState>,
) -> Result<(), String> {
    let env = {
        let service = state.service.lock().map_err(|e| e.to_string())?;
        let config = service.load_config()?;
        config
            .environments
            .get(&env_id)
            .cloned() // 克隆出 Env 对象
            .ok_or("环境不存在")?
    };
    let minio = create_service(&env).await?;
    let local_path = PathBuf::from(&local_path_str);
    minio
        .upload_folder_parallel("static", &local_path, &format!("/{}/", &folder_name), 8)
        .await?;
    Ok(())
}

// 下载环境快照
#[tauri::command]
pub async fn download_snapshot(
    env_id: String,
    local_path_str: String,
    state: State<'_, ConfigState>,
) -> Result<(), String> {
    // 获取环境配置
    let env = {
        let service = state.service.lock().map_err(|e| e.to_string())?;
        let config = service.load_config()?;
        config
            .environments
            .get(&env_id)
            .cloned() // 克隆出 Env 对象
            .ok_or("环境不存在")?
    };
    let minio = create_service(&env).await?;
    let local_path = PathBuf::from(&local_path_str);
    let temp_dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    minio
        .download_folder_parallel("static", "/", &temp_dir.path(), 8)
        .await?;
    minio
        .download_file(
            "zip",
            "/versions/latest.json",
            &temp_dir.path().join("latest.json"),
        )
        .await?;
    // 把tempdir的内容打包成zip包
    let zip_path = local_path
        .to_path_buf()
        .join(format!("{}-snapshot.zip", &env.name));
    MinioService::create_zip(&temp_dir.path(), &zip_path)?;

    Ok(())
}

// 从快照中还原环境
#[tauri::command]
pub async fn restore_environment(
    env_id: String,
    snapshot_path: String,
    state: State<'_, ConfigState>,
) -> Result<(), String> {
    // 获取环境配置
    let env = {
        let service = state.service.lock().map_err(|e| e.to_string())?;
        let config = service.load_config()?;
        config
            .environments
            .get(&env_id)
            .cloned() // 克隆出 Env 对象
            .ok_or("环境不存在")?
    };
    let minio = create_service(&env).await?;
    let local_path = PathBuf::from(&snapshot_path);

    // local_path是个zip包 先解压出来
    let temp_dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let file = std::fs::File::open(local_path).map_err(|e| format!("打开 ZIP 文件失败: {}", e))?;

    // 读取压缩包内容
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("读取 ZIP 文件失败: {}", e))?;

    for i in 0..archive.len() {
        let mut file = archive
            .by_index(i)
            .map_err(|e| format!("读取 ZIP 文件失败: {}", e))?;
        let outpath = match file.enclosed_name() {
            Some(path) => path.to_owned(),
            None => continue,
        };
        let file_path = temp_dir.path().join(outpath);
        println!("file_path: {:?}", file_path);
        // 是文件则写入
        if let Some(parent) = file_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("创建目录失败: {}", e))?;
        }
        let mut outfile = std::fs::File::create(&file_path)
            .map_err(|e| format!("创建文件{:?}失败: {}", &file_path.display(), e))?;
        std::io::copy(&mut file, &mut outfile).map_err(|e| format!("写入文件失败: {}", e))?;
        println!("copy");
    }
    let entries = std::fs::read_dir(temp_dir.path()).map_err(|e| e.to_string())?;
    println!("entries: {:?}", entries);
    for file in entries {
        let file = file.map_err(|e| e.to_string())?;
        let path = file.path();
        println!("path: {:?}", path);
    }

    let version_json_path = temp_dir.path().join("latest.json");
    let version_json = std::fs::read_to_string(version_json_path).map_err(|e| e.to_string())?;
    let versions: Vec<DeployVersion> =
        serde_json::from_str(&version_json).map_err(|e| e.to_string())?;
    minio.clear_static_bucket().await?;
    // 遍历解压出来的文件，查找与package_name匹配的文件夹
    let entries = std::fs::read_dir(temp_dir.path()).map_err(|e| e.to_string())?;

    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();

        // 检查是否为文件夹
        if path.is_dir() {
            let folder_name = path
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or("无法获取文件夹名称")?;
            let mut is_match = false;
            // 检查文件夹名称是否与versions中的任意package_name相同
            for version in &versions {
                if folder_name == version.package_name {
                    // 调用upload_folder上传这个文件夹
                    is_match = true;
                    upload_folder(
                        env_id.clone(),
                        version.package_name.clone(),
                        Some(version.version.clone()),
                        path.to_string_lossy().to_string(),
                        DeployAction::Copy,
                        Some("从快照还原".to_string()),
                        state.clone(),
                    )
                    .await?;
                    break; // 找到匹配的版本后跳出内层循环
                }
            }
            if !is_match {
                minio
                    .upload_folder_parallel("static", &path, &format!("/{}/", &folder_name), 8)
                    .await?;
            }
        } else {
            let file_name = path
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or("无法获取文件名称")?;
            if file_name != "latest.json" {
                minio
                    .upload_file("static", &path, &format!("/{}", &file_name))
                    .await?;
            };
        }
    }

    Ok(())
}

#[tauri::command]
pub async fn read_json_file(
    env_id: String,
    json_path: String,
    state: State<'_, ConfigState>,
) -> Result<serde_json::Value, String> {
    // 获取环境配置
    let env = {
        let service = state.service.lock().map_err(|e| e.to_string())?;
        let config = service.load_config()?;
        config
            .environments
            .get(&env_id)
            .cloned() // 克隆出 Env 对象
            .ok_or("环境不存在")?
    };
    let minio = create_service(&env).await?;
    let json_content = minio
        .read_json_file::<serde_json::Value>("static", &json_path)
        .await?;

    Ok(json_content)
}

#[tauri::command]
pub async fn edit_json_file(
    env_id: String,
    json_path: String,
    json_content: serde_json::Value,
    state: State<'_, ConfigState>,
) -> Result<(), String> {
    // 获取环境配置
    let env = {
        let service = state.service.lock().map_err(|e| e.to_string())?;
        let config = service.load_config()?;
        config
            .environments
            .get(&env_id)
            .cloned() // 克隆出 Env 对象
            .ok_or("环境不存在")?
    };
    let minio = create_service(&env).await?;
    let json_content = serde_json::to_string_pretty(&json_content).map_err(|e| e.to_string())?;
    let temp_dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let temp_file = temp_dir.path().join(format!("config.json"));
    std::fs::write(&temp_file, json_content).map_err(|e| e.to_string())?;
    minio.upload_file("static", &temp_file, &json_path).await?;
    Ok(())
}
