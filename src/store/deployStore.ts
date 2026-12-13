import { create } from "zustand";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import type { DeployVersion, EnvironmentVersions } from "@/types/deploy";
import type { NexusConfig } from "@/types/config";
import type { DeployNexusAssetParams, NexusAsset } from "@/types/nexus";

interface DeployStore {
  loading: boolean;
  error: string | null;
  currentVersions: EnvironmentVersions | null;

  // 上传文件夹
  uploadFolder: (
    envId: string,
    packageName: string,
    version?: string,
    description?: string
  ) => Promise<DeployVersion | null>;

  // 上传 ZIP
  uploadZip: (
    envId: string,
    packageName: string,
    version?: string,
    description?: string
  ) => Promise<DeployVersion | null>;

  // 搜索 Nexus 制品（关键词默认由调用方填当前功能包 key）
  searchNexusAssets: (
    keyword?: string,
    nexus?: NexusConfig
  ) => Promise<NexusAsset[]>;

  // 从 Nexus 下载指定版本 → 解压 → 复用上传链路部署
  deployNexusAsset: (params: DeployNexusAssetParams) => Promise<DeployVersion>;

  // 获取环境版本
  getEnvironmentVersions: (envId: string) => Promise<EnvironmentVersions>;

  // 复制环境
  copyEnvironment: (
    sourceEnvId: string,
    targetEnvId: string,
    packageNames?: string[]
  ) => Promise<void>;

  // 回滚版本
  rollbackVersion: (
    envId: string,
    packageName: string,
    targetVersion: string
  ) => Promise<void>;

  // 获取部署历史
  getDeployHistory: (
    envId: string,
    timestamp: string,
    packageName?: string
  ) => Promise<DeployVersion[]>;

  // 卸载包
  uninstallPackage: (envId: string, packageName: string) => Promise<void>;

  // 下载zip包
  downloadPackageZip: (
    envId: string,
    packageName: string,
    verison: string
  ) => Promise<void>;

  // 下载环境快照
  downloadSnapshot: (envId: string) => Promise<void>;

  // 从快照中还原环境
  restoreEnvironment: (envId: string) => Promise<void>;

  // 读取json
  readJsonFile: (
    envId: string,
    jsonPath: string
  ) => Promise<Record<string, any>>;

  // 修改json
  editJsonFile: (
    envId: string,
    jsonPath: string,
    jsonContent: Record<string, any>
  ) => Promise<void>;

  // 上传文件
  uploadFile: (
    envId: string,
    bucket: string,
    remotePath: string
  ) => Promise<void>;

  // 上传文件夹不带版本
  uploadFolderWithoutVersion: (
    envId: string,
    folderName: string
  ) => Promise<void>;

  // 下载文件夹
  downloadFolder: (envId: string, folderName: string) => Promise<void>;
}

