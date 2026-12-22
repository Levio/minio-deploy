use std::future::Future;
use std::path::Path;
use std::time::Duration;

use serde::Deserialize;

use crate::models::config::NexusConfig;
use crate::models::nexus::NexusAsset;
use crate::utils::archive;

/// Nexus 资产搜索接口（与 Requirement 一致，命令层可 grep 到该常量）
pub const NEXUS_SEARCH_ASSETS_PATH: &str = "/service/rest/v1/search/assets";

/// 单次 HTTP 请求超时时间（秒）
pub const NEXUS_REQUEST_TIMEOUT_SECS: u64 = 15;

/// 分页上限，避免仓库异常返回无限 continuationToken 时无限拉取。
/// 未配置仓库名时是跨仓库搜索，结果更多，因此上限放宽到 60 页（约 3000 条）；
/// 触顶时给出「填写仓库名/路径前缀」的明确提示。
pub const MAX_SEARCH_PAGES: usize = 60;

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


/// 从制品文件名解析出的包名 / 分支 / 版号信息。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ArtifactName {
    pub package_name: String,
    pub branch: String,
    pub semver: String,
    pub build: String,
}

/// 去掉压缩包扩展名（大小写不敏感），返回文件名主体。
fn strip_archive_extension(file_name: &str) -> String {
    let lower = file_name.to_ascii_lowercase();
    for ext in [".tar.gz", ".tgz", ".tar", ".zip"] {
        if lower.ends_with(ext) {
            return file_name[..file_name.len() - ext.len()].to_string();
        }
    }
    file_name.to_string()
}

fn is_build_token(token: &str) -> bool {
    !token.is_empty() && token.chars().all(|ch| ch.is_ascii_digit())
}

/// 仅把形如 `1.0.0` / `2.0` 的分段数字视为 semver，单个数字留给 build。
fn is_semver_token(token: &str) -> bool {
    let mut segments = 0usize;
    for part in token.split('.') {
        if part.is_empty() || !part.chars().all(|ch| ch.is_ascii_digit()) {
            return false;
        }
        segments += 1;
    }
    segments >= 2
}

/// 拆分文件名主体：`<包名>-<分支>-<semver>-<build>.<ext>`
/// 返回（包名+分支的 token 列表, semver, build）。
fn split_artifact_tokens(file_name: &str) -> (Vec<String>, String, String) {
    let stem = strip_archive_extension(file_name);
    let mut tokens: Vec<String> = stem
        .split('-')
        .map(|token| token.trim().to_string())
        .filter(|token| !token.is_empty())
        .collect();

    let build = if tokens.last().map(|token| is_build_token(token)).unwrap_or(false) {
        tokens.pop().unwrap_or_default()
    } else {
        String::new()
    };
    let semver = if tokens.last().map(|token| is_semver_token(token)).unwrap_or(false) {
        tokens.pop().unwrap_or_default()
    } else {
        String::new()
    };

    (tokens, semver, build)
}

/// 把分支/Tag 与版号拼成部署版本号：`main` + `2` → `main-2`。
///
/// 分支为空只用版号；版号为空只用分支；两者皆空返回空串。
pub fn compose_deploy_version(branch: &str, build: &str) -> String {
    let branch = branch.trim();
    let build = build.trim();
    match (branch.is_empty(), build.is_empty()) {
        (true, true) => String::new(),
        (true, false) => build.to_string(),
        (false, true) => branch.to_string(),
        (false, false) => format!("{}-{}", branch, build),
    }
}

