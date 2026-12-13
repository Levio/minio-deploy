//! 压缩包解压工具
//!
//! 用于「从 Nexus 选取版本」后的本地解压：Nexus 上的 Jenkins 制品可能是
//! `.tar`、`.tar.gz`/`.tgz` 或 `.zip`，统一在这里识别格式、解压到临时目录，
//! 并定位真正的包根目录（含 `manifest.json` 的目录），再复用现有上传链路。
//!
//! 约定：所有错误都返回可读字符串（包含失败原因，且不 panic），
//! 不支持的格式必须包含「不支持」字样，方便前端直接提示用户。

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};

use flate2::read::GzDecoder;
use walkdir::WalkDir;

/// 支持的压缩包格式
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveFormat {
    /// 未压缩的 tar 包
    Tar,
    /// gzip 压缩的 tar 包（`.tar.gz` / `.tgz`）
    TarGz,
    /// zip 包
    Zip,
}

impl ArchiveFormat {
    pub fn as_str(&self) -> &'static str {
        match self {
            ArchiveFormat::Tar => "tar",
            ArchiveFormat::TarGz => "tar.gz",
            ArchiveFormat::Zip => "zip",
        }
    }
}

/// 根据文件名（忽略大小写）识别压缩包格式
pub fn detect_format(path: &Path) -> Result<ArchiveFormat, String> {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();

    if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
        Ok(ArchiveFormat::TarGz)
    } else if name.ends_with(".tar") {
        Ok(ArchiveFormat::Tar)
    } else if name.ends_with(".zip") {
        Ok(ArchiveFormat::Zip)
    } else {
        let display = if name.is_empty() {
            path.display().to_string()
        } else {
            name
        };
        Err(format!(
            "不支持的压缩包格式: {}（仅支持 .tar、.tar.gz/.tgz、.zip）",
            display
        ))
    }
}

/// 解压压缩包到指定目录，返回识别出的格式
pub fn extract_archive(archive_path: &Path, dest_dir: &Path) -> Result<ArchiveFormat, String> {
    if !archive_path.exists() {
        return Err(format!("压缩包不存在: {}", archive_path.display()));
    }

    fs::create_dir_all(dest_dir)
        .map_err(|e| format!("创建解压目录失败: {}（{}）", dest_dir.display(), e))?;

    let format = detect_format(archive_path)?;
    match format {
        ArchiveFormat::Tar => {
            let file = File::open(archive_path)
                .map_err(|e| format!("打开 tar 压缩包失败: {}（{}）", archive_path.display(), e))?;
            extract_tar(file, dest_dir)?;
        }
        ArchiveFormat::TarGz => {
            let file = File::open(archive_path).map_err(|e| {
                format!(
                    "打开 tar.gz 压缩包失败: {}（{}）",
                    archive_path.display(),
                    e
                )
            })?;
            extract_tar(GzDecoder::new(file), dest_dir)?;
        }
        ArchiveFormat::Zip => {
            extract_zip(archive_path, dest_dir)?;
        }
    }

    Ok(format)
}

/// 把压缩包内的相对路径安全地拼到目标目录下（拒绝绝对路径与 `..`）
fn safe_join(root: &Path, relative: &Path) -> Result<PathBuf, String> {
    let mut result = root.to_path_buf();
    for component in relative.components() {
        match component {
            Component::Normal(part) => result.push(part),
            Component::CurDir => {}
            _ => return Err(format!("压缩包内包含非法路径: {}", relative.display())),
        }
    }
    Ok(result)
}

/// 解压 tar 数据流（`.tar` 与 `.tar.gz` 共用）
fn extract_tar<R: Read>(reader: R, dest_dir: &Path) -> Result<(), String> {
    let mut archive = tar::Archive::new(reader);
    let entries = archive
        .entries()
        .map_err(|e| format!("读取 tar 压缩包失败: {}", e))?;

    for entry in entries {
        let mut entry = entry.map_err(|e| format!("读取 tar 条目失败: {}", e))?;
        let relative = entry
            .path()
            .map_err(|e| format!("读取 tar 条目路径失败: {}", e))?
            .to_path_buf();
        let out_path = safe_join(dest_dir, &relative)?;

        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("创建目录失败: {}（{}）", parent.display(), e))?;
        }

        entry
            .unpack(&out_path)
            .map_err(|e| format!("解压 tar 条目失败: {}（{}）", relative.display(), e))?;
    }

    Ok(())
}

