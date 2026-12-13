import { useEffect, useMemo } from "react";
import { Button, Modal, Progress, message } from "antd";
import { CloudDownloadOutlined, LoadingOutlined } from "@ant-design/icons";
import { useUpdateStore } from "@/store/updateStore";

/**
 * 更新入口：顶部一行「当前版本 / 检查更新」，以及下载进度、重启提示
 */
const UpdateChecker: React.FC<{ className?: string }> = ({ className }) => {
  const {
    status,
    update,
    currentVersion,
    error,
    downloaded,
    total,
    promptShown,
    init,
    checkForUpdates,
    installUpdate,
    relaunchApp,
  } = useUpdateStore();

  // 应用启动时初始化：监听进度 + 静默检查/自动下载
  useEffect(() => {
    init();
  }, []);

  // 下载完成（status=installing）后提示重启，只提示一次
  useEffect(() => {
    if (status === "installing" && update && !promptShown) {
      useUpdateStore.setState({ promptShown: true });
      Modal.confirm({
        title: "更新已下载完成",
        content: `新版本 ${update.version} 已准备好，重启应用后生效。是否立即重启？`,
        okText: "立即重启",
        cancelText: "稍后",
        onOk: () => relaunchApp(),
      });
    }
  }, [status, update, promptShown]);

  const percent = useMemo(() => {
    if (!total) return 0;
    return Math.min(100, Math.round((downloaded / total) * 100));
  }, [downloaded, total]);

  const handleCheck = async () => {
    try {
      const metadata = await checkForUpdates();
      if (metadata) {
        Modal.confirm({
          title: "发现新版本",
          content: (
            <div className="max-h-60 overflow-auto">
              <div>
                当前版本 <b>{metadata.currentVersion}</b> → 新版本{" "}
                <b>{metadata.version}</b>
              </div>
              {metadata.date && (
                <div className="text-gray-500 text-xs mt-1">
                  发布时间: {metadata.date}
                </div>
              )}
              {metadata.body && (
                <pre className="mt-2 whitespace-pre-wrap text-xs bg-gray-50 p-2 rounded max-h-40 overflow-auto">
                  {metadata.body}
                </pre>
              )}
            </div>
          ),
          okText: "下载并安装",
          cancelText: "稍后",
          onOk: () => installUpdate(),
        });
      } else {
        message.success("当前已是最新版本");
      }
    } catch (e) {
      message.error(`检查更新失败: ${e as string}`);
    }
  };

  const busy = status === "checking" || status === "downloading";

  return (
    <div className={`flex items-center gap-3 ${className || ""}`}>
      <span className="text-gray-400 text-xs">v{currentVersion || "-"}</span>

      {status === "downloading" && (
        <span className="flex items-center gap-2 text-xs text-gray-600">
          <Progress
            percent={percent}
            size="small"
            className="!w-24 !mb-0"
            showInfo={false}
          />
          <span>
            {total
              ? `${(downloaded / 1024 / 1024).toFixed(1)}/${(
                  total /
                  1024 /
                  1024
                ).toFixed(1)} MB`
              : "下载中"}
          </span>
        </span>
      )}

      {status === "installing" && (
        <span className="text-xs text-green-600">已下载，待重启生效</span>
      )}

      {status === "available" && (
        <span className="text-xs text-orange-600">发现新版本 {update?.version}</span>
      )}

      {status === "error" && (
        <span className="text-xs text-red-500" title={error || ""}>
          检查失败
        </span>
      )}

      {status === "installing" ? (
        <Button size="small" color="cyan" variant="solid" onClick={relaunchApp}>
          重启生效
        </Button>
      ) : (
        <Button
          size="small"
          variant="solid"
          color="default"
          loading={busy}
          disabled={status === "downloading"}
          icon={busy ? <LoadingOutlined /> : <CloudDownloadOutlined />}
          onClick={handleCheck}
        >
          检查更新
        </Button>
      )}
    </div>
  );
};

export default UpdateChecker;
