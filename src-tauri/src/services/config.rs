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

        Ok(config)
    }

    /// 保存配置
    pub fn save_config(&self, mut config: AppConfig) -> Result<(), String> {
        for (_, env) in config.environments.iter_mut() {
            env.minio.prefix = normalize_prefix(&env.minio.prefix);
            env.minio.secret_key = self.encrypt(&env.minio.secret_key)?;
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
