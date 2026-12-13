import { Button, Form, Input, message, Radio, Switch } from "antd";
import { useEffect, useState } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import { useDeployStore } from "@/store/deployStore";
import { UploadOutlined } from "@ant-design/icons";
import "./index.css";

const MinioConfigView = () => {
  const location = useLocation();
  const { env } = location.state;
  const navigate = useNavigate();

  const {
    readJsonFile,
    editJsonFile,
    uploadFile,
    downloadFolder,
    uploadFolderWithoutVersion,
  } = useDeployStore();
  const [loading, setLoading] = useState(false);
  const [logoLoading, setLogoLoading] = useState(false);
  const [modelLoading, setModelLoading] = useState(false);
  const [configObj, setConfigObj] = useState<Record<string, any>>({});
  const [form] = Form.useForm();

  const getConfigJson = async () => {
    try {
      if (env?.id) {
        setLoading(true);
        const jsonContent = await readJsonFile(env.id, "/config/config.json");
        setConfigObj(jsonContent);
        setLoading(false);
      }
    } catch (error) {
      console.error(error);
      setLoading(false);
      message.error(`error: ${error}`);
    }
  };

  useEffect(() => {
    getConfigJson();
  }, [env.id]);

  const handleUploadLogo = async () => {
    try {
      setLogoLoading(true);
      await uploadFile(env.id, "static", "/config/image/logo.png");
      message.success("上传成功");
    } catch (error) {
      console.error(error);
      message.error(`error: ${error}`);
    } finally {
      setLogoLoading(false);
    }
  };

  const handleUploadModel = async () => {
    try {
      setModelLoading(true);
      await uploadFile(env.id, "static", "/config/model/data.glb");
      message.success("上传成功");
    } catch (error) {
      console.error(error);
      message.error(`error: ${error}`);
    } finally {
      setModelLoading(false);
    }
  };

  const handleSaveConfig = async () => {
    try {
      setLoading(true);
      const values: Record<string, any> = await form?.validateFields();
      const next: Record<string, any> = {
        ...configObj,
        logo: "../../web/config/image/logo.png",
        modelPath: "../../web/config/model/data.glb",
      };
      Object.entries(values).forEach(([key, value]) => {
        if (value != null) {
          next[key] = value;
        }
      });

      await editJsonFile(env.id, "/config/config.json", next);
      await getConfigJson();
      message.success("保存成功");
    } catch (error) {
      console.error(error);
      message.error(`error: ${error}`);
    } finally {
      setLoading(false);
    }
  };

  const handleDownloadConfig = async () => {
    try {
      setLoading(true);
      await downloadFolder(env.id, "config");
      message.success("下载成功");
    } catch (error) {
      console.error(error);
      message.error(`error: ${error}`);
    } finally {
      setLoading(false);
    }
  };

  const handleUploadConfig = async () => {
    try {
      setLoading(true);
      await uploadFolderWithoutVersion(env.id, "config");
      message.success("上传成功");
    } catch (error) {
      console.error(error);
      message.error(`error: ${error}`);
    } finally {
      setLoading(false);
    }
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
          onClick={handleDownloadConfig}
          loading={loading}
        >
          下载全量配置到本地
        </Button>
        <Button
          size="small"
          color="cyan"
          variant="solid"
          onClick={handleUploadConfig}
          loading={loading}
        >
          上传全量配置到环境
        </Button>
      </section>
      <section className="flex-1 overflow-hidden flex p-4 gap-4">
        <section className="flex-1 flex flex-col gap-4 overflow-hidden">
          <section
            key={loading ? "loading" : "loaded"}
            className="flex-1 overflow-auto"
          >
            <Form initialValues={configObj} labelCol={{ span: 5 }} form={form}>
              <Form.Item label="系统名称" name="systemName">
                <Input placeholder="请输入系统名称" />
              </Form.Item>
              <Form.Item label="是否需要验证码" name="vcode">
                <Switch />
              </Form.Item>
              <Form.Item label="是否是单站模式" name="singleStation">
                <Switch />
              </Form.Item>
              <Form.Item label="表格默认大小" name="tableSize">
                <Radio.Group
                  options={[
                    { label: "小", value: "small" },
                    { label: "中", value: "default" },
                    { label: "大", value: "large" },
                  ]}
                />
              </Form.Item>
              <Form.Item label="部署资源前缀" name="stationViewCode">
                <Input placeholder="部署资源前缀, 如油水现场/qingnan/aseit" />
              </Form.Item>
              <Form.Item label="登录后跳转路径" name="homePath">
                <Input placeholder="如: /root/dashboard" />
              </Form.Item>
              <Form.Item label="物模型弹窗模式" name="thingModelMode">
                <Radio.Group
                  options={[
                    { label: "简约", value: "simple" },
                    { label: "详细", value: "complex" },
                  ]}
                />
              </Form.Item>
            </Form>
          </section>
          <div className="flex justify-end gap-4">
            <Button onClick={() => navigate("/root/environments")}>取消</Button>
            <Button
              color="default"
              loading={loading}
              variant="solid"
              onClick={handleSaveConfig}
            >
              确认
            </Button>
          </div>
        </section>
        <section className="w-1/3 h-full flex flex-col gap-4">
          <Button
            type="dashed"
            loading={logoLoading}
            className="border border-gray-300 rounded-xl cursor-pointer text-xl flex-1 flex items-center justify-center gap-2"
            onClick={handleUploadLogo}
          >
            <UploadOutlined />
            系统Logo
          </Button>
          <Button
            type="dashed"
            loading={modelLoading}
            className=" cursor-pointer text-xl flex-1 flex items-center justify-center gap-2"
            onClick={handleUploadModel}
          >
            <UploadOutlined />
            三维模型
          </Button>
        </section>
      </section>
      <footer className="flex bg-sky-200 w-full h-10 px-4 items-center relative">
        {/* <div className="absolute right-4 top-0 -translate-y-1/2 bg-sky-200 rounded-full p-2 text-green-700 cursor-pointer">
          <PlusCircleOutlined
            title="上传功能包"
            className="text-4xl hover:text-5xl transition-all duration-300"
            onClick={handleUploadPackage}
          />
        </div> */}
        <h1 className="text-sm font-bold text-gray-700">MinIO环境Config配置</h1>
      </footer>
    </section>
  );
};

export default MinioConfigView;
