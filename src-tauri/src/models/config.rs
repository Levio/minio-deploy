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

/// 应用配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub version: String,
    pub environments: HashMap<String, EnvironmentConfig>,
    pub default_environment: Option<String>,
    pub auto_backup: Option<bool>,
    pub log_level: Option<String>,
    pub pkgs: Vec<Pkg>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            version: "0.0.1".to_string(),
            environments: HashMap::new(),
            default_environment: None,
            auto_backup: None,
            log_level: Some("info".to_string()),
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
