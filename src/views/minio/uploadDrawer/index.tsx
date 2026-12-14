import { Alert, Button, Drawer, message, Select } from "antd";
import { AppConfig, EnvironmentConfig } from "@/types/config";
import { useState } from "react";
import { useDeployStore } from "@/store/deployStore";
import { useConfigStore } from "@/store/configStore";
import NexusAssetSelect from "@/components/Nexus/NexusAssetSelect";
import { isNexusConfigured } from "@/components/Nexus/NexusConfigForm";

interface Props {
  env: EnvironmentConfig;
  config?: AppConfig;
  pkgName?: string;
  onClose?: (success?: boolean) => void;
}

const UploadDrawer: React.FC<Props> = ({ env, config, pkgName, onClose }) => {
  const { uploadFolder, uploadZip } = useDeployStore();
  // 抽屉可能早于配置加载完成打开：以 configStore 中的最新配置兜底，
  // 避免已配置 Nexus 却误判为「未配置」。
  const storeConfig = useConfigStore((state) => state.config);
  const effectiveConfig = config ?? storeConfig ?? undefined;
  const [uploadInfo, setUploadInfo] = useState({
    envId: env?.id,
    packageName: pkgName || "",
    description: undefined,
  });
  const [uploading, setUploading] = useState(false);
  const [nexusOpen, setNexusOpen] = useState(false);

  const nexusConfigured = isNexusConfigured(effectiveConfig?.nexus);

  const handleOpenNexus = () => {
    if (!nexusConfigured) {
      message.warning("请先配置 Nexus（在环境列表页点击「Nexus 配置」）");
      return;
    }
    setNexusOpen(true);
  };

  const handleUploadFolder = async () => {
    try {
      if (!uploadInfo.packageName) {
        message.error("请选择功能包");
        return;
      }
      setUploading(true);
      const res = await uploadFolder(
        uploadInfo.envId,
        uploadInfo.packageName,
        undefined,
        uploadInfo.description || undefined
      );
      if (res) {
        message.success("上传成功");
        onClose?.(true);
      }
    } catch (error) {
      console.error(error);
      message.error(`上传失败, ${error as string}`);
    } finally {
      setUploading(false);
    }
  };

  const handleUploadZip = async () => {
    try {
      if (!uploadInfo.packageName) {
        message.error("请选择功能包");
        return;
      }
      setUploading(true);
      const res = await uploadZip(
        uploadInfo.envId,
        uploadInfo.packageName,
        undefined,
        uploadInfo.description || undefined
      );
      if (res) {
        message.success("上传成功");
        onClose?.(true);
      }
    } catch (error) {
      console.error(error);
      message.error(`上传失败, ${error as string}`);
    } finally {
      setUploading(false);
    }
  };

  return (
    <Drawer
      title={pkgName ? "升级功能包" : "上传功能包"}
      open
      onClose={() => onClose?.()}
    >
      <div className="w-full h-full">
        <div className="flex mb-5 align-baseline">
          <div className="w-20 text-right mr-4">目标环境:</div>
          <div className="flex-1">{env.name}</div>
        </div>
        <div className="flex mb-5 align-baseline">
          <div className="w-20 text-right mr-4">
            <span className="text-red-500">*</span>功能包:
          </div>
          <Select
            className="flex-1"
            value={uploadInfo.packageName}
            showSearch
            placeholder="可以通过包key或包名检索"
            disabled={!!pkgName}
            filterOption={(input, option) =>
              (option?.label as string)
                ?.toLowerCase()
                .includes(input.toLowerCase()) ||
              (option?.value as string)
                ?.toLowerCase()
                .includes(input.toLowerCase())
            }
            options={config?.pkgs?.map((item) => ({
              label: `${item.name_cn}(${item.name})`,
              value: item.name,
            }))}
            onChange={(value) =>
              setUploadInfo((prev) => ({
                ...prev,
                packageName: value,
              }))
            }
          />
        </div>
        <div className="pl-24 flex flex-col gap-3">
          <div className="flex gap-4">
            <Button
              loading={uploading}
              color="default"
              variant="solid"
              onClick={() => handleUploadFolder()}
            >
              上传文件夹
            </Button>
            <Button
              loading={uploading}
              color="default"
              variant="solid"
              onClick={() => handleUploadZip()}
            >
              上传ZIP包
            </Button>
          </div>
          <Button
            className="w-full"
            color="cyan"
            variant="solid"
            onClick={handleOpenNexus}
          >
            从 Nexus 选择版本
          </Button>
        </div>
        {!nexusConfigured && (
          <div className="pl-24 mt-4">
            <Alert
              type="warning"
              showIcon
              message="请先配置 Nexus 后，才能从 Nexus 选择版本部署"
            />
          </div>
        )}
        {nexusOpen && (
          <NexusAssetSelect
            open={nexusOpen}
            env={env}
            config={effectiveConfig}
            packageName={pkgName || uploadInfo.packageName}
            onClose={(success) => {
              setNexusOpen(false);
              if (success) {
                onClose?.(true);
              }
            }}
          />
        )}
      </div>
    </Drawer>
  );
};

export default UploadDrawer;
