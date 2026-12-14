# 从 Nexus 选取版本部署（Nexus 集成说明）

本工具原先只支持「本地上传文件夹 / ZIP」，需要人工先拿到 Jenkins 打包产物。
本文说明新增的 **Nexus 集成**：直接从公司 Nexus 仓库列出 Jenkins 已发布的版本，
选中后一键下载、解压并复用现有上传链路完成部署/升级。

整条链路不引入任何新后端服务：配置读取与凭据加密沿用 `ConfigService`，
上传/版本记录沿用 `MinioService`，Nexus 相关逻辑全部是 Tauri command。

- 前端入口：环境列表页「Nexus 配置」按钮 + 升级功能包抽屉「从 Nexus 选择版本」
- 后端命令：`test_nexus_connection`、`search_nexus_assets`、`deploy_nexus_asset`
- 相关代码：
  - `src-tauri/src/models/nexus.rs`（`NexusAsset`）
  - `src-tauri/src/services/nexus.rs`（search/assets 分页、路径解析、关键词过滤）
  - `src-tauri/src/commands/nexus.rs`（连接测试、搜索、下载解压并部署）
  - `src-tauri/src/utils/archive.rs`（.tar / .tar.gz / .tgz / .zip 解压）
  - `src/components/Nexus/`（配置表单与版本选择弹窗）

## 1. 前置条件

1. Nexus 上存在 Jenkins 发布的功能包制品，且当前网络可访问 Nexus 地址。
2. 制品可匿名读取，或准备好只读账号的用户名/密码（两者都支持）。
3. 目标仓库的 `/service/rest/v1/search/assets` REST 接口可用（Nexus 3 默认开启）。
4. 制品格式为 `.tar`、`.tar.gz` / `.tgz`、`.zip` 之一，其余格式不会出现在列表里；
   直接下载非压缩包部署时会明确报「不支持」。
5. 若 Nexus 使用自签/内部 CA，且当前系统未信任该 CA，需在配置里填写「CA 证书路径」，
   否则 HTTPS 请求会报证书不受信。注意 macOS 平台校验要求证书有效期不超过 825 天，
   长期有效的内部证书建议走「CA 证书路径」+ rustls 内置校验（本工具已强制使用该方式）。
6. 当前环境（MinIO）配置可用，因为下载解压后复用原有上传链路。

## 2. 配置 Nexus

入口：**环境列表页 → 右上角「Nexus 配置」按钮**（页面顶部同时有「Nexus 已配置 /
Nexus 未配置」状态标签）。弹窗内表单字段如下：

| 字段 | 必填 | 说明 | 示例 |
| --- | --- | --- | --- |
| Nexus 地址 | 是 | 仅 `http://` 或 `https://` 开头，不要带 `/service/rest` 等接口路径 | `https://nexus.xxx.cn` |
| 仓库名 | 是 | 制品所在仓库名，用于拼接 `/repository/<仓库名>/...` 下载地址 | `aseit-magnet-usekit` |
| 路径前缀 | 否 | 缩小搜索范围；留空表示搜索整个仓库 | `com/aseit` |
| CA 证书路径 | 否 | 内部 Nexus 用自签/内部 CA 且系统未信任时填写（PEM/DER）；留空使用系统信任库 | `~/.tauri/aseit-root-ca.pem` |
| 用户名 | 否 | 留空即匿名访问 | `deploy-reader` |
| 密码 | 否 | 与用户名配套；落盘时由 `ConfigService` 以 AES-GCM 加密 | `******` |

### 测试连接

点击「测试连接」会调用 Nexus 的状态接口，返回明确结果：

- 请求地址：`<Nexus 地址>/service/rest/v1/status`
- 超时：10 秒
- 成功：提示 `Nexus 连接成功（HTTP 200）`
- 失败：提示中包含 HTTP 状态码与响应体摘要，例如
  `Nexus 连接失败: HTTP 404 ...`、`Nexus 连接失败: HTTP 401 ...`
