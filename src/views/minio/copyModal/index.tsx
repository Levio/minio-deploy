import { Button, message, Modal, ModalProps, Table } from "antd";
import { EnvironmentConfig } from "@/types/config";
import { DeployVersion } from "@/types/deploy";
import { useDeployStore } from "@/store/deployStore";
import { useEffect, useState } from "react";
import { useConfigStore } from "@/store/configStore";

interface Props extends ModalProps {
  env: EnvironmentConfig;
  currentVersion: DeployVersion;
  onClose?: (success?: boolean) => void;
}

const CopyModal: React.FC<Props> = ({ env, currentVersion, onClose }) => {
  const { getEnvironmentVersions, copyEnvironment } = useDeployStore();
  const { config, loadConfig } = useConfigStore();
  const [loading, setLoading] = useState(false);
  const [copyLoading, setCopyLoading] = useState(false);
  const [envPkgVersions, setEnvPkgVersions] = useState<DeployVersion[]>([]);

  const initEnvPkgVersions = async () => {
    try {
      setLoading(true);
      await loadConfig();
      const envs =
        Object.values(config?.environments || {})?.filter(
          (item) => env.id !== item.id
        ) || [];
      const res = await Promise.allSettled(
        envs.map((item) => getEnvironmentVersions(item.id))
      );
      const data = res
        .map((item) => (item.status === "fulfilled" ? item.value : []))
        .flat();
      const otherEnvPkgVersions = data
        .map((item) => {
          const version =
            item.packages[(currentVersion.package_name || "") as any];
          return version
            ? {
                env_id: item.env_id,
                env_name: item.env_name,
                ...version,
              }
            : undefined;
        })
        .filter((item) => item !== undefined);
      setEnvPkgVersions(otherEnvPkgVersions);
    } catch (error) {
      console.error(error);
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    initEnvPkgVersions();
  }, []);
  const columns = [
    { title: "环境", dataIndex: "env_name", key: "env_name" },
    {
      title: "版本",
      dataIndex: "version",
      key: "version",
    },
    {
      title: "时间",
      dataIndex: "deploy_time",
      key: "deploy_time",
    },
    {
      title: "描述",
      dataIndex: "description",
      key: "description",
    },
    {
      title: "操作",
      dataIndex: "operation",
      key: "operation",
      width: 100,
      render: (_: string, record: DeployVersion) => (
        <Button
          color="default"
          variant="solid"
          size="small"
          loading={copyLoading}
          onClick={() => handleCopy(record)}
        >
          选择
        </Button>
      ),
    },
  ];

  const handleCopy = async (record: any) => {
    console.log(record);
    try {
      setCopyLoading(true);
      await copyEnvironment(record.env_id, env.id, [
        currentVersion.package_name,
      ]);
      message.success("迁移成功");
      onClose?.(true);
    } catch (error) {
      console.error(error);
      message.error(`迁移失败: ${error}`);
    } finally {
      setCopyLoading(false);
    }
  };

  return (
    <Modal
      open
      title="从其他环境迁移版本"
      onCancel={() => onClose?.()}
      footer={null}
      maskClosable={false}
      width={800}
    >
      <header className="w-full flex justify-between mb-4">
        <div>当前环境: {env.name}</div>
        <div>功能包: {currentVersion.package_name}</div>
        <div>当前版本: {currentVersion.version}</div>
      </header>

      <Table
        dataSource={envPkgVersions}
        columns={columns}
        loading={loading}
        style={{ height: 400 }}
        pagination={false}
        scroll={{ y: 400 }}
        rowKey="version"
      />
    </Modal>
  );
};

export default CopyModal;
