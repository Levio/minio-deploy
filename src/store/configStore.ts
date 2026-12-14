import { create } from "zustand";

import {
  AppConfig,
  EnvironmentConfig,
  ImportPreview,
  ImportResult,
  NexusConfig,
} from "../types/config";
import { invoke } from "@tauri-apps/api/core";
import { save } from "@tauri-apps/plugin-dialog";

interface ConfigStore {
  config: AppConfig | null;
  loading: boolean;
  error: string | null;

  testMinioConnection: (env: EnvironmentConfig) => Promise<boolean>;
  testMinioPrefix: (env: EnvironmentConfig, prefix: string) => Promise<string>;
  /** 测试 Nexus 连接（/service/rest/v1/status），成功/失败均返回可读信息 */
  testNexusConnection: (nexus: NexusConfig) => Promise<string>;
  /** 保存 Nexus 配置（密码由后端 ConfigService AES-GCM 加密落盘） */
  saveNexusConfig: (nexus: NexusConfig) => Promise<void>;
  loadConfig: () => Promise<void>;
  saveConfig: (config: AppConfig) => Promise<void>;
  addEnvironment: (env: EnvironmentConfig) => Promise<void>;
  updateEnvironment: (env: EnvironmentConfig) => Promise<void>;
  deleteEnvironment: (envId: string) => Promise<void>;
  exportConfig: (envId?: string) => Promise<string>;
  importConfig: (jsonStr: string) => Promise<void>;
  /**
   * 导出选中的环境为带格式标识的 .json 文件。
   * 路径由系统保存对话框选择；用户取消时返回 null。
   */
  exportEnvironmentsToFile: (envIds: string[]) => Promise<string | null>;
  /**
   * 预览导入：解析 JSON、校验环境、检测 host+port 冲突，不写配置。
   * 解析失败/格式不符时后端返回含「配置」或「格式」的 Err。
   */
  previewImportConfig: (jsonStr: string) => Promise<ImportPreview>;
  /**
   * 应用导入：overwriteConflicts 为用户勾选覆盖的冲突项（现有环境 id）。
   * 完成后重新加载配置刷新环境列表。
   */
  applyImportConfig: (
    jsonStr: string,
    overwriteConflicts: string[]
  ) => Promise<ImportResult>;
}

export const useConfigStore = create<ConfigStore>((set, get) => ({
  config: null,
  loading: false,
  error: null,

  testMinioConnection: async (env: EnvironmentConfig) => {
    try {
      const pass: boolean = await invoke("test_minio_connection", { env });
      return pass;
    } catch (error) {
      set({ error: String(error) });
      return false;
    }
  },
  // 测试目录前缀（目录不存在会在桶中新建），返回规范化后的前缀
  testMinioPrefix: async (env: EnvironmentConfig, prefix: string) => {
    try {
      return await invoke<string>("test_minio_prefix", { env, prefix });
    } catch (error) {
      set({ error: String(error) });
      throw error;
    }
  },
  testNexusConnection: async (nexus: NexusConfig) => {
    try {
      return await invoke<string>("test_nexus_connection", { nexus });
    } catch (error) {
      set({ error: String(error) });
      throw error;
    }
  },
  saveNexusConfig: async (nexus: NexusConfig) => {
    set({ loading: true, error: null });
    try {
      let config = get().config;
      if (!config) {
        config = await invoke<AppConfig>("get_config");
      }
      const nextConfig: AppConfig = { ...config, nexus };
      await invoke("save_config", { config: nextConfig });
      set({ config: nextConfig, loading: false });
    } catch (error) {
      set({ error: String(error), loading: false });
      throw error;
    }
  },
  loadConfig: async () => {
    set({ loading: true, error: null });
    try {
      const config = await invoke<AppConfig>("get_config");
      set({ config, loading: false });
    } catch (error) {
      set({ error: String(error), loading: false });
      throw error;
    }
  },

  saveConfig: async (config: AppConfig) => {
    set({ loading: true, error: null });
    try {
      await invoke("save_config", { config });
      set({ config, loading: false });
    } catch (error) {
      set({ error: String(error), loading: false });
      throw error;
    }
  },

  addEnvironment: async (env: EnvironmentConfig) => {
    set({ loading: true, error: null });
    try {
      await invoke("add_environment", { env });
      await get().loadConfig();
    } catch (error) {
      set({ error: String(error), loading: false });
      throw error;
    }
  },

  updateEnvironment: async (env: EnvironmentConfig) => {
    set({ loading: true, error: null });
    try {
      await invoke("update_environment", { env });
      await get().loadConfig();
    } catch (error) {
      set({ error: String(error), loading: false });
      throw error;
    }
  },

  deleteEnvironment: async (envId: string) => {
    set({ loading: true, error: null });
    try {
      await invoke("delete_environment", { envId });
      await get().loadConfig();
    } catch (error) {
      set({ error: String(error), loading: false });
      throw error;
    }
  },

  exportConfig: async (envId?: string) => {
    try {
      return await invoke<string>("export_config", { envId });
    } catch (error) {
      set({ error: String(error) });
      throw error;
    }
  },

  importConfig: async (jsonStr: string) => {
    set({ loading: true, error: null });
    try {
      await invoke("import_config", { jsonStr });
      await get().loadConfig();
    } catch (error) {
      set({ error: String(error), loading: false });
      throw error;
    }
  },

  exportEnvironmentsToFile: async (envIds: string[]) => {
    if (envIds.length === 0) {
      throw new Error("请至少选择一个环境进行导出");
    }

    let filePath: string | null;
    try {
      // 系统保存对话框：由用户选择导出文件路径
      filePath = await save({
        title: "导出环境配置",
        defaultPath: `environments-export-${new Date()
          .toISOString()
          .slice(0, 19)
          .replace(/[:T]/g, "-")}.json`,
        filters: [{ name: "JSON 配置文件", extensions: ["json"] }],
      });
    } catch (error) {
      // 保存对话框不可用/权限异常时，落 store error 并抛给页面提示
      set({ error: String(error) });
      throw error;
    }
    if (!filePath) {
      // 用户取消保存，不视为错误
      return null;
    }

    try {
      await invoke("export_environments_to_file", { envIds, filePath });
      return filePath;
    } catch (error) {
      set({ error: String(error) });
      throw error;
    }
  },

  previewImportConfig: async (jsonStr: string) => {
    try {
      return await invoke<ImportPreview>("preview_import_config", { jsonStr });
    } catch (error) {
      set({ error: String(error) });
      throw error;
    }
  },

  applyImportConfig: async (jsonStr: string, overwriteConflicts: string[]) => {
    set({ loading: true, error: null });
    try {
      const result = await invoke<ImportResult>("apply_import_config", {
        jsonStr,
        overwriteConflicts,
      });
      // 导入成功后重新加载配置，刷新环境列表
      await get().loadConfig();
      set({ loading: false });
      return result;
    } catch (error) {
      set({ error: String(error), loading: false });
      throw error;
    }
  },
}));