export const useDeployStore = create<DeployStore>((set) => ({
  loading: false,
  error: null,
  currentVersions: null,

  uploadFolder: async (envId, packageName, version, description) => {
    set({ loading: true, error: null });
    try {
      // 选择文件夹
      const folderPath = await open({
        directory: true,
        multiple: false,
        title: "选择要上传的文件夹",
      });

      if (!folderPath) {
        throw new Error("未选择文件夹");
      }

      const res = await invoke<DeployVersion>("upload_folder", {
        envId,
        packageName,
        version,
        folderPath,
        action: "Upload",
        description,
      });
      set({ loading: false, error: null });
      return res;
    } catch (error) {
      set({ loading: false, error: error as string });
      console.error(error);
      throw error;
    }
  },

  uploadZip: async (envId, packageName, version, description) => {
    set({ loading: true, error: null });
    try {
      const zipPath = await open({
        filters: [{ name: "ZIP", extensions: ["zip"] }],
        multiple: false,
        title: "选择 ZIP 文件",
      });

      if (!zipPath) {
        throw new Error("未选择文件");
      }

      const result = await invoke<DeployVersion>("upload_zip", {
        envId,
        packageName,
        version,
        zipPath,
        action: "Upload",
        description,
      });

      set({ loading: false });
      return result;
    } catch (error) {
      set({ error: String(error), loading: false });
      console.error(error);
      throw error;
    }
  },

  uploadFile: async (envId, bucket, remotePath) => {
    set({ loading: true, error: null });
    try {
      const filePath = await open({
        multiple: false,
        title: "选择文件",
      });

      if (!filePath) {
        throw new Error("未选择文件");
      }

      await invoke("upload_file", {
        envId,
        bucket,
        filePath,
        remotePath,
      });

      set({ loading: false });
    } catch (error) {
      set({ error: String(error), loading: false });
      console.error(error);
      throw error;
    }
  },

  searchNexusAssets: async (keyword, nexus) => {
    set({ loading: true, error: null });
    try {
      // 只传递真正有值的可选参数，避免依赖 undefined 的序列化行为
      const args: Record<string, unknown> = {};
      const trimmedKeyword = keyword?.trim();
      if (trimmedKeyword) {
        args.keyword = trimmedKeyword;
      }
      if (nexus) {
        args.nexus = nexus;
      }
      const result = await invoke<NexusAsset[]>("search_nexus_assets", args);
      set({ loading: false, error: null });
      return result;
    } catch (error) {
      set({ error: String(error), loading: false });
      console.error(error);
      throw error;
    }
  },

  deployNexusAsset: async ({
    envId,
    packageName,
    assetPath,
    version,
    description,
    downloadUrl,
    nexus,
  }) => {
    set({ loading: true, error: null });
    try {
      // 可选参数为空时不传，后端按「从资产路径解析版本 / 匿名或缺省配置」处理
      const args: Record<string, unknown> = { envId, packageName };
      if (assetPath) args.assetPath = assetPath;
      if (version) args.version = version;
      if (description) args.description = description;
      if (downloadUrl) args.downloadUrl = downloadUrl;
      if (nexus) args.nexus = nexus;

      const result = await invoke<DeployVersion>("deploy_nexus_asset", args);
      set({ loading: false, error: null });
      return result;
    } catch (error) {
      // 失败时恢复按钮状态由调用方在 finally 中处理，这里只记录可读错误
      set({ error: String(error), loading: false });
      console.error(error);
      throw error;
    }
  },

  getEnvironmentVersions: async (envId) => {
    set({ loading: true, error: null });
    try {
      const result = await invoke<EnvironmentVersions>(
        "get_environment_versions",
        {
          envId,
        }
      );
      set({ currentVersions: result, loading: false });
      return result;
    } catch (error) {
      set({ error: String(error), loading: false });
      throw error;
    }
  },

  copyEnvironment: async (sourceEnvId, targetEnvId, packageNames?) => {
    set({ loading: true, error: null });
    try {
      await invoke("copy_environment", {
        sourceEnvId,
        targetEnvId,
        packageNames,
      });
      set({ loading: false });
    } catch (error) {
      set({ error: String(error), loading: false });
      throw error;
    }
  },

  rollbackVersion: async (envId, packageName, targetVersion) => {
    set({ loading: true, error: null });
    try {
      await invoke("rollback_version", {
        envId,
        packageName,
        targetVersion,
      });
      set({ loading: false });
    } catch (error) {
      set({ error: String(error), loading: false });
      throw error;
    }
  },

  getDeployHistory: async (envId, timestamp, packageName) => {
    set({ loading: true, error: null });
    try {
      const result = await invoke<DeployVersion[]>("get_history_records", {
        envId,
        timestamp,
        packageName,
      });
      set({ loading: false });
      return result;
    } catch (error) {
      set({ error: String(error), loading: false });
      throw error;
    }
  },

  uninstallPackage: async (envId, packageName) => {
    set({ loading: true, error: null });
    try {
      await invoke("uninstall_package", {
        envId,
        packageName,
      });
    } catch (error) {
      set({ error: String(error), loading: false });
      throw error;
    }
  },

  downloadPackageZip: async (envId, packageName, verison) => {
    set({ loading: true, error: null });
    try {
      const selected = await open({
        directory: true,
        multiple: false,
        title: "请选择下载保存的文件夹",
      });

      if (!selected) {
        throw new Error("未选择文件夹");
      }
      await invoke("download_package_zip", {
        envId,
        packageName,
        verison,
        localPathStr: selected,
      });
    } catch (error) {
      set({ error: String(error), loading: false });
      throw error;
    }
  },

  downloadSnapshot: async (envId) => {
    set({ loading: true, error: null });
    try {
      const selected = await open({
        directory: true,
        multiple: false,
        title: "请选择下载保存的文件夹",
      });

      if (selected) {
        console.log("用户选择的目录：", selected);
        await invoke("download_snapshot", {
          envId,
          localPathStr: selected,
        });
      } else {
        console.log("用户取消选择");
      }
    } catch (error) {
      set({ error: String(error), loading: false });
      throw error;
    }
  },

  restoreEnvironment: async (envId) => {
    set({ loading: true, error: null });
    try {
      const snapshotPath = await open({
        filters: [{ name: "ZIP", extensions: ["zip"] }],
        multiple: false,
        title: "选择对应的 快照ZIP 文件",
      });

      if (!snapshotPath) {
        throw new Error("未选择文件");
      }
      await invoke("restore_environment", {
        envId,
        snapshotPath,
      });
    } catch (error) {
      set({ error: String(error), loading: false });
      throw error;
    }
  },

  readJsonFile: async (envId, jsonPath) => {
    set({ loading: true, error: null });
    try {
      const result = await invoke<Record<string, any>>("read_json_file", {
        envId,
        jsonPath,
      });
      set({ loading: false });
      return result;
    } catch (error) {
      set({ error: String(error), loading: false });
      throw error;
    }
  },

  editJsonFile: async (envId, jsonPath, jsonContent) => {
    set({ loading: true, error: null });
    try {
      await invoke("edit_json_file", {
        envId,
        jsonPath,
        jsonContent,
      });
      set({ loading: false });
    } catch (error) {
      set({ error: String(error), loading: false });
      throw error;
    }
  },

  uploadFolderWithoutVersion: async (envId, folderName) => {
    set({ loading: true, error: null });
    try {
      // 选择文件夹
      const folderPath = await open({
        directory: true,
        multiple: false,
        title: "选择要上传的文件夹",
      });

      if (!folderPath) {
        throw new Error("未选择文件夹");
      }
      await invoke("upload_folder_without_version", {
        envId,
        folderName,
        localPathStr: folderPath,
      });
    } catch (error) {
      set({ error: String(error), loading: false });
      throw error;
    }
  },

  downloadFolder: async (envId, folderName) => {
    set({ loading: true, error: null });
    try {
      const selected = await open({
        directory: true,
        multiple: false,
        title: "请选择下载保存的文件夹",
      });
      if (!selected) {
        throw new Error("未选择文件夹");
      }
      await invoke("download_folder", {
        envId,
        folderName,
        localPathStr: selected,
      });
    } catch (error) {
      set({ error: String(error), loading: false });
      throw error;
    }
  },
}));
