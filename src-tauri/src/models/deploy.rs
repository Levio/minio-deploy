use serde::{Deserialize, Serialize};
use std::collections::HashMap;

// 部署操作类型
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum DeployAction {
    Upload,   // 上传
    Rollback, // 回滚
    Copy,     // 复制
    Delete,   // 删除
}

/// 部署版本信息
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeployVersion {
    pub version: String,             // 版本号
    pub package_name: String,        // 包名
    pub deploy_time: String,         // 部署时间
    pub deploy_user: String,         // 部署用户
    pub file_hash: String,           // 文件哈希
    pub file_size: u64,              // 文件大小
    pub action: DeployAction,        // 操作类型
    pub description: Option<String>, // 描述
}

// 环境版本信息
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnvironmentVersions {
    pub env_id: String,
    pub env_name: String,
    pub packages: HashMap<String, DeployVersion>,
    pub last_updated: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub version: ManifestVersionField,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManifestVersionField {
    pub branch: String,
    pub hash: String,
    #[serde(rename = "changeLog")]
    pub change_log: String,
}
