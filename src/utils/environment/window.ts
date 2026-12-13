import {
  WebviewWindow,
  getAllWebviewWindows,
} from "@tauri-apps/api/webviewWindow";
import { emitTo } from "@tauri-apps/api/event";
import { EnvironmentConfig } from "@/types/config";

/**
 * 打开环境配置窗口（新增 / 编辑）
 * @param envId 可选的环境 ID，用于编辑
 */
export async function openEnvConfigWindow(env?: EnvironmentConfig) {
  // 如果窗口已存在，则聚焦
  const windows = await getAllWebviewWindows();
  const existing = windows.find((w) => w.label === "env_config");

  const sendMsg = () => {
    if (env?.id) {
      // 延迟发送事件，确保窗口完全加载
      setTimeout(() => {
        emitTo("env_config", "initialValues", env);
      }, 500);
    }
  };

  if (existing) {
    await existing.setFocus();
    sendMsg();
    return existing;
  }

  const win = new WebviewWindow("env_config", {
    title: "MinIO环境配置",
    url: "#/root/environments/config",
    width: 600,
    height: 640,
    // 表单内容约需 620px 可视高度，扣掉标题栏/边框后这里限制最小窗口高度，
    // 防止把窗口拖小后表单按钮被裁掉
    minWidth: 560,
    minHeight: 640,
    resizable: true,
    center: true,
  });

  win.once("tauri://destroyed", () => {
    emitTo("main", "refresh_env_list");
  });

  win.once("tauri://created", () => {
    sendMsg();
  });

  win.once("tauri://error", (e) => {
    console.error("窗口创建失败", e);
  });

  return win;
}
