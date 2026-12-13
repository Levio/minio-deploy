import { EnvironmentConfig } from "@/types/config";
import { generateRandomColor } from "@/utils/color";

import {
  CloudUploadOutlined,
  DeleteOutlined,
  EditOutlined,
  SettingOutlined,
} from "@ant-design/icons";
import { Card, Modal } from "antd";
import { openEnvConfigWindow } from "@/utils/environment/window";
import { useConfigStore } from "@/store/configStore";
import { useNavigate } from "react-router-dom";

interface Props {
  env: EnvironmentConfig;
}

const EnvironmentView: React.FC<Props> = ({ env }) => {
  const { deleteEnvironment } = useConfigStore();
  const navigate = useNavigate();
  const handleEditEnvironment = () => {
    openEnvConfigWindow(env);
  };

  const handleDeleteEnvironment = () => {
    Modal.confirm({
      title: "删除环境",
      content: `确定要删除环境${env.name}吗？`,
      onOk: async () => {
        await deleteEnvironment(env.id);
      },
    });
  };

  const handleEnvironmentDeploy = () => {
    navigate("/root/minio", { state: { env: env } });
  };

  const handleEnvironmentConfig = () => {
    navigate("/root/minio/config", { state: { env: env } });
  };

  const actions = [
    <DeleteOutlined
      key="delete"
      style={{ color: "#ff4d4f" }}
      title="删除"
      onClick={() => handleDeleteEnvironment()}
    />,
    <SettingOutlined
      key="setting"
      title="编辑环境"
      onClick={() => handleEditEnvironment()}
    />,
    <EditOutlined
      key="edit"
      title="修改前端界面配置"
      onClick={() => handleEnvironmentConfig()}
    />,
    <CloudUploadOutlined
      key="upload"
      title="部署功能包"
      onClick={() => handleEnvironmentDeploy()}
    />,
  ];

  return (
    <Card actions={actions}>
      <Card.Meta
        avatar={
          <div
            className="w-3 h-3 rounded-full"
            style={{ backgroundColor: generateRandomColor() }}
          />
        }
        title={env.name}
        description={
          <>
            <div className="flex overflow-hidden mb-1">
              <div className="w-10 text-right mr-2 ">MinIO:</div>
              <div className="text-gray-700">
                {env.minio.host}:{env.minio.port}
              </div>
            </div>
            <div className="flex overflow-hidden mb-1">
              <div className="w-10 text-right mr-2">目录:</div>
              <div className="flex-1 overflow-hidden text-gray-700">
                {env.minio.prefix ? (
                  <span>
                    {env.minio.bucket || "static"}/
                    <strong>{env.minio.prefix}</strong>
                  </span>
                ) : (
                  <span className="text-gray-400">
                    {env.minio.bucket || "static"}/ (根目录)
                  </span>
                )}
              </div>
            </div>
            <div className="flex overflow-hidden">
              <div className="w-10 text-right mr-2">简介:</div>
              <div className="flex-1 overflow-hidden line-clamp-2 ">
                {env.description || "暂无简介"}
              </div>
            </div>
          </>
        }
      />
    </Card>
  );
};

export default EnvironmentView;
