# GitHub Actions 自动发版（Windows + macOS + Linux）

推一个 tag，GitHub Actions 在托管 runner 上自动打 Windows、macOS 和 Linux 包，签名后发布到
GitHub Release。整个链路不需要自建 runner、不需要更新 token。

```
push tag v0.1.6
      │
      ├── build-windows-x64 (windows-latest)
      │     pnpm tauri build --bundles nsis
      │     → fontend-deploy_0.1.6_x64-setup.exe + .sig
      │
      ├── build-macos-arm64 (macos-latest, Apple Silicon)
      │     pnpm tauri build --bundles app,dmg
      │     → fontend-deploy.app.tar.gz + .sig（自动更新用）
      │     → fontend-deploy_<版本>_aarch64.dmg（首次安装用）
      │
      ├── build-linux-x64 (ubuntu-latest)
      │     pnpm tauri build --bundles deb
      │     → fontend-deploy_<版本>_amd64.deb（有 .sig 时也支持自动更新）
      │
      └── publish (ubuntu-latest)
            合并各平台签名 → latest.json（URL 指向 Release 资产）
            创建 draft Release → 上传安装包 → 上传 latest.json → 正式发布
```

> 本文件是 CI 的说明书。更新机制（客户端怎么读 latest.json）见 [UPDATE.md](./UPDATE.md)。

## 一、前提

| 项 | 说明 |
|---|---|
| 仓库 | 公开仓库 `Levio/minio-deploy`（公开仓库的 Actions 免费、更新包下载免鉴权） |
| Runner | 全部用 GitHub 托管：`windows-latest`、`macos-latest`、`ubuntu-latest`，无需任何自建 runner |
| 工具链 | runner 镜像自带 Rust / Node / MSVC / Xcode，workflow 只负责装 pnpm 依赖 |
| 产物平台 | Windows x64 + macOS arm64 |

> `macos-latest` 目前是 Apple Silicon。workflow 里有 `test "$(uname -m)" = arm64` 断言，
> 如果 GitHub 改了默认架构会直接失败，而不是悄悄产出架构不对的包。

## 二、仓库 Secrets

Settings → Secrets and variables → Actions → New repository secret：

| Secret | 值 |
|---|---|
| `TAURI_SIGNING_PRIVATE_KEY` | `~/.tauri/fontend-deploy.key` 的文件内容（单行 base64，约 348 字符，以 `dW50cnVzdGVkIGNvbW1lbnQ6IHJzaWdu` 开头） |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | `~/.tauri/fontend-deploy.password.txt` 的内容 |

`GITHUB_TOKEN` 由 Actions 自动提供（workflow 里已有 `permissions: contents: write`），
用于创建 Release，不需要手工创建 token。

> 注意：别填成 `fontend-deploy.key.b64`（对 `.key` 又 base64 了一次，464 字符、以 `ZFc1` 开头），
> 也别填成 `.key.pub`（公钥）。CI 里的 `scripts/ci/prepare-signing-key.mjs` 会自动兼容前两种私钥写法，
> 公钥会直接报错。若构建日志出现 `Missing comment in secret key`，就是这里填错了。

**必须确保私钥与 `src-tauri/tauri.conf.json` 里的 `plugins.updater.pubkey` 配对**，
否则打出来的 `.sig` 客户端验不过——`scripts/ci/build.mjs` 会检查 Tauri 的
"does not match the public key" 警告并直接让 job 失败。

## 三、发版流程

```bash
# 1. 同步三处版本号
pnpm release:version 0.1.6

# 2. 提交并推送
git add -A && git commit -m "chore: 发布 v0.1.6"
git push

# 3. 打 tag 并推送（tag 说明会成为 Release notes）
git tag -a v0.1.6 -m "修复 xxx"
git push origin v0.1.6
```

推 tag 后：

1. 两个构建 job 并行执行（首次约 10–20 分钟，之后 runner 缓存不保留，时间差不多）；
2. 两个 job 都成功后跑 `publish`；
3. 用户端下次启动即可检查到 0.1.6。

**只构建、不发布**：Actions → `release` → **Run workflow**，产物在本次 workflow 的
Artifacts 里（不会创建 Release，因为 `publish` 只在 tag 上运行）。

## 四、产物与地址

```
https://github.com/Levio/minio-deploy/releases/tag/v0.1.6
├── fontend-deploy_0.1.6_x64-setup.exe      # Windows 安装包
├── fontend-deploy_0.1.6_aarch64.dmg        # macOS 首次安装（双击挂载，拖进 Applications）
├── fontend-deploy.app.tar.gz               # macOS 自动更新包（updater 用，勿手动改名）
├── fontend-deploy_0.1.6_amd64.deb          # Linux 安装包（Debian/Ubuntu）
└── latest.json                             # updater 清单（Windows/macOS；Linux 有签名时也含）
```

- 清单固定地址：`https://github.com/Levio/minio-deploy/releases/latest/download/latest.json`
- 发布顺序是「先安装包、后 latest.json、最后正式发布」，客户端不会拿到半成品；
- 重复跑同一个 tag 会覆盖同名资产（`gh release upload --clobber`）。

`latest.json` 结构：

