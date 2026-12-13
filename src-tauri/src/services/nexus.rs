use std::future::Future;
use std::time::Duration;

use serde::Deserialize;

use crate::models::config::NexusConfig;
use crate::models::nexus::NexusAsset;

/// Nexus 资产搜索接口（与 Requirement 一致，命令层可 grep 到该常量）
pub const NEXUS_SEARCH_ASSETS_PATH: &str = "/service/rest/v1/search/assets";

/// 单次 HTTP 请求超时时间（秒）
pub const NEXUS_REQUEST_TIMEOUT_SECS: u64 = 15;

/// 分页上限，避免仓库异常返回无限 continuationToken 时无限拉取
pub const MAX_SEARCH_PAGES: usize = 20;

/// 从资产相对路径解析出的版本与文件名
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedAssetPath {
    /// 资产所在末级目录名，作为版本号，如 `45`
    pub version: String,
    /// 文件名，如 `aseit-magnet-usekit-dev-1.0.0-45.tar`
    pub file_name: String,
}

/// 解析 Nexus 资产相对路径。
///
/// 规则：最后一段是文件名，倒数第二段是版本目录，例如
/// `com/aseit/aseit-magnet-usekit-dev-1.0.0/45/aseit-magnet-usekit-dev-1.0.0-45.tar`
/// 解析出版本 `45`。路径层级不足时返回带「路径」字样的错误，避免调用方 panic。
pub fn parse_asset_version(path: &str) -> Result<ParsedAssetPath, String> {
    let normalized = path.trim().replace('\\', "/");
    let segments: Vec<&str> = normalized.split('/').filter(|s| !s.is_empty()).collect();

    if segments.len() < 2 {
        return Err(format!(
            "资产路径格式不正确: {}（应为 目录/版本/文件名 形式）",
            path
        ));
    }

    let file_name = segments[segments.len() - 1];
    let version = segments[segments.len() - 2];

    if file_name.is_empty() || version.is_empty() {
        return Err(format!(
            "资产路径格式不正确: {}（文件名或版本目录为空）",
            path
        ));
    }

    Ok(ParsedAssetPath {
        version: version.to_string(),
        file_name: file_name.to_string(),
    })
}

/// `parse_asset_version` 的兼容别名（历史调用方/单测沿用此名称）
pub fn parse_asset_path(path: &str) -> Result<ParsedAssetPath, String> {
    parse_asset_version(path)
}

/// Nexus search/assets 的原始响应
#[derive(Debug, Deserialize)]
struct NexusSearchResponse {
    #[serde(default)]
    items: Vec<NexusRawItem>,
    #[serde(default, rename = "continuationToken")]
    continuation_token: Option<String>,
}

/// Nexus search/assets 响应中的单条资产（只取需要的字段，其余忽略）
#[derive(Debug, Deserialize)]
struct NexusRawItem {
    #[serde(default)]
    path: String,
    #[serde(default, rename = "fileSize")]
    file_size: u64,
    #[serde(default, rename = "lastModified")]
    last_modified: Option<String>,
}

/// 解析一页 search/assets 响应（固定 JSON → 资产列表 + 下一页 token）。
///
/// 这是纯函数：不触网、不读写文件，便于单测逐字段断言 path / fileSize /
/// lastModified 的解析结果。路径无法解析出「版本/文件名」的条目会被跳过，
/// 而不是让整个列表失败；这样单个非 raw 资产不会破坏整次查询。
pub fn parse_search_assets(body: &str) -> Result<(Vec<NexusAsset>, Option<String>), String> {
    let response: NexusSearchResponse = if body.trim().is_empty() {
        NexusSearchResponse {
            items: Vec::new(),
            continuation_token: None,
        }
    } else {
        serde_json::from_str(body).map_err(|e| format!("解析 Nexus 资产列表响应失败: {}", e))?
    };

    let mut assets = Vec::with_capacity(response.items.len());
    for item in response.items {
        let path = item.path.trim();
        if path.is_empty() {
            continue;
        }
        let parsed = match parse_asset_path(path) {
            Ok(parsed) => parsed,
            Err(e) => {
                log::warn!("跳过无法解析路径的 Nexus 资产: {}", e);
                continue;
            }
        };
        assets.push(NexusAsset {
            file_name: parsed.file_name,
            path: path.to_string(),
            download_url: String::new(),
            size: item.file_size,
            last_modified: item.last_modified.unwrap_or_default(),
            version: parsed.version,
        });
    }

    let next_token = response
        .continuation_token
        .map(|token| token.trim().to_string())
        .filter(|token| !token.is_empty());

    Ok((assets, next_token))
}

