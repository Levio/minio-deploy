import { Button, message, Modal, ModalProps, Table } from "antd";
import { EnvironmentConfig } from "@/types/config";
import { useDeployStore } from "@/store/deployStore";
import { useEffect, useState } from "react";
import { useConfigStore } from "@/store/configStore";
import { ColumnsType } from "antd/es/table";

interface Props extends ModalProps {
  env: EnvironmentConfig;
  onClose?: (success?: boolean) => void;
}

const CopyEnvModal: React.FC<Props> = ({ env, onClose }) => {
  const { copyEnvironment } = useDeployStore();
  const { config, loadConfig } = useConfigStore();
  const [loading, setLoading] = useState(false);
  const [copyLoading, setCopyLoading] = useState(false);
  const [envs, setEnvs] = useState<EnvironmentConfig[]>([]);

  const initEnvPkgVersions = async () => {
    try {
      setLoading(true);
      await loadConfig();
      const envs =
        Object.values(config?.environments || {})?.filter(
          (item) => env.id !== item.id
        ) || [];

      setEnvs(envs.filter((item) => item.id !== env.id));
    } catch (error) {
      console.error(error);
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    initEnvPkgVersions();
  }, []);
  const columns: ColumnsType<EnvironmentConfig> = [
    { title: "环境", dataIndex: "name", key: "name" },
    {
      title: "Minio",
      dataIndex: ["minio", "host"],
      key: "minio.host",
      render(_, record) {
        return `${record.minio.host}:${record.minio.port}`;
      },
    },
    { title: "描述", dataIndex: "description", key: "description" },
    {
      title: "操作",
      dataIndex: "operation",
      key: "operation",
      width: 100,
      render: (_, record) => (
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
    try {
      setCopyLoading(true);
      Modal.confirm({
        title: "警告",
        content: `确定要迁移${record.name}环境的所有功能包吗？建议先备份当前环境的快照，以免数据丢失。`,
        onOk: async () => {
          await copyEnvironment(record.id, env.id, undefined);
          message.success("迁移成功");
          onClose?.(true);
        },
      });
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
      </header>

      <Table
        dataSource={envs}
        columns={columns}
        loading={loading}
        style={{ height: 400 }}
        pagination={false}
        scroll={{ y: 400 }}
        rowKey="id"
      />
    </Modal>
  );
};

export default CopyEnvModal;
