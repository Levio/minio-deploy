import { useEffect, useRef, useState, type ChangeEvent } from "react";
import { useConfigStore } from "../../store/configStore";
import "./index.css";

import { Button, Checkbox, Empty, Modal, Skeleton, Tag, message } from "antd";
import { PlusCircleOutlined } from "@ant-design/icons";
import EnvironmentView from "@/components/Environment/EnvironmentView";
import ImportEnvironmentModal from "@/components/Environment/ImportEnvironmentModal";
import type { ImportPreview } from "@/types/config";
import NexusConfigForm, {
  isNexusConfigured,
} from "@/components/Nexus/NexusConfigForm";
import { openEnvConfigWindow } from "@/utils/environment/window";
import { listen, UnlistenFn } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import PkgManager from "./pkgManager";
import UpdateChecker from "@/components/Update/UpdateChecker";

const Environments = () => {
  const {
    config,
    loadConfig,
    loading,
    exportEnvironmentsToFile,
    previewImportConfig,
    applyImportConfig,
  } = useConfigStore();
  const [pkgManagerOpen, setPkgManagerOpen] = useState(false);
  const [nexusConfigOpen, setNexusConfigOpen] = useState(false);
  // 导出环境：多选面板状态
  const [exportOpen, setExportOpen] = useState(false);
  const [exporting, setExporting] = useState(false);
  const [selectedEnvIds, setSelectedEnvIds] = useState<string[]>([]);
  // 导入环境：文件选择 + 预览/冲突覆盖弹窗
  const importInputRef = useRef<HTMLInputElement>(null);
  const [importOpen, setImportOpen] = useState(false);
  const [importing, setImporting] = useState(false);
  const [importJson, setImportJson] = useState("");
  const [importFileName, setImportFileName] = useState<string>();
  const [importPreview, setImportPreview] = useState<ImportPreview | null>(null);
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
  const allSelected =
    environmentList.length > 0 &&
    selectedEnvIds.length === environmentList.length;
  const toggleEnvSelected = (envId: string, checked: boolean) => {
    setSelectedEnvIds((prev) =>
      checked
        ? prev.includes(envId)
          ? prev
          : [...prev, envId]
        : prev.filter((id) => id !== envId)
    );
  };
  const openExportDialog = () => {
    // 每次打开都从空选择开始，避免上次勾选残留
    setSelectedEnvIds([]);
    setExportOpen(true);
  };
  const handleExportEnvironments = async () => {
    if (selectedEnvIds.length === 0) {
      message.warning("请至少选择一个环境");
      return;
    }
    setExporting(true);
    try {
      const filePath = await exportEnvironmentsToFile(selectedEnvIds);
      if (filePath) {
        message.success(`已导出 ${selectedEnvIds.length} 个环境`);
        setExportOpen(false);
        setSelectedEnvIds([]);
      }
      // filePath 为 null 表示用户取消了保存对话框
    } catch (error) {
      message.error(`导出失败：${String(error)}`);
    } finally {
      setExporting(false);
    }
  };
  const openImportDialog = () => {
    // 导入进行中再次点击不重复打开文件选择器，避免并发预览/导入
    if (importing) {
      return;
    }
    // 用隐藏的文件选择框打开系统文件选择器，选中后读取 JSON 文本再请求后端预览
    importInputRef.current?.click();
  };
  const handleImportFileChange = async (
    event: ChangeEvent<HTMLInputElement>
  ) => {
    const file = event.target.files?.[0];
    // 允许再次选择同一个文件
    event.target.value = "";
    if (!file) {
      return;
    }

    setImporting(true);
    try {
      const jsonStr = await file.text();
      // 先预览：解析/校验/冲突检测，不直接写配置
      const preview = await previewImportConfig(jsonStr);
      setImportJson(jsonStr);
      setImportFileName(file.name);
      setImportPreview(preview);
      // 冲突项默认不勾选覆盖
      setImportOpen(true);
    } catch (error) {
      // 解析失败时清掉上一次的预览，避免旧预览被误确认导入
      setImportOpen(false);
      setImportJson("");
      setImportPreview(null);
      setImportFileName(undefined);
      message.error(`解析配置失败：${String(error)}`);
    } finally {
      setImporting(false);
    }
  };
  const handleConfirmImport = async (overwriteConflictKeys: string[]) => {
    if (!importJson) {
      message.error("请先选择要导入的配置文件");
      return;
    }

    setImporting(true);
    try {
      // store 内导入成功后会重新加载配置，环境列表随之刷新
      const result = await applyImportConfig(importJson, overwriteConflictKeys);
      message.success(
        `导入完成：新增 ${result.added} 个，覆盖 ${result.overwritten} 个，跳过 ${result.skipped} 个`
      );
      setImportOpen(false);
      setImportPreview(null);
      setImportJson("");
      setImportFileName(undefined);
    } catch (error) {
      message.error(`导入失败：${String(error)}`);
    } finally {
      setImporting(false);
    }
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
        <Button color="cyan" variant="solid" onClick={openExportDialog}>
          导出环境
        </Button>
        <Button
          color="cyan"
          variant="solid"
          loading={importing}
          onClick={openImportDialog}
        >
          导入环境
        </Button>
        <input
          ref={importInputRef}
          type="file"
          accept=".json,application/json"
          className="hidden"
          onChange={handleImportFileChange}
        />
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
      <Modal
        open={exportOpen}
        title="导出环境"
        width={560}
        okText={
          selectedEnvIds.length > 0
            ? `导出（${selectedEnvIds.length}）`
            : "导出"
        }
        okButtonProps={{ disabled: selectedEnvIds.length === 0 }}
        confirmLoading={exporting}
        onOk={handleExportEnvironments}
        onCancel={() => setExportOpen(false)}
        destroyOnHidden
      >
        <div className="flex flex-col gap-3">
          <div className="text-xs text-gray-500">
            已选 {selectedEnvIds.length} / 共 {environmentList.length} 个环境
          </div>
          <Checkbox
            checked={allSelected}
            indeterminate={selectedEnvIds.length > 0 && !allSelected}
            onChange={(e) =>
              setSelectedEnvIds(
                e.target.checked ? environmentList.map((env) => env.id) : []
              )
            }
          >
            全选（{environmentList.length} 个环境）
          </Checkbox>
          {environmentList.length === 0 ? (
            <Empty description="暂无可导出的环境" />
          ) : (
            <div className="flex flex-col gap-1 max-h-[50vh] overflow-auto">
              {environmentList.map((environment) => (
                <Checkbox
                  key={environment.id}
                  checked={selectedEnvIds.includes(environment.id)}
                  onChange={(e) =>
                    toggleEnvSelected(environment.id, e.target.checked)
                  }
                >
                  {environment.name}
                  <span className="text-gray-400 ml-2">
                    {environment.minio.host}:{environment.minio.port}
                  </span>
                </Checkbox>
              ))}
            </div>
          )}
          <div className="text-xs text-orange-500">
            导出文件包含所选环境的 MinIO 完整配置（含 secret_key 明文），仅用于迁移/备份，请妥善保管。
          </div>
        </div>
      </Modal>
      <ImportEnvironmentModal
        open={importOpen}
        preview={importPreview}
        fileName={importFileName}
        confirming={importing}
        onCancel={() => setImportOpen(false)}
        onConfirm={handleConfirmImport}
      />
    </section>
  );
};

export default Environments;
