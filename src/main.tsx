import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { ConfigProvider } from "antd";
import zh_CN from "antd/es/locale/zh_CN";
import dayjs from "dayjs";
import "dayjs/locale/zh-cn";
import { useUpdateStore } from "./store/updateStore";

dayjs.locale("zh-cn");

// 应用一启动就静默检查更新（失败不打扰用户），
// 不依赖用户先进入环境列表页，否则「启动后自动检查」就失效了
useUpdateStore.getState().init().catch(() => undefined);

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <ConfigProvider locale={zh_CN}>
      <App />
    </ConfigProvider>
  </React.StrictMode>
);
