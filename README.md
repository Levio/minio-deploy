# Frontend Deploy Tool

基于 Tauri + React 的前端部署管理工具，用于简化和规范化前端项目的部署流程。

## 项目架构

### 技术栈

- Frontend: React + TypeScript + Vite
- Backend: Rust (Tauri)
- 存储: MinIO
- 状态管理: Zustand
- UI 框架: Ant Design

### 系统架构

#### 前端架构 (React)

src/
├── components/ # 通用组件
│ ├── Environment/ # 环境配置相关组件
│ ├── Deployment/ # 部署相关组件
│ └── Statistics/ # 统计相关组件
├── pages/ # 页面组件
├── stores/ # 状态管理
├── services/ # API 服务
├── types/ # TypeScript 类型定义
└── utils/ # 工具函数

#### 后端架构 (Rust)

src-tauri/src/
├── commands/ # Tauri 命令处理
│ ├── config.rs # 配置相关命令
│ ├── deploy.rs # 部署相关命令
│ └── stats.rs # 统计相关命令
├── services/ # 业务逻辑服务
│ ├── minio.rs # MinIO 操作服务
│ ├── version.rs # 版本管理服务
│ └── logger.rs # 日志服务
└── models/ # 数据模型

### 核心功能模块

1. **配置管理模块**

   - 环境配置管理
   - MinIO 连接配置
   - 部署配置管理

2. **部署模块**

   - 文件上传管理（本地文件夹 / ZIP）
   - 从 Nexus 选取 Jenkins 已发布版本部署
   - 版本控制
   - 部署日志记录
   - ZIP 包管理

3. **环境管理模块**

   - 环境克隆
   - 版本回滚
   - 批量部署
   - 配置导入导出

4. **统计分析模块**
   - 版本信息统计
   - 部署日志查询
   - 环境对比分析

### 数据流设计

1. **配置数据**

   - 存储位置：本地配置文件
   - 格式：JSON
   - 加密：敏感信息 AES 加密

2. **版本信息**

   - 存储位置：MinIO + 本地缓存
   - 格式：JSON
   - 包含：版本号、部署时间、部署人、文件清单

3. **部署日志**
   - 存储位置：MinIO + 本地日志
   - 格式：结构化日志
   - 内容：操作类型、时间、结果、错误信息

### 安全设计

1. **认证授权**

   - MinIO 访问密钥管理
   - 环境访问控制

2. **数据安全**
   - 配置文件加密
   - 传输加密
   - 本地缓存安全

### 错误处理

1. **网络错误**

   - 自动重试机制
   - 断点续传
   - 错误状态恢复

2. **部署错误**
   - 自动回滚
   - 错误日志记录
   - 警告提示

## 从 Nexus 选取版本部署

除本地上传文件夹 / ZIP 外，工具支持直接从公司 Nexus 取 Jenkins 打包的制品部署，
无需先手工下载。完整说明见 [docs/NEXUS.md](docs/NEXUS.md)。

### 配置 Nexus

环境列表页右上角「Nexus 配置」按钮打开配置弹窗（页面顶部有「Nexus 已配置 /
Nexus 未配置」状态标签），字段如下：

- **Nexus 地址**：如 `https://nexus.xxx.cn`（不要带 `/service/rest` 等接口路径）
- **CA 证书路径**：可选。系统已信任公司 CA 时**留空即可**（走系统信任库）；未信任时
  填 PEM/DER 文件路径（如 `/Users/me/.tauri/aseit-root-ca.pem`），此时走 rustls 内置校验
- **用户名 / 密码**：可选，留空即匿名访问；密码由 `ConfigService` 以 AES-GCM 加密存储
- **高级选项（可选）**：仓库名（留空 = 跨仓库搜索，结果过多时填写可显著加速）、
  路径前缀（如 `com/aseit`，用于缩小搜索范围）

弹窗内「测试连接」会调用 `/service/rest/v1/status` 并返回明确结果，例如
`Nexus 连接成功（HTTP 200）`；失败时提示包含 HTTP 状态码（如
`Nexus 连接失败: HTTP 404 ...`）。

### 选取版本并部署

1. 在环境列表页对目标环境点击「升级功能包」，打开上传抽屉。
2. 点击抽屉内的「从 Nexus 选择版本」（未配置 Nexus 时提示「请先配置 Nexus」）。
3. 关键词默认填当前功能包 key（可修改），支持搜索 / 刷新；列表按 **分支/Tag** 筛选，
   再按 **版号**（文件名末段的构建号）选择：每行展示分支/Tag、版号、包名、文件名、大小、
   更新时间，最新版本在前。
