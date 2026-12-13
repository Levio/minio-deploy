import EnvironmentForm from "@/components/Environment/EnvironmentForm";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { useEffect, useState } from "react";
import type { EnvironmentConfig } from "@/types/config";

const EnvironmentConfig = () => {
  const [initialValues, setInitialValues] = useState<
    EnvironmentConfig | undefined
  >();
  const currentWindow = getCurrentWebviewWindow();
  useEffect(() => {
    console.log("开始监听 initialValues 事件");

    listen<EnvironmentConfig>("initialValues", (event) => {
      console.log("收到事件:", event.event, event.payload);
      setInitialValues(event.payload);
    });
  }, []);

  const onSuccess = async () => {
    await currentWindow.close();
  };

  return (
    <section className="w-full h-full p-6">
      <EnvironmentForm
        key={initialValues?.id || "1"}
        initialValues={initialValues}
        onSuccess={onSuccess}
      />
    </section>
  );
};

export default EnvironmentConfig;
