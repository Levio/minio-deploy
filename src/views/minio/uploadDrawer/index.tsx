import { Button, Drawer, message, Select } from "antd";
import { AppConfig, EnvironmentConfig } from "@/types/config";
import { useState } from "react";
import { useDeployStore } from "@/store/deployStore";

interface Props {
  env: EnvironmentConfig;
  config?: AppConfig;
  pkgName?: string;
  onClose?: (success?: boolean) => void;
}

const UploadDrawer: React.FC<Props> = ({ env, config, pkgName, onClose }) => {
  const { uploadFolder, uploadZip } = useDeployStore();
  const [uploadInfo, setUploadInfo] = useState({
    envId: env?.id,
    packageName: pkgName || "",
    description: undefined,
  });
  const [uploading, setUploading] = useState(false);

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
        <div className="flex justify-baseline pl-24">
          <Button
            className="mr-4"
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
      </div>
    </Drawer>
  );
};

export default UploadDrawer;