/// 从制品文件名推断「分支-版号」，如 `...main-1.0.0-2.tar` → `main-2`。
///
/// `version_dir_parent` 是资产路径中「版本目录」的父目录名：文件名去掉
/// semver/版号后的剩余部分与它相同时，说明文件名里没有分支
/// （如 `.../aseit-magnet-usekit/7/aseit-magnet-usekit-7.tar` → `7`）。
/// 解析不出版号（无纯数字末段）时返回 `None`，调用方回退到路径末级目录。
pub fn deploy_version_from_file_name(
    file_name: &str,
    version_dir_parent: Option<&str>,
) -> Option<String> {
    let (tokens, _semver, build) = split_artifact_tokens(file_name);
    if build.is_empty() || tokens.is_empty() {
        return None;
    }

    let parent = version_dir_parent.unwrap_or("").trim();
    let tokens_joined = tokens.join("-");
    let no_branch = !parent.is_empty() && parent.eq_ignore_ascii_case(&tokens_joined);

    if no_branch || tokens.len() < 2 {
        return Some(compose_deploy_version("", &build));
    }

    let branch = tokens.last().map(String::as_str).unwrap_or_default();
    Some(compose_deploy_version(branch, &build))
}

/// 为一组制品解析包名、分支与版号。
///
/// 规则：文件名形如 `<包名>-<分支>-<semver>-<build>.<ext>`（如
/// `aseit-magnet-usekit-main-1.0.0-2.tar`）。包名取「去掉 semver/build 后
/// 所有文件名的公共前缀」，这样 `dev-animation` 这类带连字符的分支不会被拆错；
/// 公共前缀等于整个剩余部分（例如结果里只有同一分支持续构建）时，退化为
/// 「最后一段是分支/Tag」，保证仍能按分支分组。
pub fn annotate_artifact_names(assets: &mut [NexusAsset]) {
    if assets.is_empty() {
        return;
    }

    let parts: Vec<(Vec<String>, String, String)> = assets
        .iter()
        .map(|asset| split_artifact_tokens(&asset.file_name))
        .collect();

    // 公共 token 前缀（大小写不敏感比较，输出沿用第一条的实际写法）
    let mut common: Vec<String> = parts[0].0.clone();
    for (tokens, _, _) in parts.iter().skip(1) {
        let mut len = 0;
        while len < common.len()
            && len < tokens.len()
            && common[len].eq_ignore_ascii_case(&tokens[len])
        {
            len += 1;
        }
        common.truncate(len);
    }

    for (asset, (tokens, semver, build)) in assets.iter_mut().zip(parts) {
        let repository_tokens: Vec<&str> = asset
            .repository
            .split('-')
            .filter(|part| !part.is_empty())
            .collect();
        let repository_prefix_matches = !repository_tokens.is_empty()
            && tokens.len() >= repository_tokens.len()
            && tokens
                .iter()
                .zip(repository_tokens.iter())
                .all(|(token, part)| token.eq_ignore_ascii_case(part));

        let (package_name, branch) = if repository_prefix_matches {
            // 文件名以「仓库名-」开头时，仓库名就是包名（如 aseit-magnet-usekit-main-...）
            (
                asset.repository.clone(),
                tokens[repository_tokens.len()..].join("-"),
            )
        } else if !common.is_empty() && tokens.len() > common.len() {
            (common.join("-"), tokens[common.len()..].join("-"))
        } else if !tokens.is_empty() {
            // 公共前缀吃掉了整个剩余部分：最后一段视为分支/Tag
            let split = tokens.len().saturating_sub(1);
            (tokens[..split].join("-"), tokens[split..].join("-"))
        } else {
            (String::new(), String::new())
        };

        asset.package_name = package_name;
        asset.branch = branch;
        asset.semver = semver;
        if !build.is_empty() {
            // 版号以文件名里的构建号为准；解析不到时保留路径末级目录
            asset.version = build;
        }
    }
}

