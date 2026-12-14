import type { NexusConfig } from "@/types/config";

/**
 * Nexus 仓库中的一个制品。
 *
 * 字段与后端 `NexusAsset` 的序列化结果保持一致（snake_case）：
 * - `path` 为相对仓库根目录的路径，例如
 *   `com/aseit/aseit-magnet-usekit-dev-1.0.0/45/aseit-magnet-usekit-dev-1.0.0-45.tar`
 * - `version` 由路径末级目录解析而来（如 `45`）
 */
export interface NexusAsset {
  file_name: string;
  path: string;
  download_url: string;
  size: number;
  last_modified: string;
  /** 版号（构建号），优先取文件名末段，如 2；解析不到时回退路径末级目录 */
  version: string;
  /** 从文件名解析出的包名，如 aseit-magnet-usekit */
  package_name: string;
  /** 从文件名解析出的分支/Tag，如 main / dev / dev-animation / v2.0.0 */
  branch: string;
  /** 从文件名解析出的语义化版本段，如 1.0.0（当前仅展示） */
  semver: string;
  /** Nexus 响应里的所属仓库名（跨仓库搜索时用于解析包名） */
  repository: string;
}

/** 从 Nexus 选取版本并部署时的调用参数 */
export interface DeployNexusAssetParams {
  envId: string;
  packageName: string;
  assetPath?: string;
  version?: string;
  description?: string;
  downloadUrl?: string;
  nexus?: NexusConfig;
}
