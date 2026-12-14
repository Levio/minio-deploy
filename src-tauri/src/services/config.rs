use base64::{engine::general_purpose, Engine as _};
use std::fs;
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

use aes_gcm::{
    aead::{rand_core::OsRng, Aead, KeyInit},
    AeadCore, Aes256Gcm,
};

use crate::models::config::{AppConfig, EnvironmentConfig, ValidationResult};
use crate::utils::remote_path::{normalize_prefix, validate_prefix};

pub struct ConfigService {
    config_path: PathBuf,
    key: [u8; 32],
    nonce: [u8; 12],
}

impl ConfigService {
    pub fn new(app_handle: &AppHandle) -> Result<Self, String> {
        let app_dir = app_handle
            .path()
            .app_data_dir()
            .map_err(|e| e.to_string())?;

        Self::from_dir(app_dir)
    }

    /// 从指定目录加载/创建配置服务。
    ///
    /// 与 `new` 共用同一套 AES-GCM 密钥/Nonce 与落盘逻辑，便于单测在临时目录中
    /// 验证凭据只以密文落盘（无需构造 Tauri AppHandle）。
    pub fn from_dir(app_dir: PathBuf) -> Result<Self, String> {
        fs::create_dir_all(&app_dir).map_err(|e| e.to_string())?;

        let config_path = app_dir.join("config.json");
        let key = Self::load_or_create_key(&app_dir)?;

        let nonce = Self::load_or_create_nonce(&app_dir)?;
        Ok(Self {
            config_path,
            key,
            nonce,
        })
    }

    // 加载或创建密钥
    fn load_or_create_key(app_dir: &PathBuf) -> Result<[u8; 32], String> {
        let key_path = app_dir.join(".key");

        if key_path.exists() {
            println!("nonce_path: {:?}", key_path);
            let key_str = fs::read_to_string(&key_path).map_err(|e| e.to_string())?;

            let key_bytes = general_purpose::STANDARD
                .decode(key_str.trim())
                .map_err(|e| e.to_string())?;

            let mut key = [0u8; 32];
            key.copy_from_slice(&key_bytes);
            Ok(key)
        } else {
            let key = Aes256Gcm::generate_key(&mut OsRng);
            let key_str = general_purpose::STANDARD.encode(&key);
            fs::write(&key_path, key_str).map_err(|e| e.to_string())?;
            Ok(key.into())
        }
    }

    // 加载或创建密钥
    fn load_or_create_nonce(app_dir: &PathBuf) -> Result<[u8; 12], String> {
        let key_path = app_dir.join(".nonce");

        if key_path.exists() {
            println!("nonce_path: {:?}", key_path);
            let key_str = fs::read_to_string(&key_path).map_err(|e| e.to_string())?;

            let key_bytes = general_purpose::STANDARD
                .decode(key_str.trim())
                .map_err(|e| e.to_string())?;

            let mut key = [0u8; 12];
            key.copy_from_slice(&key_bytes);
            Ok(key)
        } else {
            let key = Aes256Gcm::generate_nonce(&mut OsRng);
            let key_str = general_purpose::STANDARD.encode(&key);
            fs::write(&key_path, key_str).map_err(|e| e.to_string())?;
            Ok(key.into())
        }
    }

    // 加密
    fn encrypt(&self, data: &str) -> Result<String, String> {
        let cipher = Aes256Gcm::new(&self.key.into());
        let ciphertext = cipher
            .encrypt((&self.nonce).into(), data.as_bytes())
            .map_err(|e| e.to_string())?;
        let res = general_purpose::STANDARD.encode(ciphertext);
        Ok(res)
    }

    // 解密
    fn decrypt(&self, encrypted: &str) -> Result<String, String> {
        let cipher = Aes256Gcm::new(&self.key.into());

        let ciphertext = general_purpose::STANDARD
            .decode(encrypted)
            .map_err(|e| e.to_string())?;

        let plaintext = cipher
            .decrypt(&self.nonce.into(), ciphertext.as_ref())
            .map_err(|e| e.to_string())?;

        String::from_utf8(plaintext).map_err(|e| e.to_string())
    }

