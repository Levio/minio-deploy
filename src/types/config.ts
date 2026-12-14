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
