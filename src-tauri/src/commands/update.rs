use serde::Serialize;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_updater::{Update, UpdaterExt};

/// 已发现的待安装更新（由 check_update 放入，install_update 取走）
pub struct PendingUpdate(pub Mutex<Option<Update>>);

#[derive(Debug)]
pub enum UpdateError {
    Updater(tauri_plugin_updater::Error),
    NoPendingUpdate,
    Other(String),
}

impl std::fmt::Display for UpdateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            UpdateError::Updater(e) => write!(f, "更新失败: {}", e),
            UpdateError::NoPendingUpdate => write!(f, "没有待安装的更新"),
            UpdateError::Other(msg) => write!(f, "{}", msg),
        }
    }
}

impl std::error::Error for UpdateError {}

impl From<tauri_plugin_updater::Error> for UpdateError {
    fn from(e: tauri_plugin_updater::Error) -> Self {
        UpdateError::Updater(e)
    }
}

// 前端需要能把错误显示出来，实现 Serialize 而不是直接裸奔
impl Serialize for UpdateError {
    fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

type Result<T> = std::result::Result<T, UpdateError>;

/// 返回给前端的更新元信息
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateMetadata {
    pub version: String,
    pub current_version: String,
    pub date: Option<String>,
    pub body: Option<String>,
}

/// 下载进度事件（通过 Tauri 事件推送给前端）
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase", tag = "event", content = "data")]
pub enum DownloadEvent {
    Started { content_length: Option<u64> },
    Progress { chunk_length: u64 },
    Finished,
}

/// 把更新检查的成败追加到日志文件，便于用户排查。
///
/// 静默检查失败时界面上什么都不显示，出问题只能靠这份日志定位。
/// 位置：`%LOCALAPPDATA%\<app>\logs\update.log`
fn log_update(app: &AppHandle, message: &str) {
    use std::io::Write;

    let Ok(dir) = app.path().app_log_dir() else {
        log::warn!("无法定位日志目录：{}", message);
        return;
    };
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    // 简单轮转：超过 1MB 就清空重写，避免无限增长
    let path = dir.join("update.log");
    let rotate = std::fs::metadata(&path).map(|m| m.len() > 1024 * 1024).unwrap_or(false);
    let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .append(!rotate)
        .truncate(rotate)
        .open(&path)
    else {
        return;
    };
    let _ = writeln!(
        file,
        "[{}] {}",
        chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
        message
    );
}

/// 检查是否有新版本。`silent` 为 true 时不向前端抛错（启动时后台静默检查用）
#[tauri::command]
pub async fn check_update(
    app: AppHandle,
    pending: State<'_, PendingUpdate>,
) -> Result<Option<UpdateMetadata>> {
    // 更新清单地址来自 tauri.conf.json 的 plugins.updater.endpoints，例如：
    //   https://github.com/Levio/minio-deploy/releases/latest/download/latest.json
    // 仓库是公开的，所以不需要任何认证头；用插件默认客户端（读系统代理、系统根证书）即可。
    let update = match app.updater_builder().build()?.check().await {
        Ok(u) => u,
        Err(e) => {
            log_update(&app, &format!("检查更新失败: {}", e));
            return Err(e.into());
        }
    };

    let metadata = update.as_ref().map(|u| UpdateMetadata {
        version: u.version.clone(),
        current_version: u.current_version.clone(),
        date: u.date.map(|d| d.to_string()),
        body: u.body.clone(),
    });

    log_update(
        &app,
        &match &metadata {
            Some(m) => format!("发现新版本 {} -> {}", m.current_version, m.version),
            None => format!("已是最新版本 {}", app.package_info().version),
        },
    );

    *pending.0.lock().map_err(|e| UpdateError::Other(e.to_string()))? = update;
    Ok(metadata)
}

/// 下载并安装已发现的更新，进度通过 `update-download-event` 事件推送
#[tauri::command]
pub async fn install_update(app: AppHandle, pending: State<'_, PendingUpdate>) -> Result<()> {
    let update = pending
        .0
        .lock()
        .map_err(|e| UpdateError::Other(e.to_string()))?
        .take()
        .ok_or(UpdateError::NoPendingUpdate)?;

    let handle = app.clone();
    let mut started = false;

    update
        .download_and_install(
            move |chunk_length, content_length| {
                let event = if !started {
                    started = true;
                    DownloadEvent::Started {
                        content_length: content_length.map(|v| v as u64),
                    }
                } else {
                    DownloadEvent::Progress {
                        chunk_length: chunk_length as u64,
                    }
                };
                let _ = handle.emit("update-download-event", event);
            },
            move || {
                let _ = app.emit("update-download-event", DownloadEvent::Finished);
            },
        )
        .await?;

    Ok(())
}

/// 当前应用版本号
#[tauri::command]
pub fn get_app_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}
