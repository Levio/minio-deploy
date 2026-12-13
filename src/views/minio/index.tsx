import { DeployAction, DeployVersion } from "@/types/deploy";
import { Button, Input, message, Modal, Table, Tag } from "antd";
import { useEffect, useRef, useState } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import { useDeployStore } from "@/store/deployStore";
import { PlusCircleOutlined } from "@ant-design/icons";
import { ColumnsType } from "antd/es/table";
import { DeployActionMap } from "@/constants/Deploy";
import { useConfigStore } from "@/store/configStore";
import UploadDrawer from "./uploadDrawer";
import RollbackModal from "./rollbackModal";
import CopyModal from "./copyModal";
import CopyEnvModal from "./copyEnvModal";

const MinioView = () => {
  const location = useLocation();
  const { env } = location.state;
  const navigate = useNavigate();
  const [packages, setPackages] = useState<DeployVersion[]>([]);
  const [searchValue, setSearchValue] = useState<string>("");
  const [filteredPackages, setFilteredPackages] = useState<DeployVersion[]>([]);
  const [currentVersion, setCurrentVersion] = useState<DeployVersion>();

  const {
    getEnvironmentVersions,
    uninstallPackage,
    downloadSnapshot,
    restoreEnvironment,
    downloadPackageZip,
  } = useDeployStore();
  const { config, loadConfig } = useConfigStore();
  const [open, setOpen] = useState(false);
  const [showRollbackModal, setShowRollbackModal] = useState(false);
  const [showCopyModal, setShowCopyModal] = useState(false);
  const [showCopyEnvModal, setShowCopyEnvModal] = useState(false);
  const [loading, setLoading] = useState(false);
  const [downloadSnapshotLoading, setDownloadSnapshotLoading] = useState(false);
  //   const [restoreEnvironmentLoading, setRestoreEnvironmentLoading] =
  useState(false);
  const tableRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    loadConfig();
  }, []);

  const getPackages = async () => {
    try {
      setLoading(true);
      const res = await getEnvironmentVersions(env.id);
      const pkgs = Object.values(res.packages);
      const newPackages =
        pkgs?.sort((a, b) => a.package_name.localeCompare(b.package_name)) ||
        [];
      setPackages(newPackages);
      setFilteredPackages(newPackages);
    } catch (error) {
      setPackages([]);
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (env?.id) {
      getPackages();
    }
  }, [env.id]);

  const columns: ColumnsType<DeployVersion> = [
    {
      title: "包名",
      dataIndex: "package_name",
      key: "name_cn",
      render(val) {
        return `${
          config?.pkgs?.find((pkg) => pkg.name === val)?.name_cn
        }(${val})`;
      },
    },
    {
      title: "版本",
      dataIndex: "version",
      key: "version",
    },
    {
      title: "类型",
      dataIndex: "action",
      width: 80,
      render(val) {
        const action = val as DeployAction;
        return (
          <Tag color={action === "Nexus" ? "green" : "blue"}>
            {DeployActionMap[action]}
          </Tag>
        );
      },
    },
    {
      title: "更新时间",
      width: 160,
      dataIndex: "deploy_time",
    },
    {
      title: "描述",
      dataIndex: "description",
      render(val) {
        return val || "-";
      },
    },
    {
      title: "更新人",
      width: 80,
      dataIndex: "deploy_user",
    },
    {
      title: "操作",
      dataIndex: "operation",
      width: 300,
      render(_, record) {
        return (
          <div className="flex gap-2">
            <Button
              type="link"
              size="small"
              onClick={() => {
                setCurrentVersion(record);
                setOpen(true);
              }}
            >
              升级
            </Button>
            <Button
              type="link"
              size="small"
              onClick={() => {
                setCurrentVersion(record);
                setShowRollbackModal(true);
              }}
            >
              回滚
            </Button>
            <Button
              type="link"
              size="small"
              onClick={() => {
                setCurrentVersion(record);
                setShowCopyModal(true);
              }}
            >
              迁移
            </Button>
            <Button
              type="link"
              size="small"
              onClick={async () => {
                await downloadPackageZip(
                  env.id,
                  record.package_name,
                  record.version
                );
                message.success("下载成功");
              }}
            >
              快照
            </Button>
            <Button
              type="text"
              size="small"
              danger
              onClick={() => handleDelete(record)}
            >
              卸载
            </Button>
          </div>
        );
      },
    },
  ];

  const handleDelete = async (record: DeployVersion) => {
    try {
      Modal.confirm({
        title: "警告",
        content: `确定要卸载${record.package_name}吗？`,
        onOk: async () => {
          await uninstallPackage(env.id, record.package_name);
          message.success("卸载成功");
          getPackages();
        },
      });
    } catch (error) {
      console.error(error);
    }
  };

  const handleUploadPackage = () => {
    setOpen(true);
  };

  const handleDownloadSnapshot = async () => {
    try {
      setDownloadSnapshotLoading(true);
      await downloadSnapshot(env.id);
      message.success("下载成功");
    } catch (error) {
      message.error("下载失败");
      console.error(error);
    } finally {
      setDownloadSnapshotLoading(false);
    }
  };
  const handleRestoreEnvironment = async () => {
    try {
      //   setRestoreEnvironmentLoading(true);
      setDownloadSnapshotLoading(true);
      await restoreEnvironment(env.id);
      message.success("还原成功");
      getPackages();
    } catch (error) {
      message.error("还原失败");
      console.error(error);
    } finally {
      //   setRestoreEnvironmentLoading(false);
      setDownloadSnapshotLoading(false);
    }
  };

  const handleSearch = () => {
    const newPackages = packages.filter(
      (pkg) =>
        pkg.package_name.includes(searchValue) ||
        config?.pkgs?.some((pkg) => pkg.name_cn.includes(searchValue))
    );
    console.log(newPackages);
    setFilteredPackages(newPackages);
  };

  return (
    <section className="w-full h-full flex flex-col gap-4 overflow-hidden">
      <header className="flex border-b border-gray-200 w-full h-10 px-4 justify-between items-center relative">
        <span>
          <span className="text-gray-500 text-sm">当前环境:</span>
          <strong className="ml-2 text-xl">{env.name}</strong>
        </span>
        <Button
          color="default"
          variant="solid"
          size="small"
          onClick={() => {
            navigate("/root/environments");
          }}
        >
          返回
        </Button>
      </header>
      <section className="px-4 flex gap-4">
        <Button
          size="small"
          color="cyan"
          variant="solid"
          onClick={handleDownloadSnapshot}
          loading={downloadSnapshotLoading}
        >
          下载环境快照
        </Button>
        <Button
          size="small"
          color="cyan"
          variant="solid"
          onClick={handleRestoreEnvironment}
          loading={downloadSnapshotLoading}
        >
          从环境快照还原
        </Button>
        <Button
          size="small"
          color="cyan"
          variant="solid"
          onClick={() => {
            setCurrentVersion(undefined);
            setShowCopyEnvModal(true);
          }}
          loading={downloadSnapshotLoading}
        >
          复制其他环境
        </Button>
        <div className="ml-auto flex gap-2 justify-end items-center">
          <Input
            placeholder="输入包名或包key搜索"
            value={searchValue}
            size="small"
            allowClear
            onPressEnter={handleSearch}
            onChange={(e) => setSearchValue(e.target.value)}
          />
          <Button
            color="default"
            variant="solid"
            size="small"
            onClick={handleSearch}
          >
            搜索
          </Button>
        </div>
      </section>
      <section className="flex-1 overflow-hidden" ref={tableRef}>
        <Table
          loading={loading}
          dataSource={filteredPackages}
          rowKey={"version"}
          columns={columns}
          pagination={false}
          scroll={{
            y: tableRef.current?.clientHeight
              ? tableRef.current?.clientHeight - 60
              : 600,
          }}
        />
      </section>
      <footer className="flex bg-sky-200 w-full h-10 px-4 items-center relative">
        <div className="absolute right-4 top-0 -translate-y-1/2 bg-sky-200 rounded-full p-2 text-green-700 cursor-pointer">
          <PlusCircleOutlined
            title="上传功能包"
            className="text-4xl hover:text-5xl transition-all duration-300"
            onClick={handleUploadPackage}
          />
        </div>
        <h1 className="text-sm font-bold text-gray-700">MinIO功能包</h1>
      </footer>
      {open && (
        <UploadDrawer
          env={env}
          config={config || undefined}
          pkgName={currentVersion?.package_name}
          onClose={(success) => {
            setOpen(false);
            setCurrentVersion(undefined);
            if (success) {
              getPackages();
            }
          }}
        />
      )}
      {showRollbackModal && (
        <RollbackModal
          env={env}
          currentVersion={currentVersion!}
          onClose={(success) => {
            setShowRollbackModal(false);
            setCurrentVersion(undefined);
            if (success) {
              getPackages();
            }
          }}
        />
      )}
      {showCopyModal && (
        <CopyModal
          env={env}
          currentVersion={currentVersion!}
          onClose={(success) => {
            setShowCopyModal(false);
            setCurrentVersion(undefined);
            if (success) {
              getPackages();
            }
          }}
        />
      )}
      {showCopyEnvModal && (
        <CopyEnvModal
          env={env}
          onClose={(success) => {
            setShowCopyEnvModal(false);
            if (success) {
              getPackages();
            }
          }}
        />
      )}
    </section>
  );
};

export default MinioView;
