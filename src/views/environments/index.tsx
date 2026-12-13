import { useEffect, useState } from "react";
import { useConfigStore } from "../../store/configStore";
import "./index.css";

import { Button, Empty, Modal, Skeleton, Tag } from "antd";
import { PlusCircleOutlined } from "@ant-design/icons";
import EnvironmentView from "@/components/Environment/EnvironmentView";
import NexusConfigForm, {
  isNexusConfigured,
} from "@/components/Nexus/NexusConfigForm";
import { openEnvConfigWindow } from "@/utils/environment/window";
import { listen, UnlistenFn } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import PkgManager from "./pkgManager";
import UpdateChecker from "@/components/Update/UpdateChecker";

const Environments = () => {
  const { config, loadConfig, loading } = useConfigStore();
  const [pkgManagerOpen, setPkgManagerOpen] = useState(false);
  const [nexusConfigOpen, setNexusConfigOpen] = useState(false);
  useEffect(() => {
    loadConfig();
    let unListen: UnlistenFn;
    listen("refresh_env_list", () => {
      loadConfig();
      console.log(123);
    }).then((res) => {
      unListen = res;
    });
    return () => {
      unListen?.();
    };
  }, []);
  const environmentList = Object.values(config?.environments || {}) || [];
  const handleAddEnvironment = () => {
    openEnvConfigWindow();
  };
  return (
    <section className="flex flex-col gap-4 w-full h-full overflow-hidden">
      <header className=" p-4 mb-0 pb-0 flex items-center gap-2">
        <Button
          color="cyan"
          variant="solid"
          onClick={() => setPkgManagerOpen(true)}
        >
          配置功能包列表
        </Button>
        <Button
          color="cyan"
          variant="solid"
          onClick={() => setNexusConfigOpen(true)}
        >
          Nexus 配置
        </Button>
        <Tag color={isNexusConfigured(config?.nexus) ? "green" : "default"}>
          {isNexusConfigured(config?.nexus) ? "Nexus 已配置" : "Nexus 未配置"}
        </Tag>
      </header>
      <section className="env-body flex-1 w-full h-full flex flex-wrap items-start content-start justify-between gap-4 overflow-auto p-4 pt-0">
        {loading ? (
          <>
            <Skeleton.Node active style={{ width: "30vw" }} />
            <Skeleton.Node active style={{ width: "30vw" }} />
            <Skeleton.Node active style={{ width: "30vw" }} />
          </>
        ) : environmentList.length > 0 ? (
          environmentList
            ?.sort((a, b) => a.name.localeCompare(b.name))
            ?.map((environment) => (
              <div className="w-[48%]">
                <EnvironmentView
                  key={environment.id}
                  env={environment}
                ></EnvironmentView>
              </div>
            ))
        ) : (
          <div className="w-full h-full flex justify-center items-center">
            <Empty />
          </div>
        )}
      </section>
      <footer className="flex bg-sky-200 w-full h-10 px-4 items-center relative">
        <div className="absolute right-4 top-0 -translate-y-1/2 bg-sky-200 rounded-full p-2 text-green-700 cursor-pointer">
          <PlusCircleOutlined
            className="text-4xl hover:text-5xl transition-all duration-300"
            onClick={handleAddEnvironment}
          />
        </div>
        <h1 className="text-sm font-bold text-gray-700">MinIO环境</h1>
        <Button
          type="link"
          size="small"
          style={{ marginLeft: 24 }}
          onClick={async () => {
            await openUrl(
              "https://pingcode.aseit.cn/wiki/spaces/QDJS/pages/Ny6zk-hI"
            );
          }}
        >
          操作指南
        </Button>
        <UpdateChecker className="ml-auto mr-16" />
      </footer>
      {pkgManagerOpen && (
        <PkgManager onClose={() => setPkgManagerOpen(false)} />
      )}
      <Modal
        open={nexusConfigOpen}
        title="Nexus 配置"
        footer={null}
        width={620}
        destroyOnHidden
        onCancel={() => setNexusConfigOpen(false)}
      >
        <NexusConfigForm
          initialValues={config?.nexus}
          onCancel={() => setNexusConfigOpen(false)}
          onSuccess={() => setNexusConfigOpen(false)}
        />
      </Modal>
    </section>
  );
};

export default Environments;