/// 通用的分页收集：仅依赖「给定 token 返回一页 JSON 文本」的取数函数，
/// 便于单测在无网络环境下验证 continuationToken 与页数上限行为。
///
/// 语义：首轮传 `None`；只要响应里还有非空 continuationToken 就继续取下一页，
/// 一旦缺失即停止。`MAX_SEARCH_PAGES` 是硬上限，防止异常仓库无限翻页。
pub async fn fetch_all_assets<F, Fut>(mut fetch_page: F) -> Result<Vec<NexusAsset>, String>
where
    F: FnMut(Option<String>) -> Fut,
    Fut: Future<Output = Result<String, String>>,
{
    let mut assets = Vec::new();
    let mut token: Option<String> = None;
    let mut pages = 0usize;

    loop {
        if pages >= MAX_SEARCH_PAGES {
            return Err(format!(
                "Nexus 资产分页超过上限（{} 页），请缩小关键词或路径前缀后重试",
                MAX_SEARCH_PAGES
            ));
        }

        let body = fetch_page(token.clone()).await?;
        pages += 1;

        let (mut page_assets, next_token) = parse_search_assets(&body)?;
        assets.append(&mut page_assets);

        match next_token {
            Some(next) => token = Some(next),
            None => break,
        }
    }

    Ok(assets)
}

/// 仅允许 http/https 的 Nexus 地址，并去掉末尾 `/`
pub fn normalize_base_url(base_url: &str) -> Result<String, String> {
    let base = base_url.trim().trim_end_matches('/');
    if base.is_empty() {
        return Err("Nexus 地址不能为空，请先配置 Nexus".to_string());
    }
    if !(base.starts_with("http://") || base.starts_with("https://")) {
        return Err("Nexus 地址必须以 http:// 或 https:// 开头".to_string());
    }
    Ok(base.to_string())
}

/// 对查询参数做百分号编码（只保留 RFC 3986 unreserved 字符）
pub fn encode_query_value(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(*byte as char);
            }
            _ => encoded.push_str(&format!("%{:02X}", byte)),
        }
    }
    encoded
}

/// 对相对路径逐段编码，保留 `/` 分隔符
pub fn encode_path(path: &str) -> String {
    path.trim()
        .trim_matches('/')
        .split('/')
        .filter(|segment| !segment.is_empty())
        .map(encode_query_value)
        .collect::<Vec<_>>()
        .join("/")
}

/// 拼接 `/service/rest/v1/search/assets` 请求地址
pub fn build_search_url(
    base_url: &str,
    repository: &str,
    keyword: &str,
    continuation_token: Option<&str>,
) -> Result<String, String> {
    let base = normalize_base_url(base_url)?;
    let repository = repository.trim();
    if repository.is_empty() {
        return Err("Nexus 仓库名不能为空，请先配置 Nexus".to_string());
    }

    let mut url = format!(
        "{}{}?repository={}",
        base,
        NEXUS_SEARCH_ASSETS_PATH,
        encode_query_value(repository)
    );

    let keyword = keyword.trim();
    if !keyword.is_empty() {
        url.push_str("&q=");
        url.push_str(&encode_query_value(keyword));
    }

    if let Some(token) = continuation_token {
        let token = token.trim();
        if !token.is_empty() {
            url.push_str("&continuationToken=");
            url.push_str(&encode_query_value(token));
        }
    }

    Ok(url)
}

