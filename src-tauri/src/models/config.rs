use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// MinIO 配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MinioConfig {
    pub host: String,           // Minio地址
    pub port: u16,              // Minio端口
    pub access_key: String,     // Minio访问账号
    pub secret_key: String,     // Minio密钥
    pub bucket: Option<String>, // Minio桶名
    #[serde(default)]
    pub prefix: String, // 桶内目录前缀（用于区分环境，如 local/dev/prd），空字符串表示桶根目录
    pub region: Option<String>, // Minio区域
    pub use_ssl: bool,          // Minio是否使用https
}

/// 环境配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnvironmentConfig {
    pub id: String,
    pub name: String,
    pub minio: MinioConfig,
    pub description: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pkg {
    pub name: String,
    pub name_cn: String,
}

/// Nexus 配置（用于从 Nexus 选取已打包的版本）
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NexusConfig {
    #[serde(default)]
    pub base_url: String, // Nexus 地址，如 https://nexus.xxx.cn
    #[serde(default)]
    pub repository: String, // 仓库名，如 aseit-magnet-usekit
    #[serde(default)]
    pub path_prefix: String, // 可选路径前缀，如 com/aseit
    #[serde(default)]
    pub ca_cert_path: String, // 可选：内部 CA 证书文件路径（PEM/DER），留空使用系统信任库
    #[serde(default)]
    pub username: String, // 可选用户名，留空表示匿名
    #[serde(default)]
    pub password: String, // 可选密码，留空表示匿名（落盘时 AES-GCM 加密）
}

/// 应用配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub version: String,
    pub environments: HashMap<String, EnvironmentConfig>,
    pub default_environment: Option<String>,
    pub auto_backup: Option<bool>,
    pub log_level: Option<String>,
    pub pkgs: Vec<Pkg>,
    #[serde(default)]
    pub nexus: Option<NexusConfig>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            version: "0.0.1".to_string(),
            environments: HashMap::new(),
            default_environment: None,
            auto_backup: None,
            log_level: Some("info".to_string()),
            nexus: None,
            pkgs: vec![
                Pkg {
                    name: "ai".to_string(),
                    name_cn: "智能问答".to_string(),
                },
                Pkg {
                    name: "algorithm".to_string(),
                    name_cn: "算法功能包".to_string(),
                },
                Pkg {
                    name: "aseitusekit".to_string(),
                    name_cn: "新版基础功能包".to_string(),
                },
                Pkg {
                    name: "base".to_string(),
                    name_cn: "基础平台功能包".to_string(),
                },
                Pkg {
                    name: "environmentMonitoring".to_string(),
                    name_cn: "环境监测".to_string(),
                },
                Pkg {
                    name: "export".to_string(),
                    name_cn: "访问入口".to_string(),
                },
                Pkg {
                    name: "inspection".to_string(),
                    name_cn: "智能巡视".to_string(),
                },
                Pkg {
                    name: "ioe".to_string(),
                    name_cn: "电子地图".to_string(),
                },
                Pkg {
                    name: "ipcam".to_string(),
                    name_cn: "相机采集装置".to_string(),
                },
                Pkg {
                    name: "recheck".to_string(),
                    name_cn: "联动复核".to_string(),
                },
                Pkg {
                    name: "subordinate".to_string(),
                    name_cn: "模型同步".to_string(),
                },
                Pkg {
                    name: "ysos".to_string(),
                    name_cn: "设备健康管理".to_string(),
                },
                Pkg {
                    name: "digitalTwin".to_string(),
                    name_cn: "数字孪生".to_string(),
                },
                Pkg {
                    name: "drone".to_string(),
                    name_cn: "无人机".to_string(),
                },
                Pkg {
                    name: "hostDetection".to_string(),
                    name_cn: "主机自检".to_string(),
                },
                Pkg {
                    name: "robot".to_string(),
                    name_cn: "机器人".to_string(),
                },
                Pkg {
                    name: "safeguards".to_string(),
                    name_cn: "安全监测".to_string(),
                },
                Pkg {
                    name: "videoQuality".to_string(),
                    name_cn: "视频质量诊断".to_string(),
                },
                Pkg {
                    name: "watching".to_string(),
                    name_cn: "智能值守".to_string(),
                },
                Pkg {
                    name: "webVideo".to_string(),
                    name_cn: "视频调阅".to_string(),
                },
                Pkg {
                    name: "webVideo".to_string(),
                    name_cn: "视频调阅".to_string(),
                },
                Pkg {
                    name: "agentMonitoring".to_string(),
                    name_cn: "智能体监盘".to_string(),
                },
                Pkg {
                    name: "webos".to_string(),
                    name_cn: "模拟三屏".to_string(),
                },
                Pkg {
                    name: "intelligentdiagnosis".to_string(),
                    name_cn: "智能诊断".to_string(),
                },
                Pkg {
                    name: "aseitui".to_string(),
                    name_cn: "组件库".to_string(),
                },
            ],
        }
    }
}

/// 配置验证
#[derive(Debug, Serialize, Deserialize)]
pub struct ValidationResult {
    pub valid: bool,
    pub errors: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_nexus() -> NexusConfig {
        NexusConfig {
            base_url: "https://nexus.xxx.cn".to_string(),
            repository: "aseit-magnet-usekit".to_string(),
            path_prefix: "com/aseit".to_string(),
            ca_cert_path: String::new(),
            username: "jenkins".to_string(),
            password: "s3cr3t".to_string(),
        }
    }

    #[test]
    fn app_config_nexus_round_trip() {
        let mut config = AppConfig::default();
        config.nexus = Some(sample_nexus());

        let json = serde_json::to_string(&config).unwrap();
        assert!(json.contains("\"nexus\""));

        let parsed: AppConfig = serde_json::from_str(&json).unwrap();
        let nexus = parsed.nexus.expect("反序列化后应存在 nexus 配置");
        assert_eq!(nexus.base_url, "https://nexus.xxx.cn");
        assert_eq!(nexus.repository, "aseit-magnet-usekit");
        assert_eq!(nexus.path_prefix, "com/aseit");
        assert_eq!(nexus.username, "jenkins");
        assert_eq!(nexus.password, "s3cr3t");
    }

    #[test]
    fn app_config_without_nexus_is_backward_compatible() {
        let json = r#"{
            "version": "0.0.1",
            "environments": {},
            "default_environment": null,
            "auto_backup": null,
            "log_level": "info",
            "pkgs": []
        }"#;

        let parsed: AppConfig = serde_json::from_str(json).unwrap();
        assert!(parsed.nexus.is_none());
    }
}