```json
{
  "version": "0.1.6",
  "notes": "修复 xxx",
  "pub_date": "2026-12-11T08:00:00Z",
  "platforms": {
    "windows-x86_64": {
      "signature": "...",
      "url": "https://github.com/Levio/minio-deploy/releases/download/v0.1.6/fontend-deploy_0.1.6_x64-setup.exe"
    },
    "darwin-aarch64": {
      "signature": "...",
      "url": "https://github.com/Levio/minio-deploy/releases/download/v0.1.6/fontend-deploy.app.tar.gz"
    }
  }
}
```

## 五、macOS 安装与 Gatekeeper

首次安装用 **DMG**：下载 `fontend-deploy_<版本>_aarch64.dmg`，双击挂载，把 App 拖进
`Applications`，然后推出磁盘映像即可。

`.app.tar.gz` 是自动更新用的格式（updater 下载后替换 `.app`），不要手动改名；需要命令行安装时：

```bash
tar -xzf fontend-deploy.app.tar.gz
mv fontend-deploy.app /Applications/
open /Applications/fontend-deploy.app
```

目前没有 Apple Developer ID 签名/公证，从网络下载后首次打开可能提示「无法验证开发者」：

- 右键 → 打开 → 再点「打开」；
- 或者 `xattr -dr com.apple.quarantine /Applications/fontend-deploy.app`。

需要彻底免提示时，加 Apple Developer ID 证书和公证（GitHub Secrets 配
`APPLE_CERTIFICATE` / `APPLE_CERTIFICATE_PASSWORD` / `APPLE_SIGNING_IDENTITY` /
`APPLE_ID` / `APPLE_PASSWORD` / `APPLE_TEAM_ID`，Tauri 会自动签名并 notarize）。

## 六、Linux 安装（deb）

Tauri 的 deb 会自动声明依赖（webkit2gtk、gtk3 等），安装时 apt 会一并处理：

```bash
sudo apt install ./fontend-deploy_0.1.8_amd64.deb
fontend-deploy
```

- 适用于 Debian / Ubuntu 等 apt 系发行版；RPM 系需要另外加 `--bundles rpm`；
- 如果 CI 为 deb 生成了 `.sig`，`latest.json` 会带上 `linux-x86_64` 条目，App 内的
  「检查更新」会调用 `pkexec dpkg -i`（弹一次系统密码框）完成升级；
- 没有 `.sig` 时 deb 只作为手动安装包发布，App 内不会提示 Linux 更新。

## 七、常见问题

| 现象 | 原因与处理 |
|---|---|
| 构建 job 里 `cargo` 找不到 | runner 镜像自带 Rust；若报错先看 workflow 的 `Check toolchain` 步骤输出 |
| Windows 构建卡在下载 NSIS | Tauri 首次打包会下载 NSIS，runner 需要能访问 GitHub |
| `tag 与版本号不一致` | 先 `pnpm release:version` 提交，再打 tag |
| `私钥与 pubkey 不匹配` | 换过密钥但 Secrets / `tauri.conf.json` 没同步；换钥匙流程见 UPDATE.md |
| Release 建好了但客户端检查不到 | Release 还是 draft、或 `latest.json` 没上传成功；`publish` job 里看日志 |
| 客户端更新报网络错误 | 机器访问不到 `github.com`（公司网络/代理）；App 使用系统代理 |
| Linux 构建缺 `webkit2gtk` | job 里已经装了 `libwebkit2gtk-4.1-dev` 等依赖；换 Ubuntu 版本时按 Tauri 官方 prerequisites 调整 |
| Linux 上的 deb 更新失败 | deb 自更新需要 `pkexec`/`zenity`/`sudo` 提权；失败时手动 `sudo dpkg -i` 安装新包 |
| 要支持 Intel Mac | 加一个 `runs-on: macos-13` 的 job（`--platform darwin-x86_64`），并把它加进 `publish` 的 `needs` 和 `make-latest-json.mjs` 的必填平台 |
| 想改成私有仓库 | 更新下载会需要鉴权：要改 `update.rs` 发 `Authorization: Bearer <token>` 并内嵌只读 token，或另建公开的 releases 仓库 |

## 八、脚本说明

| 文件 | 作用 |
|---|---|
| `scripts/ci/verify-release.mjs` | 版本号三处一致、tag 匹配、更新配置齐全、文件无 BOM |
| `scripts/ci/prepare-signing-key.mjs` | 把 Secrets 里的私钥规范化成 `.ci/tauri.key`（兼容 `.key` / `.key.b64` / 原始文本，拒绝公钥） |
| `scripts/ci/build.mjs` | 包装 `pnpm tauri build`，失败或私钥/pubkey 不匹配时让 job 失败 |
| `scripts/ci/collect-artifacts.mjs` | 按 `.sig` 里的版本号挑选本次产物，校验后复制到 `release/<平台>/`（macOS 额外收 DMG） |
| `scripts/ci/make-latest-json.mjs` | 汇总两个平台，生成指向 Release 资产的 `latest.json` |
| `scripts/ci/set-version.mjs` | 同步三处版本号（无 BOM，只改版本那一行） |

发布本身用 runner 自带的 `gh` CLI：建 draft Release → 传安装包 → 传 `latest.json` → 正式发布。
