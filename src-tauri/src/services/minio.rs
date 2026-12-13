use mime_guess;
use s3::bucket::Bucket;
use s3::creds::Credentials;
use s3::region::Region;
use serde::de::DeserializeOwned;

use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use futures::stream::{FuturesUnordered, StreamExt};
use sha2::{Digest, Sha256};
use walkdir::WalkDir;

use crate::models::config::MinioConfig;
use crate::models::deploy::{DeployVersion, EnvironmentVersions};
use crate::utils::remote_path;

pub struct MinioService {
    static_bucket: Bucket,
    zip_bucket: Bucket,
    /// 桶内目录前缀，用于区分环境（如 local / dev / prd），空字符串表示根目录
    prefix: String,
}

impl MinioService {
    /// 创建MinIo服务实例，并绑定一个「桶内目录」前缀（用于区分环境，如 local / dev / prd）
    ///
    /// 绑定后，所有以 `/` 开头的远程路径都会自动加上该前缀；
    /// 例如前缀为 `dev` 时，`/base/index.html` 实际写入 `dev/base/index.html`。
    /// 若目录在桶中不存在，会自动新建。
    pub async fn new_with_prefix(config: &MinioConfig, prefix: &str) -> Result<Self, String> {
        let service = Self::new_with_prefix_no_create(config, prefix).await?;
        // 目录不存在时直接创建，保证「指定目录 + 不存在则新建」
        service.ensure_dir_exists().await?;
        Ok(service)
    }

    /// 与 [`MinioService::new_with_prefix`] 相同，但不会创建目录（用于只读的目录浏览）
    pub async fn new_with_prefix_no_create(
        config: &MinioConfig,
        prefix: &str,
    ) -> Result<Self, String> {
        let prefix = remote_path::normalize_prefix(prefix);
        Self::new_inner(config, prefix).await
    }

    async fn new_inner(config: &MinioConfig, prefix: String) -> Result<Self, String> {
        let credentials = Credentials::new(
            Some(&config.access_key),
            Some(&config.secret_key),
            None,
            None,
            None,
        )
        .map_err(|e| e.to_string())?;

        let region = Region::Custom {
            region: "us-east-1".to_string(),
            endpoint: format!(
                "{}://{}:{}",
                if config.use_ssl { "https" } else { "http" },
                config.host,
                config.port
            ),
        };
        let bucket_name = config.bucket.as_deref().unwrap_or("static");
        let mut static_bucket = Bucket::new(bucket_name, region.clone(), credentials.clone())
            .map_err(|e| e.to_string())?
            .with_path_style();

        let mut zip_bucket = Bucket::new("webzip", region.clone(), credentials.clone())
            .map_err(|e| e.to_string())?
            .with_path_style();

        // 确保两个bucket都存在，不存在则创建
        static_bucket = Self::ensure_bucket_exists(static_bucket, &region, &credentials).await?;
        zip_bucket = Self::ensure_bucket_exists(zip_bucket, &region, &credentials).await?;

        let service = Self {
            static_bucket: *static_bucket,
            zip_bucket: *zip_bucket,
            prefix,
        };
        Ok(service)
    }

    /// 当前绑定的桶内目录前缀（不带首尾斜杠，空字符串表示根目录）
    pub fn prefix(&self) -> &str {
        &self.prefix
    }

    /// 把「相对于当前前缀」的路径解析成真正的对象 key
    ///
    /// - 以 `/` 开头的路径视为相对于环境前缀的路径（描述符占位对象路径除外）
    /// - 其他路径视为已经是完整 key，保持原样（兼容早期调用方式）
    fn resolve_key(&self, remote_path: &str) -> String {
        if self.prefix.is_empty() {
            return remote_path.to_string();
        }
        if remote_path.starts_with('/') {
            return remote_path::join_key(&[&self.prefix, remote_path]);
        }
        remote_path.to_string()
    }

