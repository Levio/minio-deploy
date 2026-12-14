use serde::{Deserialize, Serialize};

/// Nexus 仓库中的一个制品（搜索结果中的一条）
///
/// 前端「从 Nexus 选择版本」列表直接展示这些字段；`version` 由资产路径的
/// 末级目录解析而来（例如 `.../45/xxx.tar` 的版本为 `45`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NexusAsset {
    /// 文件名，如 `aseit-magnet-usekit-dev-1.0.0-45.tar`
    pub file_name: String,
    /// 相对仓库根目录的路径，如 `com/aseit/aseit-magnet-usekit-dev-1.0.0/45/aseit-magnet-usekit-dev-1.0.0-45.tar`
    pub path: String,
    /// 下载地址（按当前配置的 Nexus 地址与仓库名拼接，供后续下载部署使用）
    pub download_url: String,
    /// 文件大小（字节）
    pub size: u64,
    /// 最后更新时间（Nexus 返回的 ISO 时间字符串，原样透传）
    pub last_modified: String,
    /// 从资产路径末级目录解析出的版本号，如 `45`
    pub version: String,
    /// 从文件名解析出的包名（如 `aseit-magnet-usekit`），解析不出时为空
    #[serde(default)]
    pub package_name: String,
    /// 从文件名解析出的分支或 Tag（如 `main` / `dev` / `dev-animation` / `v2.0.0`）
    #[serde(default)]
    pub branch: String,
    /// 从文件名解析出的语义化版本段（如 `1.0.0`），当前仅展示，不参与版本选择
    #[serde(default)]
    pub semver: String,
    /// Nexus 响应里的所属仓库名；跨仓库搜索时用于解析包名，也便于用户辨认来源
    #[serde(default)]
    pub repository: String,
}
