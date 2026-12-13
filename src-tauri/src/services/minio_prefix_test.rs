//! 集成测试：验证「static 桶下按目录区分环境」的核心逻辑
//!
//! 需要一个兼容 S3 的服务（MinIO / SeaweedFS 等），例如用 SeaweedFS 启动：
//! ```text
//! weed server -dir=<dataDir> -s3 -s3.port=19000 -s3.config=<config.json>
//! ```
//! 然后运行：
//! ```text
//! S3_TEST_ENDPOINT=127.0.0.1:19000 cargo test --lib services::minio_prefix_test
//! ```
//! 未设置 `S3_TEST_ENDPOINT` 时测试会自动跳过。

use crate::models::config::MinioConfig;
use crate::services::minio::MinioService;

fn test_config(port: u16) -> MinioConfig {
    MinioConfig {
        host: "127.0.0.1".to_string(),
        port,
        access_key: "testaccess".to_string(),
        secret_key: "testsecret".to_string(),
        bucket: Some("static".to_string()),
        prefix: String::new(),
        region: None,
        use_ssl: false,
    }
}

fn endpoint() -> Option<(String, u16)> {
    let raw = std::env::var("S3_TEST_ENDPOINT").ok()?;
    let (host, port) = raw.rsplit_once(':')?;
    Some((host.to_string(), port.parse().ok()?))
}

#[tokio::test]
async fn prefix_isolation() {
    let Some((host, port)) = endpoint() else {
        println!("跳过：未设置 S3_TEST_ENDPOINT");
        return;
    };

    let mut cfg = test_config(port);
    cfg.host = host;

    let tmp = tempfile::tempdir().unwrap();
    let local_dir = tmp.path().join("website");
    // 本地目录层级与远程一致（base/...），避免依赖服务端自动创建中间目录
    std::fs::create_dir_all(local_dir.join("assets")).unwrap();
    std::fs::write(local_dir.join("index.html"), b"<html>dev</html>").unwrap();
    std::fs::write(local_dir.join("assets/app.js"), b"console.log(1)").unwrap();
    std::fs::write(local_dir.join("manifest.json"), b"{\"v\":1}").unwrap();

    // 用唯一目录名，保证测试可重复运行
    let tag = format!("t{}", std::process::id());
    let dev_name = format!("{}-dev", tag);
    let prd_name = format!("{}-prd", tag);

    // 1. 目录不存在时会自动创建
    let dev = MinioService::new_with_prefix(&cfg, &dev_name).await.unwrap();
    assert_eq!(dev.prefix(), dev_name);
    let dirs = dev.list_sub_directories().await.unwrap();
    assert!(dirs.is_empty(), "新建的目录下应没有子目录: {:?}", dirs);

    // 2. 上传到环境目录：对象 key 必须带上环境目录前缀
    let uploaded = dev
        .upload_folder_parallel("static", &local_dir, "/base", 4)
        .await
        .unwrap_or_else(|e| panic!("上传失败: {}", e));
    assert_eq!(uploaded.len(), 3, "上传的文件数: {:?}", uploaded);
    assert!(
        uploaded
            .iter()
            .all(|k| k.starts_with(&format!("/{}/base/", dev_name))),
        "所有 key 都应以 /{}/base/ 开头: {:?}",
        dev_name,
        uploaded
    );

    // 3. 读取时同样自动加前缀
    let json: serde_json::Value = dev
        .read_json_file("static", "/base/manifest.json")
        .await
        .unwrap();
    assert_eq!(json["v"], 1);

    // 4. 另一个环境（prd）相互隔离
    let prd = MinioService::new_with_prefix(&cfg, &format!("/{}/", prd_name))
        .await
        .unwrap();
    assert_eq!(prd.prefix(), prd_name);
    assert!(
        prd.read_json_file::<serde_json::Value>("static", "/base/manifest.json")
            .await
            .is_err(),
        "prd 环境不应读到 dev 环境的文件"
    );

    // 5. 桶根目录下能看到两个环境目录
    let root = MinioService::new_with_prefix_no_create(&cfg, "").await.unwrap();
    let dirs = root.list_sub_directories().await.unwrap();
    assert!(
        dirs.contains(&dev_name) && dirs.contains(&prd_name),
        "桶根目录应能看到 {} 与 {}，实际: {:?}",
        dev_name,
        prd_name,
        dirs
    );

    // 6. 复制整个环境目录到另一个目录，相对结构保持不变
    MinioService::copy_bucket(&dev, &prd).await.unwrap();
    let copied: serde_json::Value = prd
        .read_json_file("static", "/base/manifest.json")
        .await
        .unwrap();
    assert_eq!(copied["v"], 1);

    // 7. 下载到本地：保留请求的目录结构，且不应出现 prd/prd/ 的重复嵌套
    let download_dir = tmp.path().join("out");
    prd.download_folder_parallel("static", "/base", &download_dir, 4)
        .await
        .unwrap();
    assert!(
        download_dir.join("base/index.html").is_file(),
        "应下载到 {}/base/index.html，实际: {:?}",
        download_dir.display(),
        std::fs::read_dir(&download_dir).map(|e| e
            .filter_map(|x| x.ok())
            .map(|x| x.file_name())
            .collect::<Vec<_>>())
    );
    assert!(download_dir.join("base/assets/app.js").is_file());
    assert!(
        !download_dir.join(prd_name.as_str()).exists(),
        "不应出现环境目录重复嵌套"
    );
    assert_eq!(
        std::fs::read_to_string(download_dir.join("base/index.html")).unwrap(),
        "<html>dev</html>"
    );

    // 8. 清空 dev 只影响 dev，prd 不受影响
    dev.clear_static_bucket().await.unwrap();
    assert!(dev
        .read_json_file::<serde_json::Value>("static", "/base/manifest.json")
        .await
        .is_err());
    assert!(prd
        .read_json_file::<serde_json::Value>("static", "/base/manifest.json")
        .await
        .is_ok());

    // 9. 多层目录
    let nested_name = format!("{}/sub/env", dev_name);
    let nested = MinioService::new_with_prefix(&cfg, &nested_name).await.unwrap();
    assert_eq!(nested.prefix(), nested_name);
    let dirs = dev.list_sub_directories().await.unwrap();
    assert!(
        dirs.contains(&"sub".to_string()),
        "嵌套目录应落在 dev 目录下: {:?}",
        dirs
    );
}
