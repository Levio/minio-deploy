import React, { useState } from "react";
import { AutoComplete, Form, Input, Switch, Button, message } from "antd";
import { EnvironmentConfig } from "../../types/config";
import { useConfigStore } from "../../store/configStore";
import { nanoid } from "nanoid";
import dayjs from "dayjs";

interface EnvironmentFormProps {
  initialValues?: EnvironmentConfig;
  onSuccess?: () => void;
}

// 常用环境目录建议
const PREFIX_SUGGESTIONS = ["local", "dev", "test", "uat", "prd"];

// 目录规则需与后端 utils/remote_path.rs 保持一致
const normalizePrefix = (raw?: string) =>
  (raw || "")
    .split(/[/\\]/)
    .map((s) => s.trim())
    .filter((s) => s && s !== ".")
    .join("/");

const validatePrefix = (raw?: string): string | null => {
  const prefix = normalizePrefix(raw);
  if (!prefix) return null;
  if (prefix.length > 512) return "目录层级过长，最多 512 个字符";
  const bad = prefix.split("").find((c) => /[\x00-\x1f*?"<>|:]/.test(c));
  if (bad) return `目录中包含非法字符: '${bad}'`;
  if (prefix.split("/").some((seg) => seg === ".."))
    return "目录中不允许包含 '..'";
  return null;
};

const EnvironmentForm: React.FC<EnvironmentFormProps> = ({
  initialValues,
  onSuccess,
}) => {
  const [form] = Form.useForm();
  const [testing, setTesting] = useState(false);
  const [testingPrefix, setTestingPrefix] = useState(false);
  const { addEnvironment, updateEnvironment, testMinioConnection, testMinioPrefix } =
    useConfigStore();

  // 把表单值转换为环境配置，并对桶内目录做规范化
  const buildEnv = (values: any): EnvironmentConfig => ({
    id: initialValues?.id || nanoid(),
    name: values.name,
    minio: {
      ...values.minio,
      port: Number(values.minio.port),
      use_ssl: values.minio.use_ssl || false,
      bucket: values.minio.bucket || "static",
      prefix: normalizePrefix(values.minio?.prefix),
      region: values.minio.region || undefined,
    },
    description: values.description,
    created_at:
      initialValues?.created_at || dayjs().format("YYYY-MM-DD HH:mm:ss"),
    updated_at: dayjs().format("YYYY-MM-DD HH:mm:ss"),
  });

  const handleSubmit = async (values: any) => {
    try {
      const prefixError = validatePrefix(values.minio?.prefix);
      if (prefixError) {
        message.error(prefixError);
        return;
      }
      const env = buildEnv(values);

      if (initialValues) {
        await updateEnvironment(env);
        message.success("更新成功");
      } else {
        await addEnvironment(env);
        message.success("添加成功");
      }

      onSuccess?.();
    } catch (error) {
      message.error(String(error));
    }
  };

  const handleTestConnection = async () => {
    setTesting(true);
    try {
      const values = form.getFieldsValue();
      const prefixError = validatePrefix(values.minio?.prefix);
      if (prefixError) {
        message.error(prefixError);
        return;
      }
      const result = await testMinioConnection(buildEnv(values));
      if (result) {
        message.success("连接测试成功");
      } else {
        message.error("连接测试失败");
      }
    } catch (error) {
      message.error(`连接测试失败: ${error}`);
    } finally {
      setTesting(false);
    }
  };

  // 快速测试并创建目录（目录不存在时会在桶中新建）
  const handleTestPrefix = async () => {
    setTestingPrefix(true);
    try {
      const values = form.getFieldsValue();
      const prefixError = validatePrefix(values.minio?.prefix);
      if (prefixError) {
        message.error(prefixError);
        return;
      }
      const env = buildEnv(values);
      const normalized = await testMinioPrefix(env, env.minio.prefix || "");
      form.setFieldValue(["minio", "prefix"], normalized);
      message.success(
        normalized
          ? `目录已就绪: ${env.minio.bucket || "static"}/${normalized}`
          : "使用桶根目录"
      );
    } catch (error) {
      message.error(`目录测试失败: ${error}`);
    } finally {
      setTestingPrefix(false);
    }
  };

  return (
    <Form
      form={form}
      key={initialValues?.id || "new"}
      layout="horizontal"
      initialValues={initialValues}
      onFinish={handleSubmit}
      labelCol={{ span: 5 }}
      wrapperCol={{ span: 19 }}
      className="w-full h-full"
    >
      <Form.Item
        name="name"
        label="环境名称"
        rules={[{ required: true, message: "请输入环境名称" }]}
      >
        <Input placeholder="如：开发环境、测试环境" allowClear />
      </Form.Item>

      <Form.Item
        name={["minio", "host"]}
        label="MinIO IP"
        rules={[{ required: true, message: "请输入 MinIO IP" }]}
      >
        <Input placeholder="如: 0.0.0.0" allowClear />
      </Form.Item>

      <Form.Item
        name={["minio", "port"]}
        label="MinIO 端口"
        rules={[{ required: true, message: "请输入 MinIO 端口" }]}
      >
        <Input
          placeholder="如: 32101, 注意是SDK端口，不是web访问端口"
          allowClear
        />
      </Form.Item>

      <Form.Item
        name={["minio", "access_key"]}
        label="访问账号"
        rules={[{ required: true, message: "请输入访问账号" }]}
      >
        <Input placeholder="如: user1" allowClear />
      </Form.Item>

      <Form.Item
        name={["minio", "secret_key"]}
        label="密钥"
        rules={[{ required: true, message: "请输入密钥" }]}
      >
        <Input.Password placeholder="访问密码" allowClear />
      </Form.Item>

      <Form.Item
        name={["minio", "bucket"]}
        label="Bucket 名称"
        // rules={[{ required: true, message: "请输入 Bucket 名称" }]}
      >
        <Input placeholder="桶名称, 默认为static" allowClear />
      </Form.Item>

      <Form.Item label="桶内目录" tooltip="用于区分环境，文件会上传到 桶/目录 下；目录不存在时会自动新建。留空表示直接使用桶根目录。">
        <div className="flex gap-2">
          <Form.Item
            name={["minio", "prefix"]}
            noStyle
            rules={[
              {
                validator: async (_, value) => {
                  const err = validatePrefix(value);
                  if (err) throw new Error(err);
                },
              },
            ]}
          >
            <AutoComplete
              className="flex-1"
              placeholder="如: local、dev、prd，支持多级如 dev/base"
              allowClear
              filterOption={(input, option) =>
                (option?.value as string)
                  ?.toLowerCase()
                  .includes(input.toLowerCase())
              }
              options={PREFIX_SUGGESTIONS.map((value) => ({
                label: value,
                value,
              }))}
            />
          </Form.Item>
          <Button
            loading={testingPrefix}
            onClick={handleTestPrefix}
            title="测试并创建目录"
          >
            测试目录
          </Button>
        </div>
      </Form.Item>

      <Form.Item
        name={["minio", "use_ssl"]}
        label="使用 SSL"
        valuePropName="checked"
      >
        <Switch />
      </Form.Item>

      <Form.Item name="description" label="环境描述">
        <Input.TextArea rows={3} placeholder="环境描述信息" allowClear />
      </Form.Item>

      {/* <Form.Item className={"w-full"}> */}
      <div className="w-full flex justify-end items-center">
        <Button
          color="cyan"
          variant="solid"
          onClick={handleTestConnection}
          loading={testing}
          className="mr-4"
        >
          测试连接
        </Button>
        <Button color="default" variant="solid" htmlType="submit">
          {initialValues ? "更新" : "添加"}
        </Button>
      </div>
      {/* </Form.Item> */}
    </Form>
  );
};

export default EnvironmentForm;