4. 选中一条资产后确认：包名为当前功能包，版本默认取**分支-版号**（如 `main-2`、
   `v2.0.0-3`；样例 `...dev-1.0.0-45.tar` 为 `dev-45`），可手动修改，描述可选。
5. 确认后自动完成：下载到临时目录 → 解压（`.tar` / `.tar.gz` / `.tgz` / `.zip`）→
   上传解压目录到 `static` 桶并写 zip 到 `zip` 桶 → 写入版本记录与最新版本。
6. 部署来源记为 **Nexus**（`DeployAction::Nexus`，版本表格 Tag 显示「Nexus」）。

下载 / 解压 / 上传失败时会恢复按钮状态并提示具体原因（错误信息包含 HTTP 状态或失败原因，
不 panic）。搜索接口为 `/service/rest/v1/search/assets`：配置了仓库名时带
`repository=<repo>`，留空时跨仓库搜索（`format=raw`）；跟随 `continuationToken` 分页，
单页请求超时 15 秒、最多 60 页；Nexus 相关逻辑全部是 Tauri command，不引入新的后端服务。

### 搜索匹配规则

关键词过滤**不区分大小写**，并**忽略 `-`、`_`、`.`、空格等分隔符以及 `aseit` 片段**后
再做子串匹配，两个方向都成立（前端本地过滤与 Rust 侧过滤函数规则一致）。
搜索框默认关键词会从当前功能包 key 去掉开头的 `aseit`：`aseitusekit` → `usekit`、
`aseitui` → `ui`；人工输入带 `aseit` 的短语（如 `aseitusekit`、`aseit-ui`）同样能命中：

| 查询 | 命中路径 / 文本 | 原因 |
| --- | --- | --- |
| `abc-d` | `com/aseit/abcd/1/x.zip` | 归一化为 `abcd`，子串匹配 |
| `abcd` | `com/aseit/abc-d/1/x.zip` | 双向：查询与路径都归一化 |
| `aseitMAGNET` | `aseit-magnet-usekit-dev-1.0.0` | 同时忽略大小写与 `-` |
| `aseitusekit` | `aseit-magnet-usekit-dev-1.0.0` | 忽略 `aseit` 片段后为 `usekit`，命中 |
| `aseit-ui` | `aseit-magnet-ui-dev-1.0.0` | 忽略 `aseit` 后为 `ui`，命中 |
| `not-exist` | （无） | 不相关查询返回空列表 |

关键词默认填当前功能包 key（去掉开头的 `aseit`），可在搜索框手动修改；修改后立即按同一规则过滤已加载的
制品（无需重新请求 Nexus），清空关键词表示只按路径前缀展示。搜索时先按仓库（及路径
前缀）分页取回制品，再由前端与后端同一套归一化规则在本地过滤；刻意不把关键词作为
Nexus 的 `q` 参数，以免 Nexus 全文检索的分词规则破坏上述匹配语义。

### tar 制品路径示例

Nexus 上的典型 Jenkins 制品地址：

```text
https://nexus.xxx.cn/repository/aseit-magnet-usekit/com/aseit/aseit-magnet-usekit-dev-1.0.0/45/aseit-magnet-usekit-dev-1.0.0-45.tar
```

对应关系：仓库名为 `aseit-magnet-usekit`，路径前缀为 `com/aseit`，资产相对路径为
`com/aseit/aseit-magnet-usekit-dev-1.0.0/45/aseit-magnet-usekit-dev-1.0.0-45.tar`，
文件名为 `aseit-magnet-usekit-dev-1.0.0-45.tar`，解析结果为包名 `aseit-magnet-usekit`、
分支 `dev`、semver `1.0.0`、版号 `45`；部署版本号默认为 `dev-45`（分支-版号）。这条样例路径
能被「从 Nexus 选择版本」列表正确列出并选中。

## 开发指南

### 环境要求

- Node.js >= 16
- Rust >= 1.70
- pnpm

### 开发设置

```bash
# 安装依赖
pnpm install

# 开发模式
pnpm tauri dev

# 构建
pnpm tauri build
```

## 发版

推 tag 触发 GitHub Actions，自动构建 Windows、macOS、Linux 安装包，签名后发布到
GitHub Release（App 启动时据此静默更新，公开仓库无需 token）：

```bash
pnpm release:version 0.1.6   # 同步三处版本号
git add -A && git commit -m "chore: 发布 v0.1.6"
git push
git tag -a v0.1.6 -m "更新说明"
git push origin v0.1.6
```

- CI 与仓库 Secrets 说明：[docs/CI.md](docs/CI.md)
- 更新机制与排错：[docs/UPDATE.md](docs/UPDATE.md)
- Nexus 配置与使用说明：[docs/NEXUS.md](docs/NEXUS.md)
