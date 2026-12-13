import { Button, DatePicker, message, Modal, ModalProps, Table } from "antd";
import { EnvironmentConfig } from "@/types/config";
import { DeployVersion } from "@/types/deploy";
import { useDeployStore } from "@/store/deployStore";
import { useEffect, useState } from "react";
import dayjs, { Dayjs } from "dayjs";

interface Props extends ModalProps {
  env: EnvironmentConfig;
  currentVersion: DeployVersion;
  onClose?: (success?: boolean) => void;
}

const RollbackModal: React.FC<Props> = ({ env, currentVersion, onClose }) => {
  const { getDeployHistory, rollbackVersion } = useDeployStore();
  const [timestamp, setTimestamp] = useState<Dayjs>();
  const [loading, setLoading] = useState(false);
  const [historyRecords, setHistoryRecords] = useState<DeployVersion[]>([]);
  const [rollbackLoading, setRollbackLoading] = useState(false);

  const columns = [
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
      dataIndex: "version",
      key: "operation",
      width: 100,
      render: (value: string) =>
        value === currentVersion.version ? (
          "当前版本"
        ) : (
          <Button
            color="default"
            variant="solid"
            size="small"
            loading={rollbackLoading}
            onClick={() => handleRollback(value)}
          >
            回滚
          </Button>
        ),
    },
  ];

  const handleRollback = async (version: string) => {
    console.log(version);
    try {
      setRollbackLoading(true);
      await rollbackVersion(env.id, currentVersion.package_name, version);
      message.success("回滚成功");
      onClose?.(true);
    } catch (error) {
      console.error(error);
      message.error(`回滚失败: ${error}`);
    } finally {
      setRollbackLoading(false);
    }
  };

  const handleSearch = async () => {
    try {
      setLoading(true);
      const timestampStr = timestamp
        ? timestamp.format("YYYYMM")
        : dayjs().format("YYYYMM");
      const res = await getDeployHistory(
        env.id,
        timestampStr,
        currentVersion.package_name
      );
      setHistoryRecords(res);
    } catch (error) {
      setHistoryRecords([]);
    } finally {
      setLoading(false);
    }
  };
  useEffect(() => {
    handleSearch();
  }, []);
  return (
    <Modal
      open
      title="回滚版本"
      onCancel={() => onClose?.()}
      footer={null}
      maskClosable={false}
      centered
      width={800}
    >
      <header className="w-full flex justify-between mb-4">
        <div>当前环境: {env.name}</div>
        <div>功能包: {currentVersion.package_name}</div>
        <div>当前版本: {currentVersion.version}</div>
      </header>
      <div className="flex w-full mb-4">
        <DatePicker
          picker="month"
          value={timestamp || dayjs()}
          style={{ width: 200, marginRight: 16 }}
          onChange={(value) => setTimestamp(value)}
        />
        <Button color="default" variant="solid" onClick={handleSearch}>
          检索
        </Button>
      </div>
      <Table
        dataSource={historyRecords}
        columns={columns}
        loading={loading}
        style={{ height: 500 }}
        pagination={{ pageSize: 7 }}
        scroll={{ y: 400 }}
        rowKey="version"
      />
    </Modal>
  );
};

export default RollbackModal;
