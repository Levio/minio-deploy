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
export interface AppConfig {
  version?: string;
  environments: Record<string, EnvironmentConfig>;
  default_environment?: string;
  auto_backup?: boolean;
  log_level?: string;
  pkgs: Pkg[];
}

export interface ValidationResult {
  valid: boolean;
  errors: string[];
}
