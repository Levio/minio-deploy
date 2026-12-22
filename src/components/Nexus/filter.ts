import type { NexusAsset } from "@/types/nexus";

/**
 * 归一化搜索文本：统一小写、去掉分隔符（`-`、`_`、`.`）与空白，并忽略 `aseit` 片段。
 *
 * 与后端 `services/nexus.rs` 中的 `normalize_search_text` 规则保持一致，
 * 保证「搜索框即时过滤」与「Nexus 搜索命令过滤」得到相同结果。
 * 例：`aseit-magnet-usekit` → `magnetusekit`；`aseitusekit` → `usekit`；`aseit-ui` → `ui`。
 */
export const normalizeNexusKeyword = (value: string): string =>
  (value || "")
    .toLowerCase()
    .replace(/[\s\-_.]/g, "")
    .replace(/aseit/g, "");

/**
 * 从功能包 key 推导搜索框默认关键词：去掉开头的 `aseit`（不区分大小写）。
 * 例：`aseitusekit` → `usekit`，`aseitui` → `ui`。
 */
export const defaultNexusKeyword = (packageName: string): string =>
  (packageName || "").trim().replace(/^aseit(?:[-_.\s]+)?/i, "");

/**
 * 判断单个制品是否命中关键词：路径、文件名、版本号任一归一化后包含关键词即命中。
 * 关键词为空时视为不限制（返回 true），方便用户清空搜索框查看全部制品。
 */
export const matchesNexusKeyword = (
  asset: Pick<NexusAsset, "path" | "file_name" | "version" | "branch" | "package_name">,
  keyword: string
): boolean => {
  const needle = normalizeNexusKeyword(keyword);
  if (!needle) {
    return true;
  }
  return [
    asset.path,
    asset.file_name,
    asset.version,
    asset.branch,
    asset.package_name,
  ].some((candidate) => normalizeNexusKeyword(candidate).includes(needle));
};

/**
 * 按关键词过滤制品（纯函数，不触网）。
 *
 * 规则：不区分大小写 + 忽略 `-` / `_` / `.` / 空白后做子串匹配，
 * 因此查询 `abc-d` 能命中 `abcd`，查询 `abcd` 也能命中 `abc-d`（双向）。
 */
export const filterNexusAssets = (
  assets: NexusAsset[],
  keyword: string
): NexusAsset[] => assets.filter((asset) => matchesNexusKeyword(asset, keyword));
