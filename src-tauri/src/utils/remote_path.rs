//! MinIO 对象 key（远程路径前缀）相关的工具函数
//!
//! 约定：
//! - 内部统一使用 **不带首尾斜杠** 的相对目录，例如 `dev`、`dev/base`
//! - 空字符串表示桶的根目录
//! - 拼接得到的对象 key 统一以 `/` 开头，例如 `/dev/base/index.html`

/// 拆分目录段：同时支持 `/` 与 `\` 分隔，自动忽略首尾斜杠与空段
fn split_segments(raw: &str) -> Vec<&str> {
    raw.split(['/', '\\'])
        .map(|s| s.trim())
        .filter(|s| !s.is_empty() && *s != ".")
        .collect()
}

/// 将用户输入的目录规范化为不带首尾斜杠的相对目录
///
/// - `""`、`"/"`、`"//"` → `""`（根目录）
/// - `"/dev/"`、`"dev"`、`"\\dev\\"` → `"dev"`
/// - `"//dev//base/"` → `"dev/base"`
pub fn normalize_prefix(raw: &str) -> String {
    split_segments(raw).join("/")
}

/// 校验用户输入的目录是否合法，返回规范化后的结果
pub fn validate_prefix(raw: &str) -> Result<String, String> {
    let prefix = normalize_prefix(raw);
    if prefix.is_empty() {
        return Ok(prefix);
    }
    if prefix.chars().count() > 512 {
        return Err("目录层级过长，最多 512 个字符".to_string());
    }
    if let Some(bad) = prefix.chars().find(|c| {
        c.is_control() || matches!(c, '*' | '?' | '"' | '<' | '>' | '|' | ':')
    }) {
        return Err(format!("目录中包含非法字符: '{}'", bad));
    }
    if prefix.split('/').any(|seg| seg == "..") {
        return Err("目录中不允许包含 '..'".to_string());
    }
    Ok(prefix)
}

/// 由多个目录段拼接出对象 key（以 `/` 开头，自动去重斜杠）
///
/// - `join_key(&["", "base", "index.html"])` → `/base/index.html`
/// - `join_key(&["dev", "base"])` → `/dev/base`
/// - `join_key(&["dev/", "/base/"])` → `/dev/base`
pub fn join_key(parts: &[&str]) -> String {
    let segs: Vec<&str> = parts
        .iter()
        .flat_map(|part| split_segments(part))
        .collect();
    if segs.is_empty() {
        return "/".to_string();
    }
    format!("/{}", segs.join("/"))
}

/// 确保前缀以 `/` 结尾，便于通过 `list` 精确匹配「目录」而不是同名文件
pub fn ensure_trailing_slash(prefix: &str) -> String {
    let p = normalize_prefix(prefix);
    if p.is_empty() {
        String::new()
    } else {
        format!("{}/", p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_handles_slashes() {
        assert_eq!(normalize_prefix(""), "");
        assert_eq!(normalize_prefix("/"), "");
        assert_eq!(normalize_prefix("///"), "");
        assert_eq!(normalize_prefix("dev"), "dev");
        assert_eq!(normalize_prefix("/dev/"), "dev");
        assert_eq!(normalize_prefix("\\dev\\base\\"), "dev/base");
        assert_eq!(normalize_prefix("//dev//base//"), "dev/base");
        assert_eq!(normalize_prefix("./dev/./base"), "dev/base");
    }

    #[test]
    fn validate_rejects_bad_prefix() {
        assert!(validate_prefix("dev").is_ok());
        assert!(validate_prefix("dev/base").is_ok());
        assert!(validate_prefix("../dev").is_err());
        assert!(validate_prefix("dev/../../etc").is_err());
        assert!(validate_prefix("dev:*").is_err());
    }

    #[test]
    fn join_key_builds_clean_paths() {
        assert_eq!(join_key(&["", "base", "index.html"]), "/base/index.html");
        assert_eq!(join_key(&["dev", "base"]), "/dev/base");
        assert_eq!(join_key(&["dev/", "/base/"]), "/dev/base");
        assert_eq!(join_key(&["", ""]), "/");
        assert_eq!(join_key(&["/dev/base/", "", ""]), "/dev/base");
    }

    #[test]
    fn ensure_trailing_slash_works() {
        assert_eq!(ensure_trailing_slash(""), "");
        assert_eq!(ensure_trailing_slash("/"), "");
        assert_eq!(ensure_trailing_slash("dev"), "dev/");
        assert_eq!(ensure_trailing_slash("/dev/"), "dev/");
    }
}
