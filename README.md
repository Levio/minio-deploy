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

   - 文件上传管理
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

推 tag 触发 GitHub Actions，自动构建 Windows NSIS 安装包与 macOS 包，签名后发布到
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
