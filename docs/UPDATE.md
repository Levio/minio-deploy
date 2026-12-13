# 在线更新说明

本项目用 Tauri 官方 updater 插件做自动更新，更新包托管在 **GitHub Releases**（公开仓库
`Levio/minio-deploy`）。客户端不需要任何 token。

> 本文只涉及**应用自身**的自动更新；业务功能包（如 `aseit-magnet-usekit`）从公司 Nexus
> 选取版本并部署/升级的流程，见 [NEXUS.md](./NEXUS.md)。

## 工作原理

```
开发者 push tag v0.1.6
        │
        ▼
GitHub Actions ──> 构建 Windows + macOS ──> minisign 签名 ──> 上传 Release 资产
                                                                  │
                                                                  ▼
已安装的 App 启动时读 latest.json ──> 发现新版本 ──> 后台下载 ──> 提示重启安装
```

1. 构建时用**私钥**给安装包签名，产出 `*.sig`；
2. 签名和下载地址写进 `latest.json`，作为 Release 资产一起上传；
3. App 启动后请求 `latest.json`，发现新版本就后台静默下载；
4. 下载完成后弹窗提示重启，重启后即为新版本。

## 请求地址

| 内容 | 地址 |
|---|---|
| 更新清单 | `https://github.com/Levio/minio-deploy/releases/latest/download/latest.json` |
| 安装包 | `https://github.com/Levio/minio-deploy/releases/download/v<版本号>/<文件名>` |

`latest.json` 是**单份**、同时包含两个平台，updater 会按当前系统挑对应的 key：

| 平台 | key | 资产 |
|---|---|---|
| Windows x64 | `windows-x86_64` | `fontend-deploy_<版本>_x64-setup.exe` |
| macOS Apple Silicon | `darwin-aarch64` | `fontend-deploy.app.tar.gz`（更新包）；首次安装另发 `.dmg` |
| Linux x86_64 | `linux-x86_64`（deb 有 `.sig` 时） | `fontend-deploy_<版本>_amd64.deb` |

> 目前只支持 Apple Silicon（arm64）的 macOS。Intel Mac 需要额外加一个 `macos-13`
> 构建 job 和 `darwin-x86_64` 条目。

## 签名密钥（最重要）

已生成在 `~/.tauri/fontend-deploy.key`（私钥）；密码在 `~/.tauri/fontend-deploy.password.txt`。
当前公钥 key id：`3C695591C57207C0`。

> ⚠️ **2026-12-11 更换过密钥**（旧 key id `6B5EAF338AA0EF3A` → 新 `3C695591C57207C0`），
> 同时更新通道从 GitLab 迁到了 GitHub。因此所有旧版本都必须**手动重装一次**新版（首个 GitHub 版本 0.1.7）；
> 装上带新公钥的新版后，自动更新恢复正常。

- **公钥**写死在 `src-tauri/tauri.conf.json` 的 `plugins.updater.pubkey`，并固化进每个已发布的包
- **私钥**绝不提交（`.gitignore` 已排除 `*.key`），必须离线备份
- 私钥一旦丢失或更换，所有已安装的旧版本都无法再收到更新，只能手动重装

### GitHub Secrets

CI 构建时从仓库 Secrets 读取（Settings → Secrets and variables → Actions）：

| Secret | 值 |
|---|---|
| `TAURI_SIGNING_PRIVATE_KEY` | `~/.tauri/fontend-deploy.key` 的**文件内容**（单行 base64） |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | `~/.tauri/fontend-deploy.password.txt` 的内容 |

GITHUB_TOKEN 由 Actions 自动注入，用于创建 Release，不需要手工配置。

### 换钥匙流程

1. `./node_modules/.bin/tauri signer generate -w ~/.tauri/fontend-deploy.key -p '<密码>'`
2. 把 `~/.tauri/fontend-deploy.key.pub` 的内容写进 `src-tauri/tauri.conf.json` 的 `plugins.updater.pubkey`
3. 更新 GitHub Secrets 里的两个签名变量
4. 重新发版；旧版本用户手动重装一次

## 发布新版本

```bash
# 1. 同步三处版本号（package.json / tauri.conf.json / Cargo.toml）
pnpm release:version 0.1.6

# 2. 提交
git add -A && git commit -m "chore: 发布 v0.1.6"
git push

# 3. 打 annotated tag（说明会作为 Release notes 和更新说明）
git tag -a v0.1.6 -m "修复 xxx"
git push origin v0.1.6
```

推 tag 后 GitHub Actions 自动构建并发布，详见 [CI.md](./CI.md)。

## 用户侧行为

- **自动**：启动后静默检查，有新版本就在后台下载
- **手动**：环境列表页底部「检查更新」按钮
- 下载完成 → 弹窗「立即重启 / 稍后」
- Windows 安装器为 passive 模式（带进度条，无需交互）；安装时会**自动退出应用**，属正常现象
- macOS 更新会替换 `.app` 包，要求安装目录（`/Applications`）对当前用户可写

## 更新日志

每次检查更新（无论成功失败）都会追加一行到：

```
Windows: %LOCALAPPDATA%\com.levi.fontend-deploy\logs\update.log
macOS:   ~/Library/Logs/com.levi.fontend-deploy/update.log
```

例如：

```
[2026-12-11 16:20:01] 发现新版本 0.1.5 -> 0.1.6
[2026-12-11 16:20:05] 已是最新版本 0.1.6
[2026-12-11 16:25:10] 检查更新失败: error sending request for url (...)
```

日志超过 1MB 会自动清空重写。排查问题先看这份日志。

## 排错

| 现象 | 原因 |
|---|---|
| 静默检查后无反应 | 网络到 GitHub 不通，或没有新版本；静默模式不弹错误，查 `update.log` |
| 点「检查更新」提示失败 | 多半是网络问题（公司代理/防火墙），手动模式会显示具体错误 |
| 提示签名验证失败 | 私钥与 `tauri.conf.json` 里的公钥不匹配；看 Actions 构建日志里有没有 "does not match the public key" |
| 更新下载完但重启还是旧版本 | `latest.json` 里的版本号没涨，或 Release 里资产没传完整 |
| `latest.json` 404 | Release 还没发布（draft 状态），或不是在 tag 流水线里发布的 |
| 提示「已损坏，无法打开」（macOS） | 从网络下载的未签名 App 被 Gatekeeper 拦截；右键 → 打开，或执行 `xattr -dr com.apple.quarantine /Applications/fontend-deploy.app` |
| 内网机器连不上 GitHub | 需要配置代理；App 使用 reqwest 默认客户端，会读取系统代理 |

> 更新判定的默认规则是**新版本号必须大于当前版本**。仅改代码不发版，用户不会收到更新。