    /// 把「相对于当前前缀」的目录转换成用于 list 的前缀
    fn resolve_prefix(&self, remote_prefix: &str) -> String {
        let raw = remote_path::ensure_trailing_slash(remote_prefix);
        if self.prefix.is_empty() {
            return raw;
        }
        if raw.is_empty() {
            return format!("{}/", self.prefix);
        }
        format!("{}/{}", self.prefix, raw)
    }

    /// 列出当前前缀下的所有对象 key
    async fn list_keys_under(&self, prefix: &str) -> Result<Vec<String>, String> {
        let results = self
            .static_bucket
            .list(prefix.to_string(), None)
            .await
            .map_err(|e| format!("列出文件失败: {}", e))?;

        Ok(results
            .into_iter()
            .flat_map(|list| list.contents)
            .map(|object| object.key)
            .collect())
    }

    /// 确保当前绑定的目录在桶中存在（不存在则新建）
    ///
    /// S3/MinIO 没有真正的目录，这里通过写入一个以 `/` 结尾的零字节占位对象来创建目录，
    /// 这样在 MinIO 控制台里可以直接看到 local / dev / prd 等目录。
    pub async fn ensure_dir_exists(&self) -> Result<(), String> {
        if self.prefix.is_empty() {
            return Ok(());
        }
        self.ensure_sub_dir("").await
    }

    /// 确保当前绑定目录下的某个子目录存在（`sub_dir` 为相对路径，如 `base`）
    pub async fn ensure_sub_dir(&self, sub_dir: &str) -> Result<(), String> {
        let dir_key = self.resolve_prefix(sub_dir);
        if dir_key.is_empty() {
            return Ok(());
        }
        // 已经存在任何对象（含占位对象）就认为目录已存在
        if !self.list_keys_under(&dir_key).await?.is_empty() {
            return Ok(());
        }
        self.static_bucket
            .put_object_with_content_type(&dir_key, &[], "application/x-directory")
            .await
            .map_err(|e| format!("创建目录 {} 失败: {}", dir_key, e))?;
        println!("已创建MinIO目录: {}", dir_key);
        Ok(())
    }

    // 检查bucket是否存在，不存在则创建
    async fn ensure_bucket_exists(
        bucket: Box<Bucket>,
        region: &Region,
        credentials: &Credentials,
    ) -> Result<Box<Bucket>, String> {
        let is_exists = bucket.exists().await.map_err(|e| e.to_string())?;
        if !is_exists {
            let response = Bucket::create_with_path_style(
                &bucket.name(),
                region.clone(),
                credentials.clone(),
                s3::BucketConfiguration::default(),
            )
            .await
            .map_err(|e| e.to_string())?;
            let res = response.bucket;
            Ok(res)
        } else {
            Ok(bucket.clone())
        }
    }

    // 测试连接
    pub async fn test_connection(&self) -> Result<bool, String> {
        match self.static_bucket.list("".to_string(), None).await {
            Ok(_) => Ok(true),
            Err(e) => Err(format!("连接失败: {}", e)),
        }
    }

    // 上传文件
    pub async fn upload_file(
        &self,
        bucket: &str,
        local_path: &Path,
        remote_path: &str,
    ) -> Result<(), String> {
        let mut file = fs::File::open(local_path).map_err(|e| format!("打开文件失败: {}", e))?;

        let mut buffer = Vec::new();
        // 由于前端单文件较小，直接读取到内存上传
        file.read_to_end(&mut buffer)
            .map_err(|e| format!("读取文件失败: {}", e))?;

        let bucket = if bucket == "static" {
            &self.static_bucket
        } else {
            &self.zip_bucket
        };

        let content_type = mime_guess::from_path(&local_path)
            .first_or_octet_stream()
            .to_string();
        let remote_file_path = self.resolve_key(&remote_path.replace("//", "/"));
        bucket
            .put_object_with_content_type(remote_file_path, &buffer, &content_type)
            .await
            .map_err(|e| format!("上传文件失败: {}", e))?;

        Ok(())
    }

