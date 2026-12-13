import { DeployAction } from "@/types/deploy";

export const DeployActionMap: Record<DeployAction, string> = {
  Upload: "升级",
  Rollback: "回滚",
  Copy: "迁移",
  Delete: "卸载",
  Nexus: "Nexus",
};
