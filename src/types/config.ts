export interface MinioConfig {
  host: string;
  port: number;
  access_key: string;
  secret_key: string;
  bucket: string;
  /** 桶内目录，用于区分环境（如 local / dev / prd），留空表示桶根目录 */
  prefix?: string;
  region?: string;
  use_ssl: boolean;
}

export interface EnvironmentConfig {
  id: string;
  name: string;
  minio: MinioConfig;
  description?: string;
  created_at: string;
  updated_at: string;
}

export interface Pkg {
  name: string;
  name_cn: string;
}

/** Nexus 配置：用于从 Nexus 选取 Jenkins 已发布的版本 */
export interface NexusConfig {
  /** Nexus 地址，如 https://nexus.xxx.cn */
  base_url: string;
  /** 仓库名，如 aseit-magnet-usekit */
  repository: string;
  /** 可选路径前缀，如 com/aseit */
  path_prefix: string;
  /** 可选：内部 CA 证书文件路径（PEM/DER），留空使用系统信任库 */
  ca_cert_path: string;
  /** 可选用户名，留空表示匿名 */
  username: string;
  /** 可选密码，留空表示匿名；后端落盘时 AES-GCM 加密 */
  password: string;
}

export interface AppConfig {
  version?: string;
  environments: Record<string, EnvironmentConfig>;
  default_environment?: string;
  auto_backup?: boolean;
  log_level?: string;
  pkgs: Pkg[];
  nexus?: NexusConfig;
}

export interface ValidationResult {
  valid: boolean;
  errors: string[];
}

/** 环境导出文件（.json）的顶层格式标识。 */
export const ENV_EXPORT_FORMAT = "frontend-deploy-env-export";
/** 环境导出文件当前版本。 */
export const ENV_EXPORT_VERSION = 1;

/**
 * 环境导出文件的顶层结构。
 * `environments[*].minio.secret_key` 为明文（便于换机直接导入），落盘配置仍加密存储。
 */
export interface EnvironmentExportPayload {
  format: string;
  version: number;
  exported_at: string;
  environments: EnvironmentConfig[];
}

/** 导入预览中与现有环境冲突（minio.host + minio.port 完全相同）的一条记录。 */
export interface ImportConflict {
  imported: EnvironmentConfig;
  existing: EnvironmentConfig;
}

/** 导入预览中校验失败、不会导入的环境及原因。 */
export interface InvalidImportEnvironment {
  /** 在导入 JSON 环境数组中的下标，便于前端定位。 */
  index: number;
  name: string;
  host: string;
  port: number;
  reason: string;
}

/** 导入预览：只解析/校验/冲突检测，不写配置。字段与后端 ImportPreview 对应。 */
export interface ImportPreview {
  /** 可直接新增的环境。 */
  environments: EnvironmentConfig[];
  /** 与现有环境主机+端口相同的环境。 */
  conflicts: ImportConflict[];
  /** 校验失败、不会导入的环境。 */
  invalid: InvalidImportEnvironment[];
}

/** 一次导入的执行结果，用于前端提示。字段与后端 ImportResult 对应。 */
export interface ImportResult {
  added: number;
  overwritten: number;
  skipped: number;
}