- 地址为空或不是 http/https 时直接提示配置错误，不会 panic

确认成功后再点「保存」，配置写入应用配置文件（`AppConfig.nexus`），无需重启。

## 3. 从 Nexus 选择版本并部署

1. 在环境列表页对目标环境点击「升级功能包」，打开上传抽屉。
2. 点击抽屉内的 **「从 Nexus 选择版本」** 按钮。
   - 未配置 Nexus 时按钮不会打开弹窗，而是提示
     `请先配置 Nexus（在环境列表页点击「Nexus 配置」）`，
     抽屉内同时显示黄色提示条：`请先配置 Nexus 后，才能从 Nexus 选择版本部署`。
3. 弹窗内输入关键词后「搜索」/「刷新」：
   - 关键词默认填当前功能包 key（可修改；清空表示只看路径前缀过滤结果）
   - 列表展示：文件名、相对路径、大小、更新时间、解析出的版本
   - 结果按更新时间倒序，最新发布的版本在最前
4. 选中一行，点击确认，进入确认弹窗：
   - **包名**：当前功能包，只读展示（沿用抽屉里选中的功能包）
   - **版本**：默认取资产路径的末级目录（样例路径为 `45`），可手动修改（如 `46`）
   - **描述**：可选，写入版本记录
5. 点击「确认部署」后依次执行：
   下载制品到系统临时目录 → 按扩展名解压 → 定位包根目录（优先含
   `manifest.json` / `manifast.json` 的目录）→ 上传解压目录到 `static` 桶 →
   打包 zip 到 `zip` 桶（保证回滚/迁移可用）→ 写版本记录与最新版本。
6. 部署完成后，版本记录中的来源为 **Nexus**（`DeployAction::Nexus` /
   `DeployActionMap.Nexus`），版本表格的 Tag 显示「Nexus」，与本地文件夹、ZIP
   上传的来源可区分。

## 4. tar 制品路径示例

Jenkins 发布到 Nexus 的典型制品地址：

```text
https://nexus.xxx.cn/repository/aseit-magnet-usekit/com/aseit/aseit-magnet-usekit-dev-1.0.0/45/aseit-magnet-usekit-dev-1.0.0-45.tar
```

拆解：

| 部分 | 值 |
| --- | --- |
| Nexus 地址（配置项） | `https://nexus.xxx.cn` |
| 仓库名（配置项） | `aseit-magnet-usekit` |
| 路径前缀（配置项，可选） | `com/aseit` |
| 资产相对路径（列表展示） | `com/aseit/aseit-magnet-usekit-dev-1.0.0/45/aseit-magnet-usekit-dev-1.0.0-45.tar` |
| 文件名（列表展示） | `aseit-magnet-usekit-dev-1.0.0-45.tar` |
| 版本（默认值 = 末级目录） | `45` |

下载地址的拼接规则是
`<Nexus 地址>/repository/<仓库名>/<资产相对路径>`；
上面这条样例路径能被「从 Nexus 选择版本」列表正确列出，并在确认弹窗里默认带出
版本 `45` 与文件名 `aseit-magnet-usekit-dev-1.0.0-45.tar`。

## 5. 搜索接口与行为

后端调用 Nexus REST：`/service/rest/v1/search/assets?repository=<repo>`。

- 分页：跟随响应中的 `continuationToken` 翻页，缺失即停止。
- 上限：单页请求超时 15 秒；页数硬上限 20 页，超过返回
  `Nexus 资产分页超过上限（20 页），请缩小关键词或路径前缀后重试`。
- 过滤：先按「路径前缀」过滤，再在本地按关键词做匹配。关键词匹配不区分大小写，
  且忽略 `-`、`_`、`.`、空白等分隔符（例如 `abc-d` 能命中 `abcd`，反之亦然）。
