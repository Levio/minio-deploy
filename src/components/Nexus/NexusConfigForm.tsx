import React, { useState } from "react";
import { Button, Collapse, Form, Input, message } from "antd";
import { NexusConfig } from "@/types/config";
import { useConfigStore } from "@/store/configStore";

interface NexusConfigFormProps {
  initialValues?: NexusConfig;
  onSuccess?: (nexus: NexusConfig) => void;
  onCancel?: () => void;
}

export const EMPTY_NEXUS_CONFIG: NexusConfig = {
  base_url: "",
  repository: "",
  path_prefix: "",
  ca_cert_path: "",
  username: "",
  password: "",
};

/**
 * 规范化 Nexus 配置：
 * - 地址去掉首尾空白与末尾斜杠（后端拼接 /service/rest/v1/... 时不会出现双斜杠）
 * - 仓库名、用户名去首尾空白
 * - 路径前缀去掉首尾斜杠，允许用户填 com/aseit 或 /com/aseit/
 * - 密码原样保留（可为空，表示匿名访问）
 */
export const normalizeNexusConfig = (
  values: Partial<NexusConfig> | undefined
): NexusConfig => ({
  base_url: (values?.base_url || "").trim().replace(/\/+$/, ""),
  repository: (values?.repository || "").trim(),
  path_prefix: (values?.path_prefix || "")
    .trim()
    .replace(/^\/+/, "")
    .replace(/\/+$/, ""),
  ca_cert_path: (values?.ca_cert_path || "").trim(),
  username: (values?.username || "").trim(),
  password: values?.password || "",
});

/** 是否已配置到足以搜索 Nexus 资产（只需地址；仓库名留空表示跨仓库搜索） */
export const isNexusConfigured = (
  nexus?: NexusConfig | null
): boolean => Boolean(nexus?.base_url?.trim());

/** 把 antd 表单校验失败与真实调用失败区分开，避免把 errorFields 显示成 [object Object] */
const isFormValidateError = (error: unknown): boolean =>
  typeof error === "object" &&
  error !== null &&
  "errorFields" in (error as Record<string, unknown>);

const NexusConfigForm: React.FC<NexusConfigFormProps> = ({
  initialValues,
  onSuccess,
  onCancel,
}) => {
  const [form] = Form.useForm<NexusConfig>();
  const [testing, setTesting] = useState(false);
  const [saving, setSaving] = useState(false);
  const { testNexusConnection, saveNexusConfig } = useConfigStore();

  const handleTestConnection = async () => {
    try {
      // 测试连接只需要地址，仓库名留待保存时再校验
      await form.validateFields(["base_url"]);
    } catch (error) {
      if (isFormValidateError(error)) return;
      message.error(`Nexus 连接失败: ${String(error)}`);
      return;
    }

    setTesting(true);
    try {
      const values = normalizeNexusConfig(form.getFieldsValue());
      const result = await testNexusConnection(values);
      message.success(result || "Nexus 连接成功");
    } catch (error) {
      const text = String(error);
      message.error(text.includes("Nexus") ? text : `Nexus 连接失败: ${text}`);
    } finally {
      setTesting(false);
    }
  };

  const handleSubmit = async (values: NexusConfig) => {
    setSaving(true);
    try {
      const nexus = normalizeNexusConfig(values);
      await saveNexusConfig(nexus);
      message.success("Nexus 配置已保存");
      onSuccess?.(nexus);
    } catch (error) {
      if (isFormValidateError(error)) return;
      message.error(`保存 Nexus 配置失败: ${String(error)}`);
    } finally {
      setSaving(false);
    }
  };

  return (
    <Form
      form={form}
      layout="horizontal"
      labelCol={{ span: 6 }}
      wrapperCol={{ span: 18 }}
      initialValues={initialValues || EMPTY_NEXUS_CONFIG}
      onFinish={handleSubmit}
      className="w-full"
    >
      <Form.Item
        name="base_url"
        label="Nexus 地址"
        rules={[
          { required: true, message: "请输入 Nexus 地址" },
          {
            pattern: /^https?:\/\/.+/i,
            message: "地址必须以 http:// 或 https:// 开头",
          },
        ]}
        tooltip="例如 https://nexus.xxx.cn，末尾不要带 /service/rest"
      >
        <Input placeholder="如: https://nexus.xxx.cn" allowClear />
      </Form.Item>

      <Form.Item
        name="ca_cert_path"
        label="CA 证书路径"
        tooltip="可选。系统已信任公司 CA 时留空即可；未信任时填 PEM 或 DER 文件路径"
      >
        <Input placeholder="可选，如 /Users/me/.tauri/aseit-root-ca.pem" allowClear />
      </Form.Item>

      <Collapse
        ghost
        className="mb-2"
        items={[
          {
            key: "advanced",
            label: "高级选项（可选）",
            children: (
              <>
                <Form.Item
                  name="repository"
                  label="仓库名"
                  tooltip="留空 = 跨仓库搜索（需要账号有 browse 权限）；结果过多时填写可显著加速"
                >
                  <Input placeholder="可选，如 aseit-magnet-usekit" allowClear />
                </Form.Item>
                <Form.Item
                  name="path_prefix"
                  label="路径前缀"
                  tooltip="可选，用于缩小搜索范围，例如 com/aseit；留空表示不限制"
                >
                  <Input placeholder="可选，如 com/aseit" allowClear />
                </Form.Item>
              </>
            ),
          },
        ]}
      />

      <Form.Item
        name="username"
        label="用户名"
        tooltip="可选，留空表示匿名访问"
      >
        <Input placeholder="可选，匿名可读时留空" allowClear autoComplete="off" />
      </Form.Item>

      <Form.Item
        name="password"
        label="密码"
        tooltip="可选，与用户名配套；由本地配置服务 AES-GCM 加密存储"
      >
        <Input.Password
          placeholder="可选，匿名可读时留空"
          allowClear
          autoComplete="off"
        />
      </Form.Item>

      <div className="w-full flex justify-end items-center">
        <Button
          className="mr-4"
          onClick={handleTestConnection}
          loading={testing}
        >
          测试连接
        </Button>
        <Button className="mr-4" color="default" variant="solid" onClick={onCancel}>
          取消
        </Button>
        <Button color="cyan" variant="solid" htmlType="submit" loading={saving}>
          保存
        </Button>
      </div>
    </Form>
  );
};

export default NexusConfigForm;
