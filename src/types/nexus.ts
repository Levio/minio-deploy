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
  version: string;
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