/// 解析单个文件名（供单测与调用方复用）：`aseit-magnet-usekit-main-1.0.0-2.tar`
/// → 包名 `aseit-magnet-usekit`、分支 `main`、semver `1.0.0`、版号 `2`。
pub fn parse_artifact_name(file_name: &str) -> ArtifactName {
    let (tokens, semver, build) = split_artifact_tokens(file_name);
    if tokens.is_empty() {
        return ArtifactName {
            semver,
            build,
            ..Default::default()
        };
    }
    let split = tokens.len().saturating_sub(1);
    ArtifactName {
        package_name: tokens[..split].join("-"),
        branch: tokens[split..].join("-"),
        semver,
        build,
    }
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
    /// Nexus 直接返回的完整下载地址；跨仓库搜索时仓库名未知，必须依赖该字段
    #[serde(default, rename = "downloadUrl")]
    download_url: Option<String>,
    #[serde(default)]
    repository: Option<String>,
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
        // 只保留可部署的压缩包：跳过 .md5/.sha1 等校验旁文件与其它格式，
        // 避免用户在下拉列表里选中无法解压的制品。
        if archive::detect_format(Path::new(path)).is_err() {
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
            download_url: item.download_url.unwrap_or_default(),
            size: item.file_size,
            last_modified: item.last_modified.unwrap_or_default(),
            version: parsed.version,
            package_name: String::new(),
            branch: String::new(),
            semver: String::new(),
            repository: item.repository.unwrap_or_default(),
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

    // 仓库名为空 = 跨仓库搜索（Nexus 允许省略 repository 参数），
    // 用 format=raw 把结果收窄到 raw 制品，避免混入 maven/npm 等资产。
    let mut url = if repository.is_empty() {
        format!("{}{}?format=raw", base, NEXUS_SEARCH_ASSETS_PATH)
    } else {
        format!(
            "{}{}?repository={}",
            base,
            NEXUS_SEARCH_ASSETS_PATH,
            encode_query_value(repository)
        )
    };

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

/// 归一化搜索文本：统一小写、去掉分隔符（`-`、`_`、`.`、空白），并忽略 `aseit` 片段。
///
/// 这样 `abc-d` 归一化为 `abcd`，`ABC_D` 归一化为 `abcd`；
/// `aseit-magnet-usekit` 归一化为 `magnetusekit`，`aseitusekit` 归一化为 `usekit`，
/// 使用户可以用 `usekit` / `ui` 这类包名主体进行搜索，人工输入带 `aseit` 的短语也能命中。
pub fn normalize_search_text(value: &str) -> String {
    let normalized: String = value
        .chars()
        .flat_map(|ch| ch.to_lowercase())
        .filter(|ch| !ch.is_whitespace() && !matches!(*ch, '-' | '_' | '.'))
        .collect();
    normalized.replace("aseit", "")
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

/// 构建 Nexus HTTP 客户端，可选加载自定义 CA 证书。
///
/// 公司内网 Nexus 常用自签/内部 CA，系统信任库往往没有；此时在配置里填
/// `ca_cert_path`（PEM 或 DER）即可让搜索、状态探测、下载三条链路都信任该 CA。
/// 留空则沿用系统信任库（Windows 域内机器通常已由域策略下发）。
pub fn build_http_client(
    config: &NexusConfig,
    timeout: Duration,
) -> Result<reqwest::Client, String> {
    let mut builder = reqwest::Client::builder().timeout(timeout);

    if !config.ca_cert_path.trim().is_empty() {
        // 配置了自定义 CA：强制走 rustls + webpki 内置校验。rust-s3 会打开
        // reqwest 的 native-tls 特性，而 macOS 平台校验对有效期超过 825 天的
        // 内部证书一律拒绝（-67901）；rustls 内置校验不受该平台策略限制。
        builder = builder.use_rustls_tls();

        let path = Path::new(config.ca_cert_path.trim());
        let bytes = std::fs::read(path)
            .map_err(|e| format!("读取 Nexus CA 证书失败: {}（{}）", path.display(), e))?;
        let cert = reqwest::Certificate::from_pem(&bytes)
            .or_else(|_| reqwest::Certificate::from_der(&bytes))
            .map_err(|e| {
                format!(
                    "解析 Nexus CA 证书失败: {}（{}，需 PEM 或 DER 格式）",
                    path.display(),
                    e
                )
            })?;
        builder = builder.add_root_certificate(cert);
    }

    builder
        .build()
        .map_err(|e| format!("创建 Nexus HTTP 客户端失败: {}", e))
}

/// Nexus 资产查询客户端
pub struct NexusService {
    config: NexusConfig,
    client: reqwest::Client,
}

impl NexusService {
    pub fn new(config: &NexusConfig) -> Result<Self, String> {
        normalize_base_url(&config.base_url)?;

        let client = build_http_client(config, Duration::from_secs(NEXUS_REQUEST_TIMEOUT_SECS))?;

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
        // 解析包名/分支/版号（供前端按分支分组与按版号选择）
        annotate_artifact_names(&mut assets);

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

    /// Nexus raw 仓库的制品旁边通常还有 .md5/.sha1 校验文件，它们不是可部署制品，
    /// 解析时直接跳过，避免列表里出现选不中的“版本”。
    #[test]
    fn parse_search_assets_skips_non_archive_sidecars() {
        let body = r#"{
            "items": [
                {"path": "com/aseit/x/45/x-45.tar", "lastModified": "2026-01-01T00:00:00Z"},
                {"path": "com/aseit/x/45/x-45.tar.md5", "lastModified": "2026-01-01T00:00:00Z"},
                {"path": "com/aseit/x/45/x-45.tar.sha1", "lastModified": "2026-01-01T00:00:00Z"},
                {"path": "com/aseit/x/45/x-45.zip", "lastModified": "2026-01-01T00:00:00Z"}
            ]
        }"#;
        let (assets, _) = parse_search_assets(body).unwrap();
        assert_eq!(assets.len(), 2);
        assert!(assets.iter().all(|a| a.path.ends_with(".tar") || a.path.ends_with(".zip")));
    }

    #[test]
    fn build_http_client_rejects_missing_ca_file() {
        let config = NexusConfig {
            base_url: "https://nexus.example".to_string(),
            repository: "repo".to_string(),
            ca_cert_path: "/nonexistent/aseit-ca.pem".to_string(),
            ..Default::default()
        };
        let err = build_http_client(&config, Duration::from_secs(1)).unwrap_err();
        assert!(err.contains("CA"), "err = {}", err);
    }

    /// 真实 Nexus 连通性验证（默认跳过）：需设置 NEXUS_TEST_BASE_URL，
    /// 内部 CA 场景再设 NEXUS_TEST_CA 指向 PEM/DER 文件。
    #[tokio::test]
    #[ignore = "需要真实 Nexus：NEXUS_TEST_BASE_URL / NEXUS_TEST_CA"]
    async fn nexus_live_status_with_custom_ca() {
        let Ok(base_url) = std::env::var("NEXUS_TEST_BASE_URL") else {
            return;
        };
        let config = NexusConfig {
            base_url: base_url.clone(),
            repository: std::env::var("NEXUS_TEST_REPOSITORY").unwrap_or_default(),
            ca_cert_path: std::env::var("NEXUS_TEST_CA").unwrap_or_default(),
            ..Default::default()
        };
        let client = build_http_client(&config, Duration::from_secs(10)).unwrap();
        let url = format!("{}/service/rest/v1/status", base_url.trim_end_matches('/'));
        let response = client.get(&url).send().await.unwrap();
        assert!(response.status().is_success(), "HTTP {}", response.status());
    }

    /// 真实搜索验证（默认跳过）：只返回可部署压缩包、旁文件被过滤、样例版本可命中。
    #[tokio::test]
    #[ignore = "需要真实 Nexus：NEXUS_TEST_BASE_URL / NEXUS_TEST_REPOSITORY / NEXUS_TEST_CA"]
    async fn nexus_live_search_returns_only_archives() {
        let Ok(base_url) = std::env::var("NEXUS_TEST_BASE_URL") else {
            return;
        };
        let config = NexusConfig {
            base_url,
            repository: std::env::var("NEXUS_TEST_REPOSITORY").unwrap_or_default(),
            path_prefix: std::env::var("NEXUS_TEST_PATH_PREFIX").unwrap_or_else(|_| "com/aseit".into()),
            ca_cert_path: std::env::var("NEXUS_TEST_CA").unwrap_or_default(),
            ..Default::default()
        };
        let service = NexusService::new(&config).unwrap();
        let assets = service.search_assets("aseitmagnet").await.unwrap();
        assert!(!assets.is_empty(), "搜索应至少返回一个制品");
        assert!(
            assets.iter().all(|asset| {
                let path = asset.path.to_ascii_lowercase();
                path.ends_with(".tar") || path.ends_with(".tar.gz") || path.ends_with(".tgz") || path.ends_with(".zip")
            }),
            "列表不应出现 .md5/.sha1 等旁文件"
        );
        assert!(
            assets.iter().any(|asset| asset.version == "45"),
            "应能搜索到版本 45"
        );
        assert!(
            assets.iter().any(|asset| asset.branch == "dev")
                && assets.iter().any(|asset| asset.branch == "main"),
            "应能从文件名解析出分支: {:?}",
            assets
                .iter()
                .map(|a| (&a.branch, &a.version))
                .collect::<Vec<_>>()
        );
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
            package_name: String::new(),
            branch: String::new(),
            semver: String::new(),
            repository: String::new(),
        }
    }

    #[test]
    fn parse_artifact_name_single_file_defaults_last_token_to_branch() {
        let parsed = parse_artifact_name("aseit-magnet-usekit-main-1.0.0-2.tar");
        assert_eq!(parsed.package_name, "aseit-magnet-usekit");
        assert_eq!(parsed.branch, "main");
        assert_eq!(parsed.semver, "1.0.0");
        assert_eq!(parsed.build, "2");
    }

    #[test]
    fn annotate_artifact_names_groups_branch_and_build() {
        let mut assets = vec![
            asset_for("com/aseit/aseit-magnet-usekit-main-1.0.0/2/aseit-magnet-usekit-main-1.0.0-2.tar"),
            asset_for("com/aseit/aseit-magnet-usekit-dev-1.0.0/45/aseit-magnet-usekit-dev-1.0.0-45.tar"),
            asset_for("com/aseit/aseit-magnet-usekit-dev-animation-1.0.0/1/aseit-magnet-usekit-dev-animation-1.0.0-1.tar"),
            asset_for("com/aseit/aseit-magnet-usekit-v2.0.0-1.0.0/1/aseit-magnet-usekit-v2.0.0-1.0.0-1.tar"),
        ];
        annotate_artifact_names(&mut assets);

        assert_eq!(assets[0].package_name, "aseit-magnet-usekit");
        assert_eq!(assets[0].branch, "main");
        assert_eq!(assets[0].semver, "1.0.0");
        assert_eq!(assets[0].version, "2", "版号应取文件名里的构建号");
        assert!(assets
            .iter()
            .any(|asset| asset.branch == "dev" && asset.version == "45"));
        assert!(
            assets.iter().any(|asset| asset.branch == "dev-animation"),
            "带连字符的分支不能被拆错: {:?}",
            assets.iter().map(|a| (&a.branch, &a.version)).collect::<Vec<_>>()
        );
        assert!(assets
            .iter()
            .any(|asset| asset.branch == "v2.0.0" && asset.version == "1"));
    }

    #[test]
    fn annotate_uses_repository_as_package_prefix() {
        let mut usekit = asset_for(
            "com/aseit/aseit-magnet-usekit-dev-animation-1.0.0/1/aseit-magnet-usekit-dev-animation-1.0.0-1.tar",
        );
        usekit.repository = "aseit-magnet-usekit".to_string();
        let mut ysos = asset_for(
            "com/aseit/aseit-magnet-pkg-ysos-dev-0.0.1/15/aseit-magnet-pkg-ysos-dev-0.0.1-15.tar",
        );
        ysos.repository = "aseit-magnet-pkg-ysos".to_string();

        let mut assets = vec![usekit, ysos];
        annotate_artifact_names(&mut assets);

        assert_eq!(assets[0].package_name, "aseit-magnet-usekit");
        assert_eq!(assets[0].branch, "dev-animation");
        assert_eq!(assets[0].semver, "1.0.0");
        assert_eq!(assets[0].version, "1");

        // 混入其它仓库时，仓库名仍能准确拆出包名与分支
        assert_eq!(assets[1].package_name, "aseit-magnet-pkg-ysos");
        assert_eq!(assets[1].branch, "dev");
        assert_eq!(assets[1].semver, "0.0.1");
        assert_eq!(assets[1].version, "15");
    }

    #[test]
    fn build_search_url_without_repository_uses_global_raw_search() {
        let url = build_search_url("https://nexus.example/", "", "", None).unwrap();
        assert!(url.contains("/service/rest/v1/search/assets?"));
        assert!(url.contains("format=raw"));
        assert!(!url.contains("repository="), "跨仓库搜索不应带 repository: {}", url);

        let with_token = build_search_url("https://nexus.example", "", "", Some("next-1")).unwrap();
        assert!(with_token.contains("continuationToken=next-1"));
    }

    #[test]
    fn parse_search_assets_keeps_download_url_from_nexus() {
        let body = r#"{
            "items": [
                {
                    "path": "com/aseit/x/45/x-45.tar",
                    "downloadUrl": "https://nexus.example/repository/repo/com/aseit/x/45/x-45.tar",
                    "lastModified": "2026-01-01T00:00:00Z"
                }
            ]
        }"#;
        let (assets, _) = parse_search_assets(body).unwrap();
        assert_eq!(assets.len(), 1);
        assert_eq!(
            assets[0].download_url,
            "https://nexus.example/repository/repo/com/aseit/x/45/x-45.tar"
        );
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

    #[test]
    fn compose_deploy_version_cases() {
        assert_eq!(compose_deploy_version("main", "2"), "main-2");
        assert_eq!(compose_deploy_version("v2.0.0", "3"), "v2.0.0-3");
        assert_eq!(compose_deploy_version("dev-animation", "1"), "dev-animation-1");
        assert_eq!(compose_deploy_version("", "2"), "2");
        assert_eq!(compose_deploy_version("main", ""), "main");
        assert_eq!(compose_deploy_version(" ", " "), "");
    }

    #[test]
    fn deploy_version_from_file_name_uses_branch_and_build() {
        assert_eq!(
            deploy_version_from_file_name(
                "aseit-magnet-usekit-main-1.0.0-2.tar",
                Some("aseit-magnet-usekit-main-1.0.0")
            ),
            Some("main-2".to_string())
        );
        assert_eq!(
            deploy_version_from_file_name(
                "aseit-magnet-usekit-7.tar",
                Some("aseit-magnet-usekit")
            ),
            Some("7".to_string())
        );
    }

    /// 搜索忽略 `aseit` 片段：默认关键词 usekit / ui 可命中 aseit-magnet-* 制品，
    /// 人工输入 aseitusekit / aseit-ui 也能命中。
    #[test]
    fn keyword_ignores_aseit_segment() {
        assert_eq!(
            normalize_search_text("aseit-magnet-usekit"),
            "magnetusekit"
        );
        assert_eq!(normalize_search_text("aseitusekit"), "usekit");
        assert_eq!(normalize_search_text("aseit-ui"), "ui");

        let usekit = asset_for(
            "com/aseit/aseit-magnet-usekit-dev-1.0.0/45/aseit-magnet-usekit-dev-1.0.0-45.tar",
        );
        assert!(asset_matches_keyword(&usekit, "usekit"));
        assert!(asset_matches_keyword(&usekit, "aseitusekit"));
        assert!(asset_matches_keyword(&usekit, "aseit-magnet-usekit"));

        let ui = asset_for(
            "com/aseit/aseit-magnet-ui-dev-1.0.0/5/aseit-magnet-ui-dev-1.0.0-5.tar",
        );
        assert!(asset_matches_keyword(&ui, "ui"));
        assert!(asset_matches_keyword(&ui, "aseit-ui"));
        assert!(!asset_matches_keyword(&ui, "zzz"));
    }
}