/// 解压 zip 包
fn extract_zip(zip_path: &Path, dest_dir: &Path) -> Result<(), String> {
    let file = File::open(zip_path)
        .map_err(|e| format!("打开 zip 压缩包失败: {}（{}）", zip_path.display(), e))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("读取 zip 压缩包失败: {}", e))?;

    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|e| format!("读取 zip 条目失败（序号 {}）: {}", index, e))?;

        let relative = match entry.enclosed_name() {
            Some(path) => path.to_path_buf(),
            None => return Err(format!("压缩包内包含非法路径: {}", entry.name())),
        };
        let out_path = safe_join(dest_dir, &relative)?;

        if entry.is_dir() {
            fs::create_dir_all(&out_path)
                .map_err(|e| format!("创建目录失败: {}（{}）", out_path.display(), e))?;
            continue;
        }

        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("创建目录失败: {}（{}）", parent.display(), e))?;
        }
        let mut out_file = File::create(&out_path)
            .map_err(|e| format!("创建文件失败: {}（{}）", out_path.display(), e))?;
        io::copy(&mut entry, &mut out_file)
            .map_err(|e| format!("写入文件失败: {}（{}）", out_path.display(), e))?;
    }

    Ok(())
}

/// 查找包根目录：优先返回包含 `manifest.json` / `manifast.json` 的目录。
///
/// 找不到 manifest 时退化为「唯一顶层目录视为包根目录」，再退化为解压根目录，
/// 这样即使制品里没有 manifest（版本号由用户在界面上填写）也能继续部署。
pub fn find_package_root(extract_dir: &Path) -> Result<PathBuf, String> {
    let mut manifest_dirs: Vec<PathBuf> = WalkDir::new(extract_dir)
        .into_iter()
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_type().is_file())
        .filter(|entry| {
            matches!(
                entry.file_name().to_str(),
                Some("manifest.json") | Some("manifast.json")
            )
        })
        .filter_map(|entry| entry.path().parent().map(|parent| parent.to_path_buf()))
        .collect();

    manifest_dirs.sort_by_key(|dir| (dir.components().count(), dir.clone()));
    manifest_dirs.dedup();
    if let Some(dir) = manifest_dirs.into_iter().next() {
        return Ok(dir);
    }

    let mut top_entries: Vec<PathBuf> = fs::read_dir(extract_dir)
        .map_err(|e| format!("读取解压目录失败: {}（{}）", extract_dir.display(), e))?
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .collect();

    if top_entries.is_empty() {
        return Err(format!("压缩包解压后为空目录: {}", extract_dir.display()));
    }

    top_entries.sort();
    if top_entries.len() == 1 && top_entries[0].is_dir() {
        return Ok(top_entries.remove(0));
    }

    Ok(extract_dir.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::tempdir;

    /// 构造一个待打包的包目录：`pkg/manifest.json` + `pkg/index.html`
    fn build_package_source(root: &Path) -> PathBuf {
        let source = root.join("source").join("pkg");
        fs::create_dir_all(&source).unwrap();
        fs::write(source.join("manifest.json"), br#"{"version":{}}"#).unwrap();
        fs::write(source.join("index.html"), b"<html>ok</html>").unwrap();
        source
    }

    fn build_tar(root: &Path, source: &Path) -> PathBuf {
        let tar_path = root.join("demo.tar");
        let file = File::create(&tar_path).unwrap();
        let mut builder = tar::Builder::new(file);
        builder.append_dir_all("pkg", source).unwrap();
        builder.finish().unwrap();
        tar_path
    }

    fn build_tar_gz(root: &Path, source: &Path) -> PathBuf {
        let tar_gz_path = root.join("demo.tar.gz");
        let file = File::create(&tar_gz_path).unwrap();
        let encoder = flate2::write::GzEncoder::new(file, flate2::Compression::default());
        let mut builder = tar::Builder::new(encoder);
        builder.append_dir_all("pkg", source).unwrap();
        let encoder = builder.into_inner().unwrap();
        encoder.finish().unwrap();
        tar_gz_path
    }

    fn build_zip(root: &Path, source: &Path) -> PathBuf {
        let zip_path = root.join("demo.zip");
        let file = File::create(&zip_path).unwrap();
        let mut writer = zip::ZipWriter::new(file);
        let options = zip::write::FileOptions::default();

        writer.start_file("pkg/manifest.json", options).unwrap();
        writer
            .write_all(&fs::read(source.join("manifest.json")).unwrap())
            .unwrap();
        writer.start_file("pkg/index.html", options).unwrap();
        writer
            .write_all(&fs::read(source.join("index.html")).unwrap())
            .unwrap();
        writer.finish().unwrap();

        zip_path
    }

    #[test]
    fn detect_format_supports_tar_tar_gz_tgz_and_zip() {
        assert_eq!(
            detect_format(Path::new("aseit-magnet-usekit-dev-1.0.0-45.tar")).unwrap(),
            ArchiveFormat::Tar
        );
        assert_eq!(
            detect_format(Path::new("aseit-magnet-usekit-dev-1.0.0-45.tar.gz")).unwrap(),
            ArchiveFormat::TarGz
        );
        assert_eq!(
            detect_format(Path::new("aseit-magnet-usekit-dev-1.0.0-45.TGZ")).unwrap(),
            ArchiveFormat::TarGz
        );
        assert_eq!(
            detect_format(Path::new("package.zip")).unwrap(),
            ArchiveFormat::Zip
        );
    }

    #[test]
    fn extract_tar_archive_writes_target_file() {
        let root = tempdir().unwrap();
        let source = build_package_source(root.path());
        let archive = build_tar(root.path(), &source);

        let dest = root.path().join("out-tar");
        let format = extract_archive(&archive, &dest).unwrap();
        assert_eq!(format, ArchiveFormat::Tar);
        assert!(dest.join("pkg/index.html").exists());
        assert!(dest.join("pkg/manifest.json").exists());
    }

    #[test]
    fn extract_tar_gz_archive_writes_target_file() {
        let root = tempdir().unwrap();
        let source = build_package_source(root.path());
        let archive = build_tar_gz(root.path(), &source);

        let dest = root.path().join("out-targz");
        let format = extract_archive(&archive, &dest).unwrap();
        assert_eq!(format, ArchiveFormat::TarGz);
        assert!(dest.join("pkg/index.html").exists());
        assert!(dest.join("pkg/manifest.json").exists());
    }

    #[test]
    fn extract_zip_archive_writes_target_file() {
        let root = tempdir().unwrap();
        let source = build_package_source(root.path());
        let archive = build_zip(root.path(), &source);

        let dest = root.path().join("out-zip");
        let format = extract_archive(&archive, &dest).unwrap();
        assert_eq!(format, ArchiveFormat::Zip);
        assert!(dest.join("pkg/index.html").exists());
        assert!(dest.join("pkg/manifest.json").exists());
    }

    /// [T-3-a2] 三份压缩包各自解压后目标文件存在；`.rar` 返回含「不支持」的 Err
    #[test]
    fn nexus_extract_archives() {
        let root = tempdir().unwrap();
        let source = build_package_source(root.path());

        let cases = [
            ("tar", build_tar(root.path(), &source)),
            ("tar.gz", build_tar_gz(root.path(), &source)),
            ("zip", build_zip(root.path(), &source)),
        ];
        for (label, archive) in cases {
            let dest = root.path().join(format!("out-{}", label.replace('.', "-")));
            extract_archive(&archive, &dest)
                .unwrap_or_else(|e| panic!("{} 压缩包解压失败: {}", label, e));
            assert!(
                dest.join("pkg/index.html").exists(),
                "{} 解压后目标文件不存在: {}",
                label,
                dest.display()
            );
        }

        let rar = root.path().join("a.rar");
        fs::write(&rar, b"not-an-archive").unwrap();
        let err = extract_archive(&rar, &root.path().join("out-rar")).unwrap_err();
        assert!(err.contains("不支持"), "err = {}", err);
    }

    #[test]
    fn extract_archive_rejects_unsupported_format() {
        let root = tempdir().unwrap();
        let rar = root.path().join("a.rar");
        fs::write(&rar, b"not-an-archive").unwrap();

        let err = extract_archive(&rar, &root.path().join("out-rar")).unwrap_err();
        assert!(err.contains("不支持"), "err = {}", err);
    }

    #[test]
    fn find_package_root_prefers_manifest_directory() {
        let root = tempdir().unwrap();
        let source = build_package_source(root.path());
        let archive = build_tar(root.path(), &source);

        let dest = root.path().join("out-root");
        extract_archive(&archive, &dest).unwrap();

        let package_root = find_package_root(&dest).unwrap();
        assert_eq!(package_root, dest.join("pkg"));
        assert!(package_root.join("manifest.json").exists());
    }

    #[test]
    fn find_package_root_falls_back_to_single_top_directory() {
        let root = tempdir().unwrap();
        let dest = root.path().join("out-no-manifest");
        fs::create_dir_all(dest.join("only-dir")).unwrap();
        fs::write(dest.join("only-dir/index.html"), b"ok").unwrap();

        let package_root = find_package_root(&dest).unwrap();
        assert_eq!(package_root, dest.join("only-dir"));
    }
}