    /// 加载配置
    pub fn load_config(&self) -> Result<AppConfig, String> {
        if !self.config_path.exists() {
            return Ok(AppConfig::default());
        }

        let content = fs::read_to_string(&self.config_path).map_err(|e| e.to_string())?;

        let mut config: AppConfig = serde_json::from_str(&content).map_err(|e| e.to_string())?;

        for (_, env) in config.environments.iter_mut() {
            env.minio.secret_key = self.decrypt(&env.minio.secret_key)?;
            // 兼容旧配置：目录前缀统一规范化（空字符串表示桶根目录）
            env.minio.prefix = normalize_prefix(&env.minio.prefix);
        }

        // Nexus 密码与 MinIO 密钥一样，落盘时使用 AES-GCM 加密；匿名留空则保持空字符串
        if let Some(nexus) = config.nexus.as_mut() {
            if !nexus.password.is_empty() {
                nexus.password = self.decrypt(&nexus.password)?;
            }
        }

        Ok(config)
    }

    /// 保存配置
    pub fn save_config(&self, mut config: AppConfig) -> Result<(), String> {
        for (_, env) in config.environments.iter_mut() {
            env.minio.prefix = normalize_prefix(&env.minio.prefix);
            env.minio.secret_key = self.encrypt(&env.minio.secret_key)?;
        }

        // Nexus 密码加密存储；留空表示匿名访问，不生成密文
        if let Some(nexus) = config.nexus.as_mut() {
            if !nexus.password.is_empty() {
                nexus.password = self.encrypt(&nexus.password)?;
            }
        }

        let content = serde_json::to_string_pretty(&config).map_err(|e| e.to_string())?;
        fs::write(&self.config_path, content).map_err(|e| e.to_string())?;
        Ok(())
    }

    /// 验证环境配置
    pub fn validate_environment(&self, env: &EnvironmentConfig) -> ValidationResult {
        let mut errors = Vec::new();

        if env.name.is_empty() {
            errors.push("环境名称不能为空".to_string());
        }

        if env.minio.host.is_empty() {
            errors.push("MinIO 主机地址不能为空".to_string());
        }

        if env.minio.port == 0 {
            errors.push("MinIO 端口不能为空".to_string());
        }

        if env.minio.access_key.is_empty() {
            errors.push("访问账号不能为空".to_string());
        }

        if env.minio.secret_key.is_empty() {
            errors.push("密钥不能为空".to_string());
        }

        if let Err(e) = validate_prefix(&env.minio.prefix) {
            errors.push(e);
        }

        ValidationResult {
            valid: errors.is_empty(),
            errors,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::config::NexusConfig;
    use tempfile::tempdir;

    fn sample_nexus(password: &str) -> NexusConfig {
        NexusConfig {
            base_url: "https://nexus.xxx.cn".to_string(),
            repository: "aseit-magnet-usekit".to_string(),
            path_prefix: "com/aseit".to_string(),
            ca_cert_path: String::new(),
            username: "jenkins".to_string(),
            password: password.to_string(),
        }
    }

    #[test]
    fn nexus_credentials_encrypted_at_rest() {
        let dir = tempdir().unwrap();
        let service = ConfigService::from_dir(dir.path().to_path_buf()).unwrap();

        let mut config = AppConfig::default();
        config.nexus = Some(sample_nexus("s3cret"));
        service.save_config(config).unwrap();

        // 直接读取落盘原文：密码必须是 AES-GCM 密文，不能出现明文
        let raw = fs::read_to_string(dir.path().join("config.json")).unwrap();
        assert!(
            !raw.contains("s3cret"),
            "Nexus 密码不允许明文落盘，实际内容: {}",
            raw
        );
        assert!(raw.contains("\"nexus\""), "配置应包含 nexus 节: {}", raw);

        // 往返读取应能解密还原明文
        let loaded = service.load_config().unwrap();
        let nexus = loaded.nexus.expect("加载后应存在 nexus 配置");
        assert_eq!(nexus.password, "s3cret");
        assert_eq!(nexus.base_url, "https://nexus.xxx.cn");
        assert_eq!(nexus.repository, "aseit-magnet-usekit");
    }

    #[test]
    fn nexus_anonymous_password_stays_empty() {
        let dir = tempdir().unwrap();
        let service = ConfigService::from_dir(dir.path().to_path_buf()).unwrap();

        // 匿名访问：空密码不加密、不报错，落盘仍为空字符串
        let mut config = AppConfig::default();
        config.nexus = Some(sample_nexus(""));
        service.save_config(config).unwrap();

        let raw = fs::read_to_string(dir.path().join("config.json")).unwrap();
        assert!(raw.contains("\"password\": \"\""), "匿名密码应为空串: {}", raw);

        let loaded = service.load_config().unwrap();
        assert_eq!(loaded.nexus.unwrap().password, "");
    }
}