/// 按路径前缀过滤资产（前缀为空时不过滤）
pub fn filter_by_path_prefix(assets: &mut Vec<NexusAsset>, path_prefix: &str) {
    let prefix = path_prefix.trim().trim_matches('/');
    if prefix.is_empty() {
        return;
    }
    let with_slash = format!("{}/", prefix);
    assets.retain(|asset| asset.path == prefix || asset.path.starts_with(&with_slash));
}

/// 归一化搜索文本：统一小写并去掉分隔符（`-`、`_`、`.`、空白）。
///
/// 这样 `abc-d` 归一化为 `abcd`，`ABC_D` 归一化为 `abcd`，
/// 使「忽略大小写与分隔符」的子串匹配成为可能。
pub fn normalize_search_text(value: &str) -> String {
    value
        .chars()
        .flat_map(|ch| ch.to_lowercase())
        .filter(|ch| !ch.is_whitespace() && !matches!(*ch, '-' | '_' | '.'))
        .collect()
}

/// 判断单个资产是否命中关键词：对路径、文件名、版本号做归一化子串匹配。
///
/// 关键词为空时视为不限制（返回 `true`），方便「默认填功能包 key、用户清空即看全部」。
pub fn asset_matches_keyword(asset: &NexusAsset, keyword: &str) -> bool {
    let needle = normalize_search_text(keyword);
    if needle.is_empty() {
        return true;
    }

    [
        asset.path.as_str(),
        asset.file_name.as_str(),
        asset.version.as_str(),
    ]
    .iter()
    .any(|candidate| normalize_search_text(candidate).contains(&needle))
}

/// 按关键词过滤资产（纯函数，不触网），保持输入顺序。
///
/// 规则：不区分大小写 + 忽略 `-` / `_` / `.` / 空白后做子串匹配，
/// 因此查询 `abc-d` 能命中 `abcd`，查询 `abcd` 也能命中 `abc-d`（双向）。
pub fn filter_assets(assets: &[NexusAsset], keyword: &str) -> Vec<NexusAsset> {
    assets
        .iter()
        .filter(|asset| asset_matches_keyword(asset, keyword))
        .cloned()
        .collect()
}

/// Nexus 资产查询客户端
pub struct NexusService {
    config: NexusConfig,
    client: reqwest::Client,
}

impl NexusService {
    pub fn new(config: &NexusConfig) -> Result<Self, String> {
        normalize_base_url(&config.base_url)?;
        if config.repository.trim().is_empty() {
            return Err("Nexus 仓库名不能为空，请先配置 Nexus".to_string());
        }

        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(NEXUS_REQUEST_TIMEOUT_SECS))
            .build()
            .map_err(|e| format!("创建 Nexus HTTP 客户端失败: {}", e))?;

