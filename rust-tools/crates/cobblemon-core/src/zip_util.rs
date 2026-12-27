use crate::path_safety::{clear_readonly_if_exists, resolve_safe_child_path};
use anyhow::{bail, Context, Result};
use std::fs::File;
use std::io::{Cursor, Read, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

pub const GITHUB_MAX_ASSET_BYTES: u64 = 2_000_000_000;

/// Reads a UTF-8 text entry from an in-memory ZIP archive (matching full path or basename case-insensitively).
pub fn read_zip_text_entry(zip_bytes: &[u8], entry_name: &str) -> Result<String> {
    let cursor = Cursor::new(zip_bytes);
    let mut archive = ZipArchive::new(cursor).context("無法解析 metadata.zip")?;
    let target_lower = entry_name.to_lowercase();

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let norm = entry.name().replace('\\', "/");
        let trimmed = norm.trim_start_matches('/').to_lowercase();
        let leaf = trimmed.rsplit('/').next().unwrap_or(&trimmed);
        if trimmed == target_lower || leaf == target_lower {
            let mut text = String::new();
            entry.read_to_string(&mut text)?;
            return Ok(text);
        }
    }
    bail!("metadata.zip 內找不到項目：{entry_name}")
}

/// Packs the 4 standard metadata files into `metadata.zip` with UTF-8 filenames and deflate compression.
pub fn pack_metadata_zip(
    out_zip: &Path,
    manifest_json: &str,
    diff_summary_json: &str,
    file_index_json: &str,
    server_sync_md: &str,
) -> Result<u64> {
    if let Some(parent) = out_zip.parent() {
        if !parent.as_os_str().is_empty() && !parent.exists() {
            std::fs::create_dir_all(parent)?;
        }
    }
    clear_readonly_if_exists(out_zip);
    let file = File::create(out_zip).with_context(|| format!("建立 metadata.zip 失敗：{}", out_zip.display()))?;
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .compression_level(Some(5));

    let items = [
        ("manifest.json", manifest_json),
        ("diff-summary.json", diff_summary_json),
        ("file-index.json", file_index_json),
        ("server-sync.md", server_sync_md),
    ];
    for (name, body) in items {
        zip.start_file(name, opts)?;
        zip.write_all(body.as_bytes())?;
    }
    zip.finish()?;
    Ok(std::fs::metadata(out_zip)?.len())
}

/// Builds a patch ZIP archive from a list of relative paths inside `work_dir`.
/// Uses level 1 fast deflate (matching `7z -mx=1`) and verifies size < 2 GB.
pub fn build_patch_zip(work_dir: &Path, rel_paths: &[String], out_zip: &Path) -> Result<u64> {
    if let Some(parent) = out_zip.parent() {
        if !parent.as_os_str().is_empty() && !parent.exists() {
            std::fs::create_dir_all(parent)?;
        }
    }
    clear_readonly_if_exists(out_zip);
    let file = File::create(out_zip).with_context(|| format!("建立補丁 ZIP 失敗：{}", out_zip.display()))?;
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .compression_level(Some(1));

    let mut sorted = rel_paths.to_vec();
    sorted.sort();
    for rel in sorted {
        let norm = rel.replace('\\', "/").trim_start_matches('/').to_string();
        let src = resolve_safe_child_path(work_dir, &norm)?;
        zip.start_file(&norm, opts)?;
        let mut f = File::open(&src).with_context(|| format!("無法讀取待封裝檔案：{}", src.display()))?;
        std::io::copy(&mut f, &mut zip)?;
    }
    zip.finish()?;

    let sz = std::fs::metadata(out_zip)?.len();
    if sz >= GITHUB_MAX_ASSET_BYTES {
        bail!("補丁壓縮檔超過 GitHub 2GB 單檔上限 ({sz} bytes): {}", out_zip.display());
    }
    Ok(sz)
}

/// Builds a lowercase slash-normalized entry lookup map for O(1) archive extraction.
pub fn build_zip_entry_index_map<R: Read + std::io::Seek>(
    archive: &mut ZipArchive<R>,
) -> std::collections::HashMap<String, usize> {
    let mut map = std::collections::HashMap::with_capacity(archive.len());
    for i in 0..archive.len() {
        if let Ok(entry) = archive.by_index(i) {
            let name = entry
                .name()
                .replace('\\', "/")
                .trim_start_matches('/')
                .to_lowercase();
            map.insert(name, i);
        }
    }
    map
}

/// Finds an archive entry index matching `rel_path` (slash-normalized, case-insensitive).
pub fn find_zip_entry_index<R: Read + std::io::Seek>(
    archive: &mut ZipArchive<R>,
    rel_path: &str,
) -> Option<usize> {
    let target = rel_path.replace('\\', "/").trim_start_matches('/').to_lowercase();
    for i in 0..archive.len() {
        if let Ok(entry) = archive.by_index(i) {
            let name = entry.name().replace('\\', "/").trim_start_matches('/').to_lowercase();
            if name == target {
                return Some(i);
            }
        }
    }
    None
}