- 列表只保留 `.tar` / `.tar.gz` / `.tgz` / `.zip` 制品，自动过滤 `.md5`、`.sha1` 等旁文件。
- Nexus raw 仓库的 `search/assets` 响应不返回 `fileSize`，列表大小列显示 `-`；
  部署时以实际下载/打包后的文件大小写入版本记录。
- 过滤在本地完成的原因：Nexus 全文检索的语义与界面提示的匹配规则不一致
  （分词、大小写、分隔符），本地过滤可保证「看到的规则 = 实际结果」。
- 路径无法解析出版本/文件名的条目会被跳过并记录日志，不会让整次查询失败。

### 匹配示例

归一化规则：`to_lowercase()` 后去掉 `-`、`_`、`.` 与空白，再做子串匹配；
前端 `src/components/Nexus/filter.ts` 与后端 `asset_matches_keyword` 使用同一规则。

| 查询 | 命中资产路径 | 说明 |
| --- | --- | --- |
| `abc-d` | `com/aseit/abcd/1/x.zip` | 查询归一化为 `abcd`，命中 |
| `ABCD` | `com/aseit/abc-d/1/x.zip` | 大小写 + 分隔符同时忽略 |
| `aseitMAGNET` | `aseit-magnet-usekit-dev-1.0.0` | 归一化为 `aseitmagnet`，命中 |
| `not-exist` | （空结果） | 无子串匹配时返回空列表 |

关键词默认填当前功能包 key，可在搜索框内直接修改：修改后立即按同一规则过滤已加载的
制品列表，无需重新请求 Nexus；清空关键词表示不限制关键词，只按路径前缀展示。

## 6. 失败时的提示与状态恢复

下载、解压、上传任一步失败都会：

- 中止本次部署，不写版本记录；
- 恢复按钮可点击状态（不会卡在 loading）；
- 提示具体原因，关键错误文本如下（均包含可定位信息，不 panic）：

| 场景 | 提示内容（片段） |
| --- | --- |
| 未配置地址/仓库 | `请先配置 Nexus（地址与仓库名不能为空）` |
| CA 证书读取/解析失败 | `读取 Nexus CA 证书失败: <路径>（<原因>）` / `解析 Nexus CA 证书失败: <路径>（…，需 PEM 或 DER 格式）` |
| 搜索 HTTP 失败 | `Nexus 资产查询失败: HTTP <code> <reason>（<响应体摘要>）` |
| 下载 HTTP 失败 | `下载 Nexus 制品失败: HTTP <code> <reason>（<响应体摘要>）` |
| 下载到空文件 | `下载的 Nexus 制品为空文件: <url>` |
| 不支持的压缩格式 | `不支持的压缩包格式: a.rar（仅支持 .tar、.tar.gz/.tgz、.zip）` |
| 路径层级不足 | 错误文本包含「路径」，如 `资产路径格式不正确: x.tar（应为 目录/版本/文件名 形式）` |
| 上传失败 | `上传解压目录到 static 桶失败（<格式>）: <原因>` / `上传 zip 包到 zip 桶失败: <原因>` |

下载制品的请求超时为 300 秒，适合几十 MB 级别的包；更大制品建议确认网络后重试。

## 7. 兼容性与约束

- 现有「本地上传文件夹 / 本地上传 ZIP / 回滚 / 复制 / 迁移」路径未改动；
  Nexus 部署只是把「解压后的目录」交给同一套上传与版本写入逻辑。
- 不新增后端服务，也不新增数据库；配置仍在 `AppConfig`，版本记录仍在 MinIO。
- 密码只在保存时加密落盘，读取时由 `ConfigService` 解密；匿名时保持空字符串。
- 临时下载与解压目录在命令结束时自动清理（成功或失败都会回收）。
- 权限不足时优先确认：仓库名是否正确、账号是否有该仓库的 browse/read 权限、
  Nexus 是否允许匿名访问 `/service/rest/v1/status`。
