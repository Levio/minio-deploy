import { create } from "zustand";
import { invoke } from "@tauri-apps/api/core";
import { listen, UnlistenFn } from "@tauri-apps/api/event";
import { relaunch } from "@tauri-apps/plugin-process";

export interface UpdateMetadata {
  version: string;
  currentVersion: string;
  date?: string;
  body?: string;
}

export type DownloadEvent =
  | { event: "started"; data: { contentLength?: number } }
  | { event: "progress"; data: { chunkLength: number } }
  | { event: "finished" };

export type UpdateStatus =
  | "idle" // 未检查
  | "checking" // 检查中
  | "available" // 有新版本
  | "up-to-date" // 已是最新
  | "downloading" // 下载中
  | "installing" // 安装中
  | "error";

interface UpdateStore {
  status: UpdateStatus;
  update: UpdateMetadata | null;
  currentVersion: string;
  error: string | null;
  downloaded: number;
  total: number;
  /** 是否已经弹过「下载完成，是否重启」的提示，避免重复弹窗 */
  promptShown: boolean;

  init: () => Promise<void>;
  checkForUpdates: (options?: { silent?: boolean }) => Promise<UpdateMetadata | null>;
  installUpdate: () => Promise<void>;
  relaunchApp: () => Promise<void>;
  reset: () => void;
}

let unlisten: UnlistenFn | undefined;
let initPromise: Promise<void> | undefined;

export const useUpdateStore = create<UpdateStore>((set, get) => ({
  status: "idle",
  update: null,
  currentVersion: "",
  error: null,
  downloaded: 0,
  total: 0,
  promptShown: false,

  /** 只初始化一次：读取当前版本、监听下载进度、启动时静默检查 */
  init: async () => {
    if (initPromise) return initPromise;
    initPromise = (async () => {
      try {
        const version = await invoke<string>("get_app_version");
        set({ currentVersion: version });
      } catch (e) {
        console.warn("获取应用版本失败", e);
      }

      unlisten = await listen<DownloadEvent>("update-download-event", (event) => {
        const payload = event.payload;
        if (payload.event === "started") {
          set({ downloaded: 0, total: payload.data.contentLength ?? 0 });
        } else if (payload.event === "progress") {
          set((s) => ({ downloaded: s.downloaded + payload.data.chunkLength }));
        } else if (payload.event === "finished") {
          set({ status: "installing" });
        }
      });

      // 启动后静默检查（失败不打扰用户）
      await get()
        .checkForUpdates({ silent: true })
        .catch(() => undefined);
    })();
    return initPromise;
  },

  checkForUpdates: async ({ silent = false } = {}) => {
    // 正在下载/安装时不再重复检查
    const busy = ["downloading", "installing"].includes(get().status);
    if (busy) return get().update;

    set({ status: "checking", error: null });
    try {
      const metadata = await invoke<UpdateMetadata | null>("check_update");
      if (metadata) {
        set({ status: "available", update: metadata, promptShown: false });
      } else {
        set({ status: "up-to-date", update: null });
      }

      // 静默检查发现新版本时，直接后台下载
      if (metadata && silent) {
        await get()
          .installUpdate()
          .catch(() => undefined);
      }
      return metadata;
    } catch (e) {
      const msg = String(e);
      // 静默模式下（如内网/离线）不暴露错误
      set({ status: silent ? "idle" : "error", error: silent ? null : msg });
      if (!silent) throw e;
      return null;
    }
  },

  installUpdate: async () => {
    if (!get().update) return;
    set({ status: "downloading", error: null, downloaded: 0, total: 0 });
    try {
      await invoke("install_update");
      // 成功后弹「重启生效」，由 UI 层根据 status=installing 触发
    } catch (e) {
      set({ status: "error", error: String(e) });
      throw e;
    }
  },

  relaunchApp: async () => {
    await relaunch();
  },

  reset: () =>
    set({
      status: "idle",
      update: null,
      error: null,
      downloaded: 0,
      total: 0,
      promptShown: false,
    }),
}));

/** 组件卸载时清理（一般不需要，仅测试用） */
export const disposeUpdateListener = () => {
  unlisten?.();
  unlisten = undefined;
};
