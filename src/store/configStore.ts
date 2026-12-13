import { create } from "zustand";

import { AppConfig, EnvironmentConfig, NexusConfig } from "../types/config";
import { invoke } from "@tauri-apps/api/core";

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
}));