    // 上传文件夹
    #[allow(dead_code)]
    pub async fn upload_folder(
        &self,
        bucket: &str,
        local_folder: &Path,
        remote_prefix: &str,
    ) -> Result<Vec<String>, String> {
        let mut uploaded_files = Vec::new();

        // 先删除remote中对应的文件夹
        self.delete_folder_parallel(bucket, remote_prefix, 8)
            .await?;

        for entry in WalkDir::new(local_folder)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_file())
        {
            let relative_path = entry
                .path()
                .strip_prefix(local_folder)
                .map_err(|e| e.to_string())?;

            let remote_path = format!(
                "{}/{}",
                remote_prefix,
                relative_path.to_string_lossy().replace("\\", "/")
            );

            self.upload_file(bucket, entry.path(), &remote_path)
                .await
                .map_err(|e| e.to_string())?;
            uploaded_files.push(remote_path);
        }

        Ok(uploaded_files)
    }

    // 并行上传文件夹
    pub async fn upload_folder_parallel(
        &self,
        bucket: &str,
        local_folder: &Path,
        remote_prefix: &str,
        max_concurrent: usize,
    ) -> Result<Vec<String>, String> {
        // 先删除remote中对应的文件夹
        self.delete_folder_parallel(bucket, remote_prefix, 8)
            .await?;

        // 收集所有需要上传的文件
        let mut files_to_upload = Vec::new();
        for entry in WalkDir::new(local_folder)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_file())
        {
            let relative_path = entry
                .path()
                .strip_prefix(local_folder)
                .map_err(|e| e.to_string())?;

            let remote_path = format!(
                "{}/{}",
                remote_prefix,
                relative_path.to_string_lossy().replace("\\", "/")
            );

            files_to_upload.push((entry.path().to_path_buf(), self.resolve_key(&remote_path)));
        }

        let total_files = files_to_upload.len();
        println!(
            "开始并行上传 {} 个文件，最大并发数: {}",
            total_files, max_concurrent
        );

        // 克隆 bucket 用于并行任务
        let bucket_ref = if bucket == "static" {
            self.static_bucket.clone()
        } else {
            self.zip_bucket.clone()
        };

        // 使用信号量控制并发数
        let semaphore = std::sync::Arc::new(tokio::sync::Semaphore::new(max_concurrent));
        let mut tasks = FuturesUnordered::new();

        for (local_path, remote_path) in files_to_upload {
            let semaphore_clone = semaphore.clone();
            let bucket_clone = bucket_ref.clone();

            // 读取文件内容到内存
            let file_data = match fs::read(&local_path) {
                Ok(data) => data,
                Err(e) => return Err(format!("读取文件 {:?} 失败: {}", local_path, e)),
            };

            let content_type = mime_guess::from_path(&local_path)
                .first_or_octet_stream()
                .to_string();

            let task = async move {
                let _permit = semaphore_clone.acquire().await.unwrap();
                let remote_file_path = remote_path.replace("//", "/");

                bucket_clone
                    .put_object_with_content_type(&remote_file_path, &file_data, &content_type)
                    .await
                    .map_err(|e| format!("上传文件 {} 失败: {}", remote_file_path, e))?;

                Ok::<String, String>(remote_file_path)
            };

            tasks.push(task);
        }

        // 收集结果
        let mut uploaded_files = Vec::new();
        let mut completed = 0;
        while let Some(result) = tasks.next().await {
            match result {
                Ok(remote_path) => {
                    completed += 1;
                    println!("上传进度: {}/{}", completed, total_files);
                    uploaded_files.push(remote_path);
                }
                Err(e) => return Err(e),
            }
        }

        println!("并行上传完成，共上传 {} 个文件", uploaded_files.len());
        Ok(uploaded_files)
    }

    // 删除文件夹
    #[allow(dead_code)]
    pub async fn delete_folder(&self, bucket: &str, remote_prefix: &str) -> Result<(), String> {
        let is_static = bucket == "static";
        let prefix = if is_static {
            self.resolve_prefix(remote_prefix)
        } else {
            remote_path::ensure_trailing_slash(remote_prefix)
        };

        let bucket = if is_static {
            &self.static_bucket
        } else {
            &self.zip_bucket
        };

        let results = bucket
            .list(prefix.clone(), None)
            .await
            .map_err(|e| format!("列出文件失败: {}", e))?;

        let mut keys = Vec::new();
        for list in results {
            for object in list.contents {
                keys.push(object.key);
            }
        }

        for key in keys {
            bucket
                .delete_object(&key)
                .await
                .map_err(|e| format!("删除对象 {} 失败: {}", key, e))?;
            println!("已删除对象: {}", key);
        }
        Ok(())
    }

    // 并行删除文件夹
    pub async fn delete_folder_parallel(
        &self,
        bucket: &str,
        remote_prefix: &str,
        max_concurrent: usize,
    ) -> Result<(), String> {
        let prefix = if bucket == "static" {
            self.resolve_prefix(remote_prefix)
        } else {
            remote_path::ensure_trailing_slash(remote_prefix)
        };

        let bucket_ref = if bucket == "static" {
            self.static_bucket.clone()
        } else {
            self.zip_bucket.clone()
        };

        // 列出所有需要删除的文件
        let results = bucket_ref
            .list(prefix.clone(), None)
            .await
            .map_err(|e| format!("列出文件失败: {}", e))?;

        let mut keys = Vec::new();
        for list in results {
            for object in list.contents {
                keys.push(object.key);
            }
        }

        let total_files = keys.len();
        if total_files == 0 {
            println!("没有需要删除的文件");
            return Ok(());
        }

        println!(
            "开始并行删除 {} 个文件，最大并发数: {}",
            total_files, max_concurrent
        );

        // 使用信号量控制并发数
        let semaphore = std::sync::Arc::new(tokio::sync::Semaphore::new(max_concurrent));
        let mut tasks = FuturesUnordered::new();

        for key in keys {
            let semaphore_clone = semaphore.clone();
            let bucket_clone = bucket_ref.clone();
            let key_clone = key.clone();

            let task = async move {
                let _permit = semaphore_clone.acquire().await.unwrap();

                bucket_clone
                    .delete_object(&key_clone)
                    .await
                    .map_err(|e| format!("删除对象 {} 失败: {}", key_clone, e))?;

                Ok::<String, String>(key_clone)
            };

            tasks.push(task);
        }

        // 收集结果
        let mut completed = 0;
        while let Some(result) = tasks.next().await {
            match result {
                Ok(key) => {
                    completed += 1;
                    println!("删除进度: {}/{} - 已删除: {}", completed, total_files, key);
                }
                Err(e) => return Err(e),
            }
        }

        println!("并行删除完成，共删除 {} 个文件", total_files);
        Ok(())
    }

    // 把对象 key 转换成相对于指定前缀的本地相对路径
    fn local_relative_path(key: &str, strip_prefix: &str) -> String {
        let key = key.trim_start_matches('/');
        let relative = key.strip_prefix(strip_prefix).unwrap_or(key);
        relative.trim_start_matches('/').to_string()
    }

    // 下载文件
    pub async fn download_file(
        &self,
        bucket: &str,
        remote_path: &str,
        local_path: &Path,
    ) -> Result<(), String> {
        let is_static = bucket == "static";
        let bucket = if is_static {
            &self.static_bucket
        } else {
            &self.zip_bucket
        };
        let remote_file_path = if is_static {
            self.resolve_key(remote_path)
        } else {
            remote_path.to_string()
        };
        let response = bucket
            .get_object(&remote_file_path)
            .await
            .map_err(|e| format!("下载文件失败: {}", e))?;

        if let Some(parent) = local_path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("创建目录失败: {}", e))?;
        }
        println!("local_path: {:?}, key: {}", local_path, remote_file_path);
        fs::write(local_path, response.bytes()).map_err(|e| format!("写入文件失败: {}", e))?;

        Ok(())
    }

    // 下载文件夹
    #[allow(dead_code)]
    pub async fn download_folder(
        &self,
        bucket_str: &str,
        prefix: &str,
        local_path: &Path,
    ) -> Result<(), String> {
        let bucket = if bucket_str == "static" {
            &self.static_bucket
        } else {
            &self.zip_bucket
        };
        let list_prefix = if bucket_str == "static" {
            self.resolve_prefix(prefix)
        } else {
            prefix.to_string()
        };
        let results = bucket
            .list(list_prefix.clone(), None)
            .await
            .map_err(|e| format!("列出文件失败: {}", e))?;

        for list in results {
            for object in list.contents {
                // 保留请求的目录结构，从环境前缀开始截断
                let relative = Self::local_relative_path(&object.key, &self.resolve_prefix("/"));
                if relative.is_empty() {
                    continue;
                }
                // 传入相对于环境前缀的路径，download_file 内部会补上环境前缀
                let remote_path = format!("/{}", relative);
                let local_file_path = local_path.join(relative);
                self.download_file(&bucket_str, &remote_path, &local_file_path)
                    .await?;
            }
        }

        Ok(())
    }

    // 并行下载文件夹
    pub async fn download_folder_parallel(
        &self,
        bucket_str: &str,
        prefix: &str,
        local_path: &Path,
        max_concurrent: usize,
    ) -> Result<(), String> {
        let bucket = if bucket_str == "static" {
            &self.static_bucket
        } else {
            &self.zip_bucket
        };

        let list_prefix = if bucket_str == "static" {
            self.resolve_prefix(prefix)
        } else {
            prefix.to_string()
        };

        // 获取所有需要下载的文件列表
        let results = bucket
            .list(list_prefix.clone(), None)
            .await
            .map_err(|e| format!("列出文件失败: {}", e))?;

        let mut files_to_download = Vec::new();
        for list in results {
            for object in list.contents {
                if !object.key.ends_with('/') {
                    // 本地相对路径要保留请求的目录结构（如 base/...），所以从环境前缀开始截断
                    let relative = Self::local_relative_path(&object.key, &self.resolve_prefix("/"));
                    if relative.is_empty() {
                        continue;
                    }
                    let local_file_path = local_path.join(&relative);
                    // 传入相对于环境前缀的路径，download_file 内部会补上环境前缀
                    let remote_path = format!("/{}", relative);
                    files_to_download.push((remote_path, local_file_path));
                }
            }
        }

        let total_files = files_to_download.len();
        println!(
            "开始并行下载 {} 个文件，最大并发数: {}",
            total_files, max_concurrent
        );

        // 使用信号量控制并发数
        let semaphore = std::sync::Arc::new(tokio::sync::Semaphore::new(max_concurrent));
        let mut tasks = FuturesUnordered::new();

        for (remote_key, local_file_path) in files_to_download {
            let semaphore_clone = semaphore.clone();

            let task = async move {
                let _permit = semaphore_clone.acquire().await.unwrap();
                self.download_file(&bucket_str, &remote_key, &local_file_path)
                    .await?;

                Ok::<String, String>(remote_key)
            };

            tasks.push(task);
        }

        // 收集结果
        let mut completed = 0;
        while let Some(result) = tasks.next().await {
            match result {
                Ok(_) => {
                    completed += 1;
                    println!("下载进度: {}/{}", completed, total_files);
                }
                Err(e) => return Err(e),
            }
        }

        println!("并行下载完成，共下载 {} 个文件", total_files);
        Ok(())
    }

    // 删除文件
    // pub async fn delete_file(&self, remote_path: &str) -> Result<(), String> {
    //     self.static_bucket
    //         .delete_object(remote_path)
    //         .await
    //         .map_err(|e| format!("删除文件失败: {}", e))?;
    //     Ok(())
    // }

    // 计算文件哈希
    pub fn calculate_file_hash(file_path: &Path) -> Result<String, String> {
        let mut file = fs::File::open(file_path).map_err(|e| format!("打开文件失败: {}", e))?;

        let mut hasher = Sha256::new();
        let mut buffer = Vec::new();
        file.read_to_end(&mut buffer)
            .map_err(|e| format!("读取文件失败: {}", e))?;

        hasher.update(&buffer);
        Ok(format!("{:x}", hasher.finalize()))
    }

    // 创建zip包
    pub fn create_zip(source_dir: &Path, output_path: &Path) -> Result<(), String> {
        let file = fs::File::create(output_path).map_err(|e| format!("创建文件失败: {}", e))?;

        let mut zip = zip::ZipWriter::new(file);
        let options =
            zip::write::FileOptions::default().compression_method(zip::CompressionMethod::Deflated);

        for entry in WalkDir::new(source_dir)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_file())
        {
            let path = entry.path();
            let name = path.strip_prefix(source_dir).map_err(|e| e.to_string())?;

            zip.start_file(name.to_string_lossy().into_owned(), options)
                .map_err(|e| format!("添加文件到ZIP失败: {}", e))?;

            let mut file = fs::File::open(path).map_err(|e| format!("打开文件失败: {}", e))?;

            std::io::copy(&mut file, &mut zip).map_err(|e| format!("写入文件到ZIP失败: {}", e))?;
        }
        zip.finish()
            .map_err(|e| format!("关闭ZIP文件失败: {}", e))?;
        Ok(())
    }

    // 加压到临时目录
    pub fn unzip_to_temp_dir(zip_path: &Path) -> Result<(PathBuf, PathBuf), String> {
        // 打开 zip 文件
        let file =
            std::fs::File::open(zip_path).map_err(|e| format!("打开 ZIP 文件失败: {}", e))?;

        // 读取压缩包内容
        let mut archive =
            zip::ZipArchive::new(file).map_err(|e| format!("读取 ZIP 文件失败: {}", e))?;

        // 找出manifest.json文件所在目录
        let mut manifest_dir: Option<PathBuf> = None;

        for i in 0..archive.len() {
            let file = archive
                .by_index(i)
                .map_err(|e| format!("读取 ZIP 条目失败: {}", e))?;
            let path = file.mangled_name();

            if path
                .file_name()
                .map(|f| f == "manifest.json" || f == "manifast.json")
                .unwrap_or(false)
            {
                println!("path: {:?}", path);
                if let Some(parent) = path.parent() {
                    manifest_dir = Some(parent.to_path_buf());
                } else {
                    manifest_dir = Some(PathBuf::new());
                }
                break;
            }
        }

        let manifest_dir = manifest_dir.ok_or_else(|| {
            return format!("未找到 manifest.json 或 manifast.json 文件");
        })?;
        println!("manifest_dir: {:?}", manifest_dir);
        // 创建一个临时目录（自动在系统临时文件夹中）
        let temp_dir = tempfile::tempdir().map_err(|e| format!("创建临时目录失败: {}", e))?;
        let extract_path = temp_dir.keep().to_path_buf();

        // 解压所有文件
        for i in 0..archive.len() {
            let mut file = archive
                .by_index(i)
                .map_err(|e| format!("读取 ZIP 条目失败: {}", e))?;
            let outpath = extract_path.join(file.mangled_name());
            // 判断是否应该解压
            let should_extract = if manifest_dir.as_os_str().is_empty() {
                // manifest 在顶层 → 解压全部
                true
            } else {
                // manifest 在子目录 → 只解压该目录下内容
                file.mangled_name().starts_with(&manifest_dir)
            };

            if !should_extract {
                continue;
            }

            if file.name().ends_with('/') {
                // 是目录则创建
                std::fs::create_dir_all(&outpath).map_err(|e| format!("创建目录失败: {}", e))?;
            } else {
                // 是文件则写入
                if let Some(parent) = outpath.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| format!("创建目录失败: {}", e))?;
                }
                let mut outfile =
                    std::fs::File::create(&outpath).map_err(|e| format!("创建文件失败: {}", e))?;
                std::io::copy(&mut file, &mut outfile)
                    .map_err(|e| format!("写入文件失败: {}", e))?;
            }
        }

        // 返回临时目录路径（注意：tempdir 会在 drop 时删除！）
        println!("extract_path: {:?}", extract_path);
        println!(
            "manifest_dir: {:?}",
            extract_path.clone().join(&manifest_dir)
        );
        Ok((
            extract_path.clone(),
            extract_path.clone().join(manifest_dir),
        ))
    }
    // 保存版本信息到minio
    pub async fn save_version_info(
        &self,
        package_name: &str,
        version: &DeployVersion,
    ) -> Result<(), String> {
        let year_month = chrono::Local::now().format("%Y%m").to_string();
        let version_file = format!("versions/{}/{}.json", &year_month, package_name);
        let mut remote_content = self
            .get_version_info(&year_month, &package_name)
            .await
            .unwrap_or(Vec::new());
        remote_content.insert(0, version.clone());
        let content = serde_json::to_string_pretty(&remote_content)
            .map_err(|e| format!("序列化版本信息失败: {}", e))?;

        self.zip_bucket
            .put_object_with_content_type(&version_file, content.as_bytes(), "application/json")
            .await
            .map_err(|e| format!("保存版本信息失败: {}", e))?;
        Ok(())
    }

    pub async fn save_latest_version_info(
        &self,
        package_name: &str,
        version: &DeployVersion,
    ) -> Result<(), String> {
        let latest_version_file = "versions/latest.json".to_string();

        let mut remote_content = self
            .get_version_info("", "latest")
            .await
            .unwrap_or(Vec::new());

        let mut flag = false;
        if let Some(item) = remote_content
            .iter_mut()
            .find(|i| i.package_name == package_name)
        {
            *item = version.clone();
            flag = true;
        }
        if !flag {
            remote_content.push(version.clone());
        }

        let content = serde_json::to_string_pretty(&remote_content)
            .map_err(|e| format!("序列化版本信息失败: {}", e))?;

        self.zip_bucket
            .put_object_with_content_type(
                &latest_version_file,
                content.as_bytes(),
                "application/json",
            )
            .await
            .map_err(|e| format!("保存最新版本信息失败: {}", e))?;
        Ok(())
    }

    pub async fn save_latest_versions_force(
        &self,
        versions: Vec<DeployVersion>,
    ) -> Result<(), String> {
        let latest_version_file = "versions/latest.json".to_string();

        let content = serde_json::to_string_pretty(&versions)
            .map_err(|e| format!("序列化版本信息失败: {}", e))?;

        self.zip_bucket
            .put_object_with_content_type(
                &latest_version_file,
                content.as_bytes(),
                "application/json",
            )
            .await
            .map_err(|e| format!("保存最新版本信息失败: {}", e))?;
        Ok(())
    }

    // 读取json文件
    pub async fn read_json_file<T: DeserializeOwned>(
        &self,
        bucket: &str,
        remote_path: &str,
    ) -> Result<T, String> {
        let is_static = bucket == "static";
        let bucket = if is_static {
            &self.static_bucket
        } else {
            &self.zip_bucket
        };
        let path = remote_path.replace("//", "/");
        let version_file = if is_static {
            self.resolve_key(&path)
        } else {
            path
        };
        let response = bucket
            .get_object(&version_file)
            .await
            .map_err(|e| format!("获取版本信息失败: {}", e))?;

        let version = serde_json::from_slice(response.bytes())
            .map_err(|e| format!("反序列化版本信息失败: {}", e))?;
        Ok(version)
    }

    // 获取版本信息
    pub async fn get_version_info(
        &self,
        timestamp: &str,
        package_name: &str,
    ) -> Result<Vec<DeployVersion>, String> {
        let version_file = format!("versions/{}/{}.json", timestamp, package_name);

        let version: Vec<DeployVersion> = self.read_json_file("zip", &version_file).await?;

        Ok(version)
    }

    // 获取所有版本信息
    pub async fn get_environment_versions(
        &self,
        env_id: &str,
        env_name: &str,
    ) -> Result<EnvironmentVersions, String> {
        let remote_content = self
            .get_version_info("", "latest")
            .await
            .unwrap_or(Vec::new());

        let mut packages = HashMap::new();
        for item in remote_content {
            packages.insert(item.package_name.clone(), item);
        }

        Ok(EnvironmentVersions {
            env_id: env_id.to_string(),
            env_name: env_name.to_string(),
            packages,
            last_updated: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        })
    }

    // 清空当前环境目录（仅删除本环境前缀下的对象，不会影响其他环境目录）
    //
    // 根目录（未配置前缀）时清空整个桶，传入 `keep_empty_dir` 会保留目录占位对象
    pub async fn clear_static_bucket(&self) -> Result<(), String> {
        self.clear_static_dir(true).await
    }

    /// 清空当前环境目录；`keep_empty_dir` 为 true 时保留目录占位对象，保证目录仍然存在
    pub async fn clear_static_dir(&self, keep_empty_dir: bool) -> Result<(), String> {
        let prefix = self.resolve_prefix("/");
        let dir_key = if prefix.is_empty() {
            None
        } else {
            Some(prefix.clone())
        };

        for key in self.list_keys_under(&prefix).await? {
            if keep_empty_dir && Some(&key) == dir_key.as_ref() {
                continue;
            }
            self.static_bucket
                .delete_object(key.clone())
                .await
                .map_err(|e| format!("删除文件失败: {}", e))?;
            println!("Deleted {}", key);
        }

        println!("Cleared objects from {}", dir_key.as_deref().unwrap_or("static bucket"));
        Ok(())
    }

    // 复制bucket（把源环境目录下的对象复制到目标环境目录，保留相对的目录结构）
    pub async fn copy_bucket(src: &MinioService, dst: &MinioService) -> Result<(), String> {
        let src_prefix = src.resolve_prefix("/");

        for key in src.list_keys_under(&src_prefix).await? {
            if key.ends_with('/') {
                // 目录占位对象，目标目录会在初始化时自动创建
                continue;
            }
            let relative = Self::local_relative_path(&key, &src_prefix);
            if relative.is_empty() {
                continue;
            }
            let dst_key = remote_path::join_key(&[dst.prefix(), &relative]);

            let data = src
                .static_bucket
                .get_object(&key)
                .await
                .map_err(|e| format!("获取文件失败: {}", e))?;
            let content_type = mime_guess::from_path(&relative)
                .first_or_octet_stream()
                .to_string();
            dst.static_bucket
                .put_object_with_content_type(&dst_key, &data.as_slice(), &content_type)
                .await
                .map_err(|e| format!("保存文件失败: {}", e))?;
            println!("Copied {} -> {}", key, dst_key);
        }

        println!("Copied objects successfully");
        Ok(())
    }

    /// 列出当前绑定目录下的直接子目录（只返回一级目录名，按字母排序）
    pub async fn list_sub_directories(&self) -> Result<Vec<String>, String> {
        let prefix = self.resolve_prefix("/");
        let results = self
            .static_bucket
            .list(prefix.clone(), Some("/".to_string()))
            .await
            .map_err(|e| format!("列出目录失败: {}", e))?;

        let mut dirs: Vec<String> = Vec::new();
        for list in &results {
            for item in list.common_prefixes.clone().unwrap_or_default() {
                if let Some(name) = item
                    .prefix
                    .strip_prefix(&prefix)
                    .map(|s| s.trim_end_matches('/').to_string())
                {
                    if !name.is_empty() {
                        dirs.push(name);
                    }
                }
            }
            // 部分 S3 兼容服务会忽略 delimiter，直接从 key 里推导一级目录
            if list.common_prefixes.is_none() {
                for object in &list.contents {
                    let rest = match object.key.strip_prefix(&prefix) {
                        Some(rest) => rest,
                        None => continue,
                    };
                    if let Some((first, _)) = rest.split_once('/') {
                        if !first.is_empty() {
                            dirs.push(first.to_string());
                        }
                    }
                }
            }
        }
        dirs.sort();
        dirs.dedup();
        Ok(dirs)
    }
}