        Ok(Self {
            config: config.clone(),
            client,
        })
    }

    /// 拉取一页 search/assets 响应文本；HTTP 非 2xx 时返回包含状态码的错误
    async fn fetch_search_page(
        client: &reqwest::Client,
        config: &NexusConfig,
        keyword: &str,
        continuation_token: Option<&str>,
    ) -> Result<String, String> {
        let url = build_search_url(
            &config.base_url,
            &config.repository,
            keyword,
            continuation_token,
        )?;

        let mut request = client.get(&url);
        if !config.username.trim().is_empty() {
            request = request.basic_auth(&config.username, Some(&config.password));
        }

        let response = request
            .send()
            .await
            .map_err(|e| format!("请求 Nexus 资产列表失败: {}（{}）", url, e))?;

        let status = response.status();
        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            let detail: String = body.chars().take(200).collect();
            return Err(format!(
                "Nexus 资产查询失败: HTTP {} {}（{}）",
                status.as_u16(),
                status.canonical_reason().unwrap_or(""),
                detail.trim()
            ));
        }

        response
            .text()
            .await
            .map_err(|e| format!("读取 Nexus 资产列表响应失败: {}", e))
    }

    /// 搜索资产：跟随 continuationToken 分页（受单次请求超时与页数上限约束），
    /// 结果按可选路径前缀与关键词在本地过滤。
    ///
    /// 注意：这里刻意不把关键词作为 Nexus 的 `q` 参数上传。Nexus 的全文搜索
    /// 有自己的分词规则，无法保证「忽略大小写与 `-`/`_`/`.`/空格」的匹配语义
    /// （例如 `abc-d` 搜不到 `abcd`）；因此先按仓库分页取全量，再用纯函数
    /// [`filter_assets`] 在本地做归一化子串过滤，保证搜索结果与搜索规则一致。
    pub async fn search_assets(&self, keyword: &str) -> Result<Vec<NexusAsset>, String> {
        let client = self.client.clone();
        let config = self.config.clone();

        let mut assets = fetch_all_assets(move |token| {
            let client = client.clone();
            let config = config.clone();
            async move { Self::fetch_search_page(&client, &config, "", token.as_deref()).await }
        })
        .await?;

        filter_by_path_prefix(&mut assets, &self.config.path_prefix);

        Ok(filter_assets(&assets, keyword))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    const SAMPLE_PATH: &str =
        "com/aseit/aseit-magnet-usekit-dev-1.0.0/45/aseit-magnet-usekit-dev-1.0.0-45.tar";

    /// [T-3-a1] 样例 tar 路径 → 版本 45 + 文件名；`x.tar` → Err 且含「路径」
    #[test]
    fn nexus_parse_asset_version() {
        let parsed = parse_asset_version(SAMPLE_PATH).expect("样例资产路径必须能解析");
        assert_eq!(parsed.version, "45");
        assert_eq!(parsed.file_name, "aseit-magnet-usekit-dev-1.0.0-45.tar");

        let err = parse_asset_version("x.tar").unwrap_err();
        assert!(
            err.contains("路径"),
            "错误文本应包含「路径」，实际: {}",
            err
        );
    }

    #[test]
    fn parse_asset_path_extracts_version_and_file_name() {
        let parsed = parse_asset_path(SAMPLE_PATH).unwrap();
        assert_eq!(parsed.version, "45");
        assert_eq!(parsed.file_name, "aseit-magnet-usekit-dev-1.0.0-45.tar");
    }

    #[test]
    fn parse_asset_path_rejects_path_without_version_directory() {
        let err = parse_asset_path("x.tar").unwrap_err();
        assert!(err.contains("路径"), "err = {}", err);
    }

    // 2 条 item 的固定响应，用于断言 path / fileSize / lastModified 逐字段解析
    const TWO_ITEM_RESPONSE: &str = r#"{
        "items": [
            {
                "path": "com/aseit/aseit-magnet-usekit-dev-1.0.0/45/aseit-magnet-usekit-dev-1.0.0-45.tar",
                "fileSize": 1048576,
                "lastModified": "2026-01-02T03:04:05.000+00:00"
            },
            {
                "path": "com/aseit/aseit-magnet-usekit-dev-1.0.0/46/aseit-magnet-usekit-dev-1.0.0-46.tar",
                "fileSize": 2097152,
                "lastModified": "2026-01-03T03:04:05.000+00:00"
            }
        ]
    }"#;

    #[test]
    fn parse_search_assets_extracts_all_fields() {
        let (assets, next_token) = parse_search_assets(TWO_ITEM_RESPONSE).unwrap();
        assert!(next_token.is_none());
        assert_eq!(assets.len(), 2);

        assert_eq!(assets[0].path, SAMPLE_PATH);
        assert_eq!(assets[0].file_name, "aseit-magnet-usekit-dev-1.0.0-45.tar");
        assert_eq!(assets[0].version, "45");
        assert_eq!(assets[0].size, 1048576);
        assert_eq!(assets[0].last_modified, "2026-01-02T03:04:05.000+00:00");

        assert_eq!(
            assets[1].path,
            "com/aseit/aseit-magnet-usekit-dev-1.0.0/46/aseit-magnet-usekit-dev-1.0.0-46.tar"
        );
        assert_eq!(assets[1].file_name, "aseit-magnet-usekit-dev-1.0.0-46.tar");
        assert_eq!(assets[1].version, "46");
        assert_eq!(assets[1].size, 2097152);
        assert_eq!(assets[1].last_modified, "2026-01-03T03:04:05.000+00:00");
    }

    #[tokio::test]
    async fn collect_assets_requests_single_page_when_token_missing() {
        let calls = Rc::new(Cell::new(0usize));
        let calls_handle = Rc::clone(&calls);

        let assets = fetch_all_assets(move |_token| {
            let calls = Rc::clone(&calls_handle);
            async move {
                calls.set(calls.get() + 1);
                Ok(TWO_ITEM_RESPONSE.to_string())
            }
        })
        .await
        .unwrap();

        assert_eq!(calls.get(), 1);
        assert_eq!(assets.len(), 2);
    }

    #[tokio::test]
    async fn collect_assets_requests_next_page_when_token_present() {
        let requested_tokens: Rc<RefCell<Vec<Option<String>>>> = Rc::new(RefCell::new(Vec::new()));
        let tokens_handle = Rc::clone(&requested_tokens);

        let assets = fetch_all_assets(move |token| {
            let tokens = Rc::clone(&tokens_handle);
            async move {
                tokens.borrow_mut().push(token.clone());
                match token.as_deref() {
                    None => Ok(r#"{
                        "items": [{"path": "com/aseit/demo/45/one.tar", "fileSize": 1, "lastModified": "t1"}],
                        "continuationToken": "next-page-token"
                    }"#
                    .to_string()),
                    Some("next-page-token") => Ok(r#"{
                        "items": [{"path": "com/aseit/demo/46/two.tar", "fileSize": 2, "lastModified": "t2"}]
                    }"#
                    .to_string()),
                    Some(other) => Err(format!("unexpected token: {}", other)),
                }
            }
        })
        .await
        .unwrap();

        assert_eq!(
            *requested_tokens.borrow(),
            vec![None, Some("next-page-token".to_string())]
        );
        assert_eq!(assets.len(), 2);
        assert_eq!(assets[0].version, "45");
        assert_eq!(assets[1].version, "46");
    }

    #[tokio::test]
    async fn collect_assets_stops_at_page_limit() {
        let calls = Rc::new(Cell::new(0usize));
        let calls_handle = Rc::clone(&calls);

        let err = fetch_all_assets(move |_token| {
            let calls = Rc::clone(&calls_handle);
            async move {
                calls.set(calls.get() + 1);
                Ok(r#"{
                    "items": [{"path": "com/aseit/demo/45/one.tar", "fileSize": 1, "lastModified": "t1"}],
                    "continuationToken": "keep-going"
                }"#
                .to_string())
            }
        })
        .await
        .unwrap_err();

        assert!(err.contains("上限"), "err = {}", err);
        assert_eq!(calls.get(), MAX_SEARCH_PAGES);
    }

    #[test]
    fn build_search_url_uses_search_assets_endpoint_and_encodes_keyword() {
        let url = build_search_url(
            "https://nexus.xxx.cn/",
            "aseit-magnet-usekit",
            "aseitusekit 中文",
            None,
        )
        .unwrap();

        assert!(url.starts_with(
            "https://nexus.xxx.cn/service/rest/v1/search/assets?repository=aseit-magnet-usekit"
        ));
        assert!(url.contains("q=aseitusekit%20%E4%B8%AD%E6%96%87"));
        assert!(!url.contains("continuationToken"));
    }

    #[test]
    fn build_search_url_appends_continuation_token() {
        let url = build_search_url(
            "https://nexus.xxx.cn",
            "aseit-magnet-usekit",
            "",
            Some("token-1"),
        )
        .unwrap();
        assert!(url.ends_with("&continuationToken=token-1"));
        assert!(!url.contains("q="));
    }

    #[test]
    fn build_search_url_rejects_invalid_base_url() {
        let err = build_search_url("nexus.xxx.cn", "repo", "", None).unwrap_err();
        assert!(err.contains("http:// 或 https://"), "err = {}", err);
    }

    #[test]
    fn filter_by_path_prefix_keeps_only_matching_assets() {
        let (mut assets, _) = parse_search_assets(TWO_ITEM_RESPONSE).unwrap();
        filter_by_path_prefix(&mut assets, "com/aseit/");
        assert_eq!(assets.len(), 2);

        filter_by_path_prefix(&mut assets, "com/other");
        assert!(assets.is_empty());
    }

    // ===== T-2：资产搜索分页（continuationToken / 页数上限）与关键词过滤 =====

    /// 固定 JSON：2 个 items，path / fileSize / lastModified 均为字面量，
    /// 供 `nexus_parse_search_assets` 逐字段断言。
    const TWO_ITEM_SEARCH_RESPONSE: &str = r#"{
        "items": [
            {
                "path": "com/aseit/aseit-magnet-usekit-dev-1.0.0/45/a.tar",
                "fileSize": 1024,
                "lastModified": "2026-01-02T03:04:05.000+00:00"
            },
            {
                "path": "com/aseit/aseit-magnet-usekit-dev-1.0.0/46/b.tar",
                "fileSize": 2048,
                "lastModified": "2026-01-03T03:04:05.000+00:00"
            }
        ]
    }"#;

    /// [T-2-a1] 固定 JSON → parse_search_assets 返回 2 条记录，字段逐项相等。
    #[test]
    fn nexus_parse_search_assets() {
        let (assets, next_token) = parse_search_assets(TWO_ITEM_SEARCH_RESPONSE)
            .expect("固定 JSON 必须能被 parse_search_assets 解析");

        assert!(
            next_token.is_none(),
            "响应里没有 continuationToken 时不应返回 token"
        );
        assert_eq!(assets.len(), 2);

        assert_eq!(
            assets[0].path,
            "com/aseit/aseit-magnet-usekit-dev-1.0.0/45/a.tar"
        );
        assert_eq!(assets[0].file_name, "a.tar");
        assert_eq!(assets[0].size, 1024);
        assert_eq!(assets[0].last_modified, "2026-01-02T03:04:05.000+00:00");
        assert_eq!(assets[0].version, "45");

        assert_eq!(
            assets[1].path,
            "com/aseit/aseit-magnet-usekit-dev-1.0.0/46/b.tar"
        );
        assert_eq!(assets[1].file_name, "b.tar");
        assert_eq!(assets[1].size, 2048);
        assert_eq!(assets[1].last_modified, "2026-01-03T03:04:05.000+00:00");
        assert_eq!(assets[1].version, "46");
    }

    /// [T-2-a2] 第一页带 continuationToken、第二页缺失 → 恰好请求 2 次后停止。
    #[tokio::test]
    async fn nexus_pagination_stops_without_token() {
        const PAGE_ONE: &str = r#"{
            "items": [{
                "path": "com/aseit/aseit-magnet-usekit-dev-1.0.0/45/a.tar",
                "fileSize": 1024,
                "lastModified": "2026-01-02T03:04:05.000+00:00"
            }],
            "continuationToken": "next-1"
        }"#;
        const PAGE_TWO: &str = r#"{
            "items": [{
                "path": "com/aseit/aseit-magnet-usekit-dev-1.0.0/46/b.tar",
                "fileSize": 2048,
                "lastModified": "2026-01-03T03:04:05.000+00:00"
            }]
        }"#;

        let calls = Rc::new(Cell::new(0usize));
        let tokens: Rc<RefCell<Vec<Option<String>>>> = Rc::new(RefCell::new(Vec::new()));
        let calls_handle = Rc::clone(&calls);
        let tokens_handle = Rc::clone(&tokens);

        let assets = fetch_all_assets(move |token| {
            let calls = Rc::clone(&calls_handle);
            let tokens = Rc::clone(&tokens_handle);
            async move {
                calls.set(calls.get() + 1);
                tokens.borrow_mut().push(token.clone());
                match token.as_deref() {
                    None => Ok(PAGE_ONE.to_string()),
                    Some("next-1") => Ok(PAGE_TWO.to_string()),
                    Some(other) => Err(format!("unexpected continuationToken: {}", other)),
                }
            }
        })
        .await
        .expect("两页都成功时应正常返回，不应触发页数上限或超时");

        assert_eq!(
            calls.get(),
            2,
            "第一页带 token、第二页缺 token，应恰好请求 2 次"
        );
        assert_eq!(
            *tokens.borrow(),
            vec![None, Some("next-1".to_string())],
            "第一次不带 token，第二次必须带上一页返回的 next-1"
        );
        assert_eq!(assets.len(), 2);
        assert_eq!(assets[0].version, "45");
        assert_eq!(assets[1].version, "46");
    }

    /// 用路径构造测试资产（版本/文件名走真实解析函数）。
    fn asset_for(path: &str) -> NexusAsset {
        let parsed = parse_asset_path(path).expect("测试路径应能解析出版本与文件名");
        NexusAsset {
            file_name: parsed.file_name,
            path: path.to_string(),
            download_url: String::new(),
            size: 0,
            last_modified: String::new(),
            version: parsed.version,
        }
    }

    /// [T-2-a3] 关键词过滤：忽略大小写与分隔符的归一化子串匹配，双向命中。
    #[test]
    fn nexus_keyword_filter() {
        // ① 查询带分隔符 "abc-d" → 命中去分隔符路径 ".../abcd/..."
        let abcd_asset = vec![asset_for("com/aseit/abcd/1/x.zip")];
        let hits = filter_assets(&abcd_asset, "abc-d");
        assert_eq!(hits.len(), 1, "abc-d 应命中 abcd 路径");
        assert_eq!(hits[0].path, "com/aseit/abcd/1/x.zip");
        assert!(asset_matches_keyword(&abcd_asset[0], "abc-d"));

        // ② 查询 "ABCD"（大写无分隔符）→ 命中带分隔符路径 ".../abc-d/..."
        let dashed_asset = vec![asset_for("com/aseit/abc-d/1/x.zip")];
        let hits = filter_assets(&dashed_asset, "ABCD");
        assert_eq!(hits.len(), 1, "ABCD 应命中 abc-d 路径");
        assert_eq!(hits[0].path, "com/aseit/abc-d/1/x.zip");

        // ③ 反向：查询 "abcd" → 同样命中 ".../abc-d/..."
        let hits = filter_assets(&dashed_asset, "abcd");
        assert_eq!(hits.len(), 1, "abcd 应反向命中 abc-d 路径");

        // ④ 查询 "aseitMAGNET" → 命中 aseit-magnet-usekit-dev-1.0.0 资产
        let magnet_asset = vec![asset_for(
            "com/aseit/aseit-magnet-usekit-dev-1.0.0/45/aseit-magnet-usekit-dev-1.0.0-45.tar",
        )];
        let hits = filter_assets(&magnet_asset, "aseitMAGNET");
        assert_eq!(hits.len(), 1, "aseitMAGNET 应命中 aseit-magnet-* 资产");
        assert_eq!(hits[0].version, "45");

        // ⑤ 无关查询返回空集合
        let all = vec![
            asset_for("com/aseit/abcd/1/x.zip"),
            asset_for("com/aseit/abc-d/1/x.zip"),
            asset_for(
                "com/aseit/aseit-magnet-usekit-dev-1.0.0/45/aseit-magnet-usekit-dev-1.0.0-45.tar",
            ),
        ];
        assert!(
            filter_assets(&all, "zzz").is_empty(),
            "无关关键词必须返回空集合"
        );

        // ⑥ 空关键词不过滤（用户清空搜索框时展示全部）
        assert_eq!(filter_assets(&all, "   ").len(), all.len());
    }
}
