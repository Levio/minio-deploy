import { useEffect, useMemo, useState } from "react";
import {
  Alert,
  Button,
  Form,
  Input,
  message,
  Modal,
  Select,
  Space,
  Table,
  Tag,
  Typography,
} from "antd";
import type { ColumnsType } from "antd/es/table";
import { ReloadOutlined, SearchOutlined } from "@ant-design/icons";

import { useDeployStore } from "@/store/deployStore";
import type { AppConfig, EnvironmentConfig } from "@/types/config";
import type { NexusAsset } from "@/types/nexus";
import { isNexusConfigured } from "@/components/Nexus/NexusConfigForm";
import {
  defaultNexusKeyword,
  filterNexusAssets,
} from "@/components/Nexus/filter";

interface Props {
  open: boolean;
  env: EnvironmentConfig;
  config?: AppConfig;
  /** 当前功能包 key（升级场景由列表传入）；为空时允许在确认弹窗中填写 */
  packageName?: string;
  onClose?: (success?: boolean) => void;
}

interface DeployFormValues {
  packageName: string;
  version: string;
  description?: string;
}

const formatSize = (size: number): string => {
  // Nexus raw 仓库的 search/assets 不返回 fileSize，后端按 0 处理；显示「-」而不是 0 B
  if (!Number.isFinite(size) || size <= 0) return "-";
  if (size < 1024) return `${size} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let value = size / 1024;
  let index = 0;
  while (value >= 1024 && index < units.length - 1) {
    value /= 1024;
    index += 1;
  }
  return `${value.toFixed(1)} ${units[index]}`;
};

const formatTime = (value: string): string => {
  if (!value) return "-";
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return value;
  return date.toLocaleString();
};

/**
 * 「从 Nexus 选择版本」弹窗：搜索/刷新资产列表 → 选中版本 → 确认部署。
 *
 * - 未配置 Nexus（base_url/repository 为空）时展示「请先配置 Nexus」提示
 * - 部署失败时按钮状态在 finally 中恢复，并展示具体失败原因
 * - 版本默认取资产路径末级目录（如 45），可在确认弹窗中编辑
 */
const NexusAssetSelect: React.FC<Props> = ({
  open,
  env,
  config,
  packageName,
  onClose,
}) => {
  const { searchNexusAssets, deployNexusAsset } = useDeployStore();
  const [form] = Form.useForm<DeployFormValues>();
  const [keyword, setKeyword] = useState(defaultNexusKeyword(packageName || ""));
  const [branch, setBranch] = useState<string>("");
  const [assets, setAssets] = useState<NexusAsset[]>([]);
  const [searching, setSearching] = useState(false);
  const [selected, setSelected] = useState<NexusAsset>();
  const [deploying, setDeploying] = useState(false);
  const [searched, setSearched] = useState(false);

  const nexus = config?.nexus;
  const configured = isNexusConfigured(nexus);

  // 关键词修改后立即按「忽略大小写 + 忽略分隔符」规则过滤已加载的制品，
  // 无需再次请求 Nexus；规则与后端 filter_assets 完全一致（见 filter.ts）。
  const keywordAssets = useMemo(
    () => filterNexusAssets(assets, keyword),
    [assets, keyword]
  );

  // 可筛选的分支/Tag 列表（来自解析结果，保持字典序）
  const branches = useMemo(
    () =>
      Array.from(
        new Set(keywordAssets.map((asset) => asset.branch).filter(Boolean))
      ).sort((a, b) => a.localeCompare(b)),
    [keywordAssets]
  );

  // 先按关键词过滤，再按分支筛选；同分支内按版号倒序（2、45 这类构建号按数字比较）
  const displayAssets = useMemo(() => {
    const list = branch
      ? keywordAssets.filter((asset) => asset.branch === branch)
      : keywordAssets;
    return [...list].sort(
      (a, b) =>
        a.branch.localeCompare(b.branch) ||
        Number(b.version) - Number(a.version)
    );
  }, [keywordAssets, branch]);

  // 关键词变化后，原来选中的分支可能已不在列表里，自动回到「全部分支」
  useEffect(() => {
    if (branch && !branches.includes(branch)) {
      setBranch("");
    }
  }, [branches, branch]);

  const runSearch = async (activeKeyword: string) => {
    if (!configured) return;
    setSearching(true);
    try {
      // 先取回仓库（按路径前缀收窄）内的全部制品，关键词在本地即时过滤，
      // 这样用户手动改关键词时结果立即变化，且过滤规则与后端一致。
      const result = await searchNexusAssets(undefined, nexus);
      setBranch("");
      setAssets(result);
      setSearched(true);
      if (filterNexusAssets(result, activeKeyword).length === 0) {
        message.info(
          result.length === 0
            ? "Nexus 仓库（或当前路径前缀）下没有找到制品"
            : "没有匹配当前关键词的 Nexus 制品，请修改关键词"
        );
      }
    } catch (error) {
      setAssets([]);
      setSearched(true);
      message.error(`查询 Nexus 版本失败: ${String(error)}`);
    } finally {
      setSearching(false);
    }
  };

  useEffect(() => {
    if (!open) return;
    // 默认关键词去掉 aseit 前缀：aseitusekit → usekit、aseitui → ui
    const initialKeyword = defaultNexusKeyword(packageName || "");
    setKeyword(initialKeyword);
    setBranch("");
    setSelected(undefined);
    setSearched(false);
    setAssets([]);
    if (configured) {
      void runSearch(initialKeyword);
    }
    // 弹窗打开、当前功能包变化，或配置在打开后才加载完成时重新检索
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, packageName, configured]);

  useEffect(() => {
    if (!selected) return;
    form.setFieldsValue({
      packageName: packageName || selected.package_name || "",
      version: selected.branch
        ? `${selected.branch}-${selected.version}`
        : selected.version,
      description: "",
    });
  }, [selected, packageName, form]);

  const handleDeploy = async () => {
    if (!selected) return;
    let values: DeployFormValues;
    try {
      values = await form.validateFields();
    } catch {
      return;
    }

    setDeploying(true);
    try {
      await deployNexusAsset({
        envId: env.id,
        packageName: values.packageName.trim(),
        assetPath: selected.path,
        version: values.version.trim(),
        description: values.description?.trim() || undefined,
        downloadUrl: selected.download_url || undefined,
        nexus,
      });
      message.success(
        `已从 Nexus 部署 ${values.packageName} 版本 ${values.version}`
      );
      setSelected(undefined);
      onClose?.(true);
    } catch (error) {
      message.error(`从 Nexus 部署失败: ${String(error)}`);
    } finally {
      setDeploying(false);
    }
  };

  const columns: ColumnsType<NexusAsset> = useMemo(
    () => [
      {
        title: "分支/Tag",
        dataIndex: "branch",
        key: "branch",
        width: 130,
        render: (value: string) =>
          value ? <Tag color="blue">{value}</Tag> : "-",
      },
      {
        title: "版号",
        dataIndex: "version",
        key: "version",
        width: 80,
        render: (value: string) => <Tag color="green">{value}</Tag>,
      },
      {
        title: "包名",
        dataIndex: "package_name",
        key: "package_name",
        width: 190,
        ellipsis: { showTitle: true },
        render: (value: string) => value || "-",
      },
      {
        title: "文件名",
        dataIndex: "file_name",
        key: "file_name",
        ellipsis: { showTitle: true },
        render: (value: string, record) => (
          <span title={record.path}>{value}</span>
        ),
      },
      {
        title: "大小",
        dataIndex: "size",
        key: "size",
        width: 90,
        render: (value: number) => formatSize(value),
      },
      {
        title: "更新时间",
        dataIndex: "last_modified",
        key: "last_modified",
        width: 170,
        render: (value: string) => formatTime(value),
      },
      {
        title: "操作",
        key: "operation",
        width: 90,
        // 固定在右侧，横向滚动时「选择」按钮始终可见
        fixed: "right",
        render: (_, record) => (
          <Button
            type="link"
            size="small"
            onClick={() => setSelected(record)}
          >
            选择
          </Button>
        ),
      },
    ],
    []
  );

  return (
    <Modal
      open={open}
      title="从 Nexus 选择版本"
      width={1020}
      footer={null}
      maskClosable={!deploying}
      onCancel={() => onClose?.()}
      destroyOnHidden
    >
      <div className="w-full flex flex-col gap-3">
        <Space size="large" wrap>
          <span>
            <span className="text-gray-500">目标环境: </span>
            {env.name}
          </span>
          <span>
            <span className="text-gray-500">功能包: </span>
            {packageName || "（未选择）"}
          </span>
          <span>
            <span className="text-gray-500">仓库: </span>
            {nexus?.repository || "-"}
          </span>
        </Space>

        {!configured ? (
          <Alert
            type="warning"
            showIcon
            message="请先配置 Nexus"
            description="未找到可用的 Nexus 配置（地址与仓库名不能为空）。请先在环境列表页点击「Nexus 配置」完成配置，再回来选择版本。"
          />
        ) : (
          <>
            <div className="flex w-full gap-2 items-center">
              <Input
                placeholder="按关键词过滤，默认当前功能包 key 去掉 aseit 前缀（如 aseitusekit → usekit）"
                value={keyword}
                allowClear
                onChange={(event) => setKeyword(event.target.value)}
                onPressEnter={() => runSearch(keyword)}
              />
              <Button
                color="cyan"
                variant="solid"
                icon={<SearchOutlined />}
                loading={searching}
                onClick={() => runSearch(keyword)}
              >
                搜索
              </Button>
              <Button
                icon={<ReloadOutlined />}
                loading={searching}
                onClick={() => runSearch(keyword)}
              >
                刷新
              </Button>
            </div>
            <div className="flex w-full gap-2 items-center">
              <span className="text-gray-500 text-sm shrink-0">分支/Tag:</span>
              <Select
                allowClear
                className="w-56"
                value={branch || undefined}
                placeholder="全部分支"
                onChange={(value) => setBranch(value || "")}
                options={branches.map((item) => ({
                  label: item,
                  value: item,
                }))}
              />
              <Typography.Text type="secondary" className="text-xs">
                当前筛选 {displayAssets.length} 个版本（共 {assets.length} 个制品）
              </Typography.Text>
            </div>

            <Typography.Text type="secondary" className="text-xs">
              匹配规则：忽略大小写与分隔符（- _ . 空格），如 abc-d 可命中
              abcd；当前关键词匹配 {displayAssets.length} / {assets.length}{" "}
              个制品。
            </Typography.Text>
            <Typography.Text type="secondary" className="text-xs">
              Nexus 地址: {nexus?.base_url}；如列表为空，请检查路径前缀（当前:
              {nexus?.path_prefix || "未设置"}）或关键词。
            </Typography.Text>
            <Table<NexusAsset>
              size="small"
              rowKey="path"
              loading={searching}
              columns={columns}
              dataSource={displayAssets}
              pagination={{ pageSize: 8, showSizeChanger: false }}
              scroll={{ x: 1120, y: 360 }}
              locale={{
                emptyText: !searched
                  ? "点击「搜索」查询 Nexus 版本"
                  : keyword.trim()
                  ? "没有匹配当前关键词的制品，修改关键词后立即生效"
                  : "该仓库（或当前路径前缀）下没有制品",
              }}
            />
          </>
        )}
      </div>

      <Modal
        open={Boolean(selected)}
        title="确认从 Nexus 部署"
        okText="确认部署"
        cancelText="取消"
        confirmLoading={deploying}
        maskClosable={!deploying}
        closable={!deploying}
        onOk={handleDeploy}
        onCancel={() => {
          if (!deploying) setSelected(undefined);
        }}
      >
        <Form form={form} layout="vertical" className="w-full mt-4">
          <Form.Item
            name="packageName"
            label="包名（当前功能包）"
            rules={[{ required: true, message: "请输入功能包名" }]}
          >
            <Input
              placeholder="功能包 key（等同于 MinIO 文件夹名）"
              disabled={Boolean(packageName)}
            />
          </Form.Item>
          <Form.Item
            name="version"
            label="版本"
            rules={[{ required: true, message: "请输入版本号" }]}
          >
            <Input placeholder="默认取资产路径末级目录，如 45" />
          </Form.Item>
          <Form.Item name="description" label="描述">
            <Input.TextArea rows={2} placeholder="可选，部署成功后写入版本记录" />
          </Form.Item>
          {selected && (
            <Typography.Text type="secondary" className="text-xs break-all">
              制品: {selected.path}（{formatSize(selected.size)}）
            </Typography.Text>
          )}
        </Form>
      </Modal>
    </Modal>
  );
};

export default NexusAssetSelect;
