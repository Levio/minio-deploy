export interface DeployVersion {
  version: string;
  package_name: string;
  deploy_time: string;
  deploy_user: string;
  action: DeployAction;
  file_hash: string;
  file_size: number;
  description?: string;
}

export type DeployAction =
  | "Upload"
  | "Rollback"
  | "Copy"
  | "Delete"
  | "Nexus";
export type DeployStatus = "Pending" | "Processing" | "Success" | "Failed";

export interface EnvironmentVersions {
  env_id: string;
  env_name: string;
  packages: Record<string, DeployVersion>;
  last_updated: string;
}

export interface UploadProgress {
  total: number;
  uploaded: number;
  percentage: number;
  speed: string;
}
