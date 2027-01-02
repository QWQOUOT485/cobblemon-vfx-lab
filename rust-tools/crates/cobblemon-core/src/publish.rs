use crate::classify::{classify_file_for_sync, get_diff_group, is_excluded_rel_path};
use crate::hash::{build_file_index_parallel, compute_sha256};
use crate::net::{fetch_bytes, fetch_diff_summary_json, fetch_manifest_json, fresh_url, head_check};
use crate::path_safety::{normalize_safe_rel_path, strip_bom, write_text_utf8_no_bom};
use crate::protection::server::DEFAULT_PROTECTED_SERVER_PATHS;
use crate::schema::{
    DiffPatchMeta, DiffSummary, FileIndex, FileIndexEntry, Manifest, PatchInfo, ServerActions,
    SyncActionItem, UpdaterExeInfo,
};
use crate::sync_client::resolve_version_dir;
use crate::zip_util::{build_patch_zip, pack_metadata_zip, read_zip_text_entry};
use crate::{metadata_zip_url_for_tag, release_download_base_url_for_repo, METADATA_ZIP_URL};
use anyhow::{bail, Result};
use chrono::Utc;
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

const KNOWN_GAME_SUBFOLDERS: &[&str] = &[
    "mods",
    "resourcepacks",
    "config",
    "global_packs",
    "defaultconfigs",
    "kubejs",
    "shaderpacks",
    "datapacks",
];

#[derive(Clone, Debug)]
pub struct BaselineSnapshot {
    pub prev_tag: String,
    pub manifest: Option<Manifest>,
    pub file_index: FileIndex,
    pub server_managed_mods: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct PublishOptions {
    pub source_dir: Option<PathBuf>,
    pub overlay_files: Vec<String>,
    pub delete_rel_paths: Vec<String>,
    pub server_only_files: Vec<String>,
    pub server_only_delete_rel_paths: Vec<String>,
    pub tag: Option<String>,
    pub version_name: Option<String>,
    pub release_notes: Option<String>,
    pub base_tag: String,
    pub repo: String,
    pub out_dir: Option<PathBuf>,
    pub workspace_root: PathBuf,
    pub dry_run: bool,
}

#[derive(Clone, Debug)]
pub struct PublishResult {
    pub tag: String,
    pub version_name: String,
    pub out_dir: PathBuf,
    pub release_url: Option<String>,
    pub client_patch_size: u64,
    pub server_patch_size: u64,
    pub added_count: usize,
    pub modified_count: usize,
    pub deleted_count: usize,
    pub baseline: BaselineSnapshot,
}

fn new_hidden_command(program: &str) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

pub fn suggest_next_tag(latest_tag: Option<&str>) -> String {
    if let Some(tag) = latest_tag {
        let trimmed = tag.trim();
        if !trimmed.is_empty() {
            if let Some(dot) = trimmed.rfind('.') {
                if let Ok(n) = trimmed[dot + 1..].parse::<u32>() {
                    return format!("{}.{}", &trimmed[..dot], n + 1);
                }
            }
            return format!("{trimmed}.1");
        }
    }
    "v6.1FIX.1".to_string()
}

pub fn detect_workspace_root(explicit: Option<&Path>) -> PathBuf {
    if let Some(p) = explicit {
        return p.to_path_buf();
    }
    if let Ok(exe) = std::env::current_exe() {
        for anc in exe.ancestors() {
            if anc.join("02_更新器與發佈工具").is_dir() {
                return anc.to_path_buf();
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        for anc in cwd.ancestors() {
            if anc.join("02_更新器與發佈工具").is_dir() {
                return anc.to_path_buf();
            }
        }
    }
    PathBuf::from(r"D:\寶可夢工作")
}

enum LatestTagQuery {
    Found(String),
    NoReleases,
    Failed(String),
}

fn query_latest_github_tag(repo: &str) -> LatestTagQuery {
    let out = match new_hidden_command("gh")
        .args(["release", "view", "--repo", repo, "--json", "tagName"])
        .output()
    {
        Ok(o) => o,
        Err(e) => return LatestTagQuery::Failed(format!("無法執行 gh CLI：{e}")),
    };
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        if stderr.to_lowercase().contains("release not found") {
            return LatestTagQuery::NoReleases;
        }
        return LatestTagQuery::Failed(stderr);
    }
    let val: Value = match serde_json::from_slice(&out.stdout) {
        Ok(v) => v,
        Err(e) => return LatestTagQuery::Failed(format!("解析 gh 回應失敗：{e}")),
    };
    match val.get("tagName").and_then(|v| v.as_str()) {
        Some(s) if !s.trim().is_empty() => LatestTagQuery::Found(s.trim().to_string()),
        _ => LatestTagQuery::Failed("gh 回應缺少 tagName 欄位".to_string()),
    }
}

pub fn fetch_latest_github_tag(repo: &str) -> Option<String> {
    match query_latest_github_tag(repo) {
        LatestTagQuery::Found(tag) => Some(tag),
        _ => None,
    }
}

#[cfg(windows)]
fn read_exe_product_version(exe_path: &Path) -> Option<String> {
    let escaped = exe_path.to_string_lossy().replace('\'', "''");
    let script = format!("(Get-Item -LiteralPath '{escaped}').VersionInfo.ProductVersion");
    let out = new_hidden_command("powershell.exe")
        .args(["-NoProfile", "-Command", &script])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

#[cfg(not(windows))]
fn read_exe_product_version(_exe_path: &Path) -> Option<String> {
    None
}

pub fn preview_overlay_mapping(
    spec: &str,
    products_root: &Path,
) -> Result<(String, PathBuf, String)> {
    resolve_overlay_mapping(spec, products_root)
}

fn resolve_overlay_mapping(
    spec: &str,
    products_root: &Path,
) -> Result<(String, PathBuf, String)> {
    let raw = spec.trim();
    if raw.is_empty() {
        bail!("Overlay 項目不可為空。");
    }

    let mut rel_path = String::new();
    let local_str: String;
    let raw_unquoted = raw.trim_matches('"');

    if Path::new(raw_unquoted).is_file() {
        local_str = raw_unquoted.to_string();
    } else if let Some(eq_idx) = raw.find('=') {
        let left = raw[..eq_idx].trim().trim_matches('"');
        let right = raw[eq_idx + 1..].trim().trim_matches('"');
        if !left.is_empty()
            && !left.contains(':')
            && !left.starts_with('/')
            && !left.starts_with('\\')
            && !Path::new(left).is_absolute()
        {
            rel_path = normalize_safe_rel_path(left)?;
            local_str = right.to_string();
        } else {
            local_str = raw_unquoted.to_string();
        }
    } else {
        local_str = raw_unquoted.to_string();
    }

    let local_path = PathBuf::from(&local_str);
    if !local_path.is_file() {
        bail!("找不到要快推的本機檔案：{local_str}");
    }
    let full_local = local_path.canonicalize().unwrap_or(local_path);
    let file_name = full_local
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();

    if rel_path.is_empty() {
        let manifest_json = products_root.join("成品清單.json");
        if manifest_json.is_file() {
            if let Ok(raw_txt) = std::fs::read_to_string(&manifest_json) {
                if let Ok(val) = serde_json::from_str::<Value>(strip_bom(&raw_txt)) {
                    if let Some(files) = val.get("files").and_then(|v| v.as_array()) {
                        let prod_canon = products_root
                            .canonicalize()
                            .unwrap_or_else(|_| products_root.to_path_buf());
                        let rel_to_prod = full_local
                            .strip_prefix(&prod_canon)
                            .ok()
                            .map(|p| p.to_string_lossy().replace('\\', "/"));
                        if let Some(rtp) = rel_to_prod {
                            for pf in files {
                                let pf_file = pf
                                    .get("file")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .replace('\\', "/");
                                if pf_file.eq_ignore_ascii_case(&rtp) {
                                    if let Some(t) = pf.get("target").and_then(|v| v.as_str()) {
                                        rel_path = normalize_safe_rel_path(t)?;
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    if rel_path.is_empty() {
        let slashed = full_local.to_string_lossy().replace('\\', "/");
        let lower = slashed.to_lowercase();
        for folder in KNOWN_GAME_SUBFOLDERS {
            let needle = format!("/{folder}/");
            if let Some(pos) = lower.rfind(&needle) {
                rel_path = normalize_safe_rel_path(&slashed[pos + 1..])?;
                break;
            }
        }
    }

    if rel_path.is_empty() {
        let lower = file_name.to_lowercase();
        if lower.ends_with(".jar") {
            rel_path = format!("mods/{file_name}");
        } else if lower.ends_with(".zip") {
            rel_path = format!("resourcepacks/{file_name}");
        } else {
            bail!("無法自動推斷目標位置（僅自動推斷 .jar -> mods/、.zip -> resourcepacks/），請改用 '目標相對路徑=本機路徑'：{spec}");
        }
    }

    Ok((rel_path, full_local, file_name))
}

fn find_leaf_match(
    leaf: &str,
    prev_index: Option<&FileIndex>,
    server_managed_mods: &[String],
) -> Option<String> {
    let leaf_lower = leaf.to_lowercase();
    if let Some(idx) = prev_index {
        let mut matches: Vec<&String> = idx
            .keys()
            .filter(|k| {
                k.rsplit('/')
                    .next()
                    .map(|n| n.eq_ignore_ascii_case(&leaf_lower))
                    .unwrap_or(false)
            })
            .collect();
        if matches.len() == 1 {
            return Some(matches[0].clone());
        }
        if matches.len() > 1 {
            matches.sort();
            if let Some(in_mods) = matches
                .iter()
                .find(|k| k.to_lowercase().starts_with("mods/"))
            {
                return Some((*in_mods).clone());
            }
            return Some(matches[0].clone());
        }
    }
    if let Some(srv_mod) = server_managed_mods
        .iter()
        .find(|m| m.eq_ignore_ascii_case(&leaf_lower))
    {
        return Some(format!("mods/{srv_mod}"));
    }
    None
}

/// Converts a user-supplied delete entry (full local path, bare filename, or relative path)
/// into a safe, portable relative path suitable for manifests across all player/server machines.
pub fn resolve_delete_rel_path(
    raw: &str,
    prev_index: Option<&FileIndex>,
    server_managed_mods: &[String],
) -> Result<String> {
    let trimmed = raw.trim().trim_matches('"').trim();
    if trimmed.is_empty() {
        bail!("刪除路徑不可為空。");
    }
    let slashed = trimmed.replace('\\', "/");

    let looks_absolute = slashed.contains(':')
        || slashed.starts_with('/')
        || Path::new(trimmed).is_absolute();

    let candidate = if looks_absolute {
        let lower = slashed.to_lowercase();
        let mut extracted: Option<String> = None;
        for folder in KNOWN_GAME_SUBFOLDERS {
            let needle = format!("/{folder}/");
            if let Some(pos) = lower.rfind(&needle) {
                extracted = Some(slashed[pos + 1..].to_string());
                break;
            }
        }
        if let Some(sub) = extracted {
            sub
        } else {
            let leaf = slashed.rsplit('/').next().unwrap_or("").trim();
            if leaf.is_empty() {
                bail!("無法從絕對路徑推斷檔名：{raw}");
            }
            if let Some(found) = find_leaf_match(leaf, prev_index, server_managed_mods) {
                found
            } else {
                let leaf_lower = leaf.to_lowercase();
                if leaf_lower.ends_with(".jar") {
                    format!("mods/{leaf}")
                } else if leaf_lower.ends_with(".zip") {
                    format!("resourcepacks/{leaf}")
                } else {
                    bail!("無法從本機路徑推斷遊戲相對路徑（請放入 mods/ 等資料夾內或直接輸入如 config/xxx）：{raw}");
                }
            }
        }
    } else if !slashed.contains('/') {
        if slashed == "." || slashed == ".." {
            bail!("目標路徑不可包含 '.' 或 '..'：{raw}");
        }
        if let Some(found) = find_leaf_match(&slashed, prev_index, server_managed_mods) {
            found
        } else {
            let lower = slashed.to_lowercase();
            if lower.ends_with(".jar") {
                format!("mods/{slashed}")
            } else if lower.ends_with(".zip") {
                format!("resourcepacks/{slashed}")
            } else {
                slashed
            }
        }
    } else {
        slashed
    };

    let norm = normalize_safe_rel_path(&candidate)?;
    if let Some(idx) = prev_index {
        let norm_lower = norm.to_lowercase();
        if let Some((canon_key, _)) = idx.iter().find(|(k, _)| k.to_lowercase() == norm_lower) {
            return Ok(canon_key.clone());
        }
    }
    Ok(norm)
}

pub fn load_fallback_server_managed_mods(workspace_root: &Path) -> Vec<String> {
    let srv_zone = workspace_root.join("06_伺服器專區");
    if !srv_zone.is_dir() {
        return Vec::new();
    }
    let mut bls: Vec<PathBuf> = std::fs::read_dir(&srv_zone)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .map(|n| {
                    let s = n.to_string_lossy();
                    s.starts_with("server-baseline-") && s.ends_with(".json")
                })
                .unwrap_or(false)
        })
        .collect();
    bls.sort();
    if let Some(bl_path) = bls.last() {
        if let Ok(txt) = std::fs::read_to_string(bl_path) {
            if let Ok(val) = serde_json::from_str::<Value>(strip_bom(&txt)) {
                if let Some(arr) = val.get("serverManagedMods").and_then(|v| v.as_array()) {
                    return arr
                        .iter()
                        .filter_map(|v| v.as_str().map(|s| s.to_string()))
                        .collect();
                }
            }
        }
    }
    Vec::new()
}

pub fn fetch_baseline_snapshot(
    repo: &str,
    base_tag: &str,
    workspace_root: &Path,
    user_agent: &str,
) -> Result<BaselineSnapshot> {
    let tools_dir = workspace_root.join("02_更新器與發佈工具");
    let baselines_dir = tools_dir.join("baselines");

    // 1. Try direct HTTPS fetch of metadata.zip (fast, no gh dependency needed for reading).
    let meta_url = if repo.eq_ignore_ascii_case(crate::REPO_SLUG) {
        METADATA_ZIP_URL.to_string()
    } else {
        format!("https://github.com/{}/releases/latest/download/metadata.zip", repo.trim().trim_matches('/'))
    };
    if let Ok(bytes) = fetch_bytes(&fresh_url(&meta_url), user_agent, 25) {
        if let Ok(m_txt) = read_zip_text_entry(&bytes, "manifest.json") {
            if let Ok(prev_manifest) = serde_json::from_str::<Manifest>(strip_bom(&m_txt)) {
                let idx_txt = read_zip_text_entry(&bytes, "file-index.json").ok().or_else(|| {
                    std::fs::read_to_string(baselines_dir.join(format!("{}_file-index.json", prev_manifest.tag))).ok()
                });
                if let Some(it) = idx_txt {
                    if let Ok(prev_index) = serde_json::from_str::<FileIndex>(strip_bom(&it)) {
                        let srv_mods = if !prev_manifest.server_managed_mods.is_empty() {
                            prev_manifest.server_managed_mods.clone()
                        } else {
                            load_fallback_server_managed_mods(workspace_root)
                        };
                        return Ok(BaselineSnapshot {
                            prev_tag: prev_manifest.tag.clone(),
                            manifest: Some(prev_manifest),
                            file_index: prev_index,
                            server_managed_mods: srv_mods,
                        });
                    }
                }
            }
        }
    }

    // 2. Fallback to `gh release view` + `gh release download` (works for private repos or fresh CDN).
    if let Some(cand_tag) = fetch_latest_github_tag(repo) {
        let tag_meta_url = if repo.eq_ignore_ascii_case(crate::REPO_SLUG) {
            metadata_zip_url_for_tag(&cand_tag)
        } else {
            format!(
                "https://github.com/{}/releases/download/{cand_tag}/metadata.zip",
                repo.trim().trim_matches('/')
            )
        };
        if let Ok(bytes) = fetch_bytes(&fresh_url(&tag_meta_url), user_agent, 25) {
            if let Ok(m_txt) = read_zip_text_entry(&bytes, "manifest.json") {
                if let Ok(prev_manifest) = serde_json::from_str::<Manifest>(strip_bom(&m_txt)) {
                    let idx_txt = read_zip_text_entry(&bytes, "file-index.json").ok().or_else(|| {
                        std::fs::read_to_string(baselines_dir.join(format!("{cand_tag}_file-index.json"))).ok()
                    });
                    if let Some(it) = idx_txt {
                        if let Ok(prev_index) = serde_json::from_str::<FileIndex>(strip_bom(&it)) {
                            let srv_mods = if !prev_manifest.server_managed_mods.is_empty() {
                                prev_manifest.server_managed_mods.clone()
                            } else {
                                load_fallback_server_managed_mods(workspace_root)
                            };
                            return Ok(BaselineSnapshot {
                                prev_tag: cand_tag,
                                manifest: Some(prev_manifest),
                                file_index: prev_index,
                                server_managed_mods: srv_mods,
                            });
                        }
                    }
                }
            }
        }

        let tmp_dl = std::env::temp_dir().join(format!("cobblemon_baseline_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp_dl);
        let _ = std::fs::create_dir_all(&tmp_dl);
        let dl_meta = new_hidden_command("gh")
            .args([
                "release",
                "download",
                &cand_tag,
                "--repo",
                repo,
                "-p",
                "metadata.zip",
                "-D",
                &tmp_dl.to_string_lossy(),
                "--clobber",
            ])
            .output();
        if let Ok(out) = dl_meta {
            let meta_zip = tmp_dl.join("metadata.zip");
            if out.status.success() && meta_zip.is_file() {
                if let Ok(bytes) = std::fs::read(&meta_zip) {
                    let _ = std::fs::remove_dir_all(&tmp_dl);
                    if let Ok(m_txt) = read_zip_text_entry(&bytes, "manifest.json") {
                        if let Ok(prev_manifest) = serde_json::from_str::<Manifest>(strip_bom(&m_txt)) {
                            let idx_txt = read_zip_text_entry(&bytes, "file-index.json").ok().or_else(|| {
                                std::fs::read_to_string(baselines_dir.join(format!("{cand_tag}_file-index.json"))).ok()
                            });
                            if let Some(it) = idx_txt {
                                if let Ok(prev_index) = serde_json::from_str::<FileIndex>(strip_bom(&it)) {
                                    let srv_mods = if !prev_manifest.server_managed_mods.is_empty() {
                                        prev_manifest.server_managed_mods.clone()
                                    } else {
                                        load_fallback_server_managed_mods(workspace_root)
                                    };
                                    return Ok(BaselineSnapshot {
                                        prev_tag: cand_tag,
                                        manifest: Some(prev_manifest),
                                        file_index: prev_index,
                                        server_managed_mods: srv_mods,
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }
        let _ = std::fs::remove_dir_all(&tmp_dl);
    }

    // 3. Local baseline fallback
    let local_bl = tools_dir.join(format!("baseline_{base_tag}_file-index.json"));
    if local_bl.is_file() {
        let txt = std::fs::read_to_string(&local_bl)?;
        let idx: FileIndex = serde_json::from_str(strip_bom(&txt))?;
        return Ok(BaselineSnapshot {
            prev_tag: base_tag.to_string(),
            manifest: None,
            file_index: idx,
            server_managed_mods: load_fallback_server_managed_mods(workspace_root),
        });
    }

    bail!("找不到任何舊版索引（GitHub 無發佈且缺少 {}）。", local_bl.display());
}

fn load_previous_baseline<F: FnMut(&str)>(
    repo: &str,
    tag: &str,
    base_tag: &str,
    baselines_dir: &Path,
    tools_dir: &Path,
    stage_root: &Path,
    log: &mut F,
) -> Result<(String, Option<Manifest>, FileIndex)> {
    let parse_metadata_zip = |bytes: &[u8], fallback_tag: &str| -> Result<(String, Manifest, FileIndex)> {
        let m_txt = read_zip_text_entry(bytes, "manifest.json")?;
        let prev_manifest: Manifest = serde_json::from_str(strip_bom(&m_txt))?;
        let resolved_tag = if !prev_manifest.tag.is_empty() {
            prev_manifest.tag.clone()
        } else {
            fallback_tag.to_string()
        };
        let idx_txt = read_zip_text_entry(bytes, "file-index.json").ok().or_else(|| {
            std::fs::read_to_string(baselines_dir.join(format!("{resolved_tag}_file-index.json"))).ok()
        });
        let Some(it) = idx_txt else {
            bail!("上一版 {resolved_tag} 的 metadata.zip 缺少 file-index.json，且本機無對應基準快取。");
        };
        let prev_index: FileIndex = serde_json::from_str(strip_bom(&it))?;
        Ok((resolved_tag, prev_manifest, prev_index))
    };

    match query_latest_github_tag(repo) {
        LatestTagQuery::Found(cand_tag) => {
            if cand_tag.eq_ignore_ascii_case(tag) {
                bail!("版本標籤 {tag} 已存在於 GitHub Release，請遞增版號後再執行！");
            }
            let prev_dl = stage_root.join("prev");
            std::fs::create_dir_all(&prev_dl)?;
            let dl_meta = new_hidden_command("gh")
                .args([
                    "release",
                    "download",
                    &cand_tag,
                    "--repo",
                    repo,
                    "-p",
                    "metadata.zip",
                    "-D",
                    &prev_dl.to_string_lossy(),
                    "--clobber",
                ])
                .output();
            if let Ok(out) = dl_meta {
                let meta_zip = prev_dl.join("metadata.zip");
                if out.status.success() && meta_zip.is_file() {
                    let bytes = std::fs::read(&meta_zip)?;
                    let (resolved_tag, prev_manifest, prev_index) =
                        parse_metadata_zip(&bytes, &cand_tag)?;
                    log(&format!("  使用 GitHub 上一版 metadata.zip：{resolved_tag}"));
                    return Ok((resolved_tag, Some(prev_manifest), prev_index));
                }
            }
            let tag_meta_url = if repo.eq_ignore_ascii_case(crate::REPO_SLUG) {
                metadata_zip_url_for_tag(&cand_tag)
            } else {
                format!(
                    "https://github.com/{}/releases/download/{cand_tag}/metadata.zip",
                    repo.trim().trim_matches('/')
                )
            };
            match fetch_bytes(&fresh_url(&tag_meta_url), "CobblemonPublisher", 25) {
                Ok(bytes) => {
                    let (resolved_tag, prev_manifest, prev_index) =
                        parse_metadata_zip(&bytes, &cand_tag)?;
                    log(&format!("  使用 HTTPS 備援讀取上一版 metadata.zip：{resolved_tag}"));
                    Ok((resolved_tag, Some(prev_manifest), prev_index))
                }
                Err(e) => {
                    bail!("已偵測到線上最新 Release ({cand_tag})，但無法下載其 metadata.zip（已中止以免抹除歷史補丁鏈）：{e}")
                }
            }
        }
        LatestTagQuery::Failed(gh_err) => {
            let meta_url = if repo.eq_ignore_ascii_case(crate::REPO_SLUG) {
                METADATA_ZIP_URL.to_string()
            } else {
                format!(
                    "https://github.com/{}/releases/latest/download/metadata.zip",
                    repo.trim().trim_matches('/')
                )
            };
            match fetch_bytes(&fresh_url(&meta_url), "CobblemonPublisher", 25) {
                Ok(bytes) => {
                    let (resolved_tag, prev_manifest, prev_index) =
                        parse_metadata_zip(&bytes, "")?;
                    if resolved_tag.eq_ignore_ascii_case(tag) {
                        bail!("版本標籤 {tag} 已存在於 GitHub Release，請遞增版號後再執行！");
                    }
                    log(&format!(
                        "  [警告] gh 查詢最新標籤失敗，已改用 HTTPS 讀取線上 metadata.zip：{resolved_tag}"
                    ));
                    Ok((resolved_tag, Some(prev_manifest), prev_index))
                }
                Err(http_err) => {
                    bail!("無法查詢線上最新 Release（gh 錯誤：{gh_err}；HTTPS 備援錯誤：{http_err}），已中止以免破壞補丁鏈。")
                }
            }
        }
        LatestTagQuery::NoReleases => {
            let local_bl = tools_dir.join(format!("baseline_{base_tag}_file-index.json"));
            if local_bl.is_file() {
                let txt = std::fs::read_to_string(&local_bl)?;
                let idx: FileIndex = serde_json::from_str(strip_bom(&txt))?;
                log(&format!("  使用本機基準索引：{} ({base_tag})", local_bl.display()));
                return Ok((base_tag.to_string(), None, idx));
            }
            bail!("找不到任何舊版索引（GitHub 尚無發佈且缺少 {}）。", local_bl.display());
        }
    }
}

struct ServerSyncMarkdownInput<'a> {
    from_tag: &'a str,
    to_tag: &'a str,
    ver_name: &'a str,
    server_patch_name: &'a str,
    server_patch_url: &'a str,
    server_patch_sha256: &'a str,
    server_patch_size: u64,
    client_patch_name: &'a str,
    client_patch_size: u64,
    release_notes: &'a str,
    apply_items: &'a [SyncActionItem],
    delete_items: &'a [SyncActionItem],
    protected_skipped: &'a [SyncActionItem],
    client_only_items: &'a [SyncActionItem],
}

fn build_server_sync_markdown(input: &ServerSyncMarkdownInput<'_>) -> String {
    let ServerSyncMarkdownInput {
        from_tag,
        to_tag,
        ver_name,
        server_patch_name,
        server_patch_url,
        server_patch_sha256,
        server_patch_size,
        client_patch_name,
        client_patch_size,
        release_notes,
        apply_items,
        delete_items,
        protected_skipped,
        client_only_items,
    } = *input;
    let srv_mb = if server_patch_size > 0 {
        server_patch_size as f64 / (1024.0 * 1024.0)
    } else {
        0.0
    };
    let cli_mb = if client_patch_size > 0 {
        client_patch_size as f64 / (1024.0 * 1024.0)
    } else {
        0.0
    };
    let mut sb = String::new();
    sb.push_str(&format!("# 伺服器同步清單：{ver_name} ({to_tag})\n\n"));
    sb.push_str(&format!(
        "> 本文件由 `cobblemon-core`（v{}，雙包自動拆分模式）自動產生，供**另一台電腦上的 AI／管理員**精準更新伺服器使用。\n",
        env!("CARGO_PKG_VERSION")
    ));
    sb.push_str("> 請注意：本整合包啟用了 `global_packs.toml` 將 `resourcepacks/` 列為全域資料包來源，因此**雙用資源包（含 `data/`）與 `config/`、`global_packs/` 都可能影響伺服端邏輯**，只更新 `mods/` 不算更新完成！\n\n");
    sb.push_str(&format!("- **版本變更**：`{from_tag}` → `{to_tag}`\n"));
    if server_patch_size > 0 {
        sb.push_str(&format!("- **伺服端專屬補丁包**：`{server_patch_name}`（{srv_mb:.2} MB，不含純客戶端光影／貼圖）\n"));
        sb.push_str(&format!("- **下載網址**：{server_patch_url}\n"));
        sb.push_str(&format!("- **SHA-256**：`{server_patch_sha256}`\n"));
    } else {
        sb.push_str("- **伺服端專屬補丁包**：（本版本無須下載任何伺服端新檔）\n");
    }
    if client_patch_size > 0 {
        sb.push_str(&format!("- **玩家端專屬補丁包**：`{client_patch_name}`（{cli_mb:.2} MB，伺服器無須下載）\n"));
    } else {
        sb.push_str("- **玩家端專屬補丁包**：（純伺服端更新，玩家 0 MB 免下載）\n");
    }
    sb.push_str("- **機器可讀檔**：`diff-summary.json`（同 Release 附件）\n\n");

    if !release_notes.trim().is_empty() {
        sb.push_str("## 版本更新說明\n");
        sb.push_str(release_notes.trim());
        sb.push_str("\n\n");
    }

    sb.push_str(&format!("## 1. 伺服器必須從補丁包解壓覆蓋的檔案（共 {} 項）\n", apply_items.len()));
    if apply_items.is_empty() {
        sb.push_str("（本版本無須覆蓋任何伺服端檔案）\n");
    } else {
        sb.push_str("| 路徑（相對於伺服器根目錄） | 變更 | 類別 | 說明 | SHA-256 |\n");
        sb.push_str("| --- | --- | --- | --- | --- |\n");
        for it in apply_items {
            sb.push_str(&format!(
                "| `{}` | {} | {} | {} | `{}` |\n",
                it.path, it.change, it.category, it.reason, it.sha256
            ));
        }
    }
    sb.push('\n');

    sb.push_str(&format!("## 2. 伺服器必須刪除的舊檔（共 {} 項）\n", delete_items.len()));
    if delete_items.is_empty() {
        sb.push_str("（本版本無須刪除任何舊檔）\n");
    } else {
        for it in delete_items {
            sb.push_str(&format!("- `{}` — {}\n", it.path, it.reason));
        }
    }
    sb.push('\n');

    sb.push_str(&format!("## 3. 純客戶端變更（伺服器免下載／略過，共 {} 項）\n", client_only_items.len()));
    if client_only_items.is_empty() {
        sb.push_str("（無純客戶端變更）\n");
    } else {
        for it in client_only_items {
            sb.push_str(&format!("- `{}`（{}）— {}\n", it.path, it.change, it.reason));
        }
    }
    sb.push('\n');

    if !protected_skipped.is_empty() {
        sb.push_str(&format!(
            "## 3.5 已自動略過的伺服器保護檔（請人工決定是否合併，共 {} 項）\n",
            protected_skipped.len()
        ));
        for it in protected_skipped {
            sb.push_str(&format!("- `{}` — {}\n", it.path, it.reason));
        }
        sb.push('\n');
    }

    sb.push_str("## 4. 伺服器本機受保護路徑（絕不可覆蓋）\n");
    for pp in DEFAULT_PROTECTED_SERVER_PATHS {
        sb.push_str(&format!("- `{pp}`\n"));
    }
    sb.push_str("\n## 5. 標準同步步驟\n");
    sb.push_str("1. 使用 `CobblemonServerUpdater.exe` 或 `cobblemon-cli server-sync`（支援 Windows / Linux）。\n");
    sb.push_str("2. 同步前務必安全存檔並停止 Minecraft 伺服器。\n");
    sb.push_str("3. 同步後檢查 `logs/latest.log`。\n");
    sb
}

fn remove_index_key_ci(map: &mut FileIndex, rel: &str) -> bool {
    let target = rel.to_lowercase();
    let matches: Vec<String> = map
        .keys()
        .filter(|k| k.to_lowercase() == target)
        .cloned()
        .collect();
    let removed = !matches.is_empty();
    for k in matches {
        map.remove(&k);
    }
    removed
}

fn get_index_entry_ci<'a>(map: &'a FileIndex, rel: &str) -> Option<&'a FileIndexEntry> {
    let target = rel.to_lowercase();
    map.get(rel).or_else(|| {
        map.iter()
            .find(|(k, _)| k.to_lowercase() == target)
            .map(|(_, v)| v)
    })
}

fn run_gh_captured<F: FnMut(&str)>(args: &[String], log: &mut F) -> Result<()> {
    let out = new_hidden_command("gh").args(args).output()?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    for line in stdout.lines() {
        let t = line.trim();
        if !t.is_empty() {
            log(&format!("  {t}"));
        }
    }
    for line in stderr.lines() {
        let t = line.trim();
        if !t.is_empty() {
            log(&format!("  [gh] {t}"));
        }
    }
    if !out.status.success() {
        bail!("gh 指令執行失敗（exit {:?}）：{}", out.status.code(), stderr.trim());
    }
    Ok(())
}

pub fn find_conflicting_releases_for_tag(releases_json: &str, tag: &str) -> Result<(Vec<u64>, bool)> {
    let mut draft_ids = Vec::new();
    let mut has_published = false;
    let stream = serde_json::Deserializer::from_str(releases_json).into_iter::<Vec<Value>>();
    for page in stream {
        let items = page?;
        for item in items {
            let item_tag = item.get("tag_name").and_then(|v| v.as_str()).unwrap_or("");
            if !item_tag.eq_ignore_ascii_case(tag) {
                continue;
            }
            let is_draft = item.get("draft").and_then(|v| v.as_bool()).unwrap_or(false);
            if is_draft {
                if let Some(id) = item.get("id").and_then(|v| v.as_u64()) {
                    draft_ids.push(id);
                }
            } else {
                has_published = true;
            }
        }
    }
    Ok((draft_ids, has_published))
}

fn cleanup_conflicting_releases_for_tag<F: FnMut(&str)>(
    repo: &str,
    tag: &str,
    log: &mut F,
) -> Result<()> {
    let endpoint = format!("repos/{repo}/releases?per_page=100");
    let mut last_err = String::new();
    let mut body: Option<String> = None;
    for attempt in 1..=3 {
        let out = new_hidden_command("gh")
            .args(["api", "--paginate", &endpoint])
            .output()?;
        if out.status.success() {
            body = Some(String::from_utf8_lossy(&out.stdout).to_string());
            break;
        }
        last_err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        if attempt < 3 {
            log(&format!(
                "  檢查既有 Release 失敗（第 {attempt}/3 次），重試中：{last_err}"
            ));
            std::thread::sleep(std::time::Duration::from_secs(attempt));
        }
    }
    let Some(body) = body else {
        bail!("無法查詢 GitHub 既有 Release 以確認標籤衝突：{last_err}");
    };
    let (draft_ids, has_published) = find_conflicting_releases_for_tag(&body, tag)?;
    if has_published {
        bail!("GitHub 上已存在正式發佈的 {tag}，請改用新版本標籤以避免覆蓋既有補丁鏈。");
    }
    for draft_id in draft_ids {
        log(&format!(
            "  發現同標籤殘留草稿 Release (id={draft_id})，正在自動清理以避免資產與 metadata.zip 錯位..."
        ));
        let args = vec![
            "api".to_string(),
            "-X".to_string(),
            "DELETE".to_string(),
            format!("repos/{repo}/releases/{draft_id}"),
        ];
        run_gh_captured(&args, log)?;
    }
    Ok(())
}

fn upload_with_retry<F: FnMut(&str)>(tag: &str, file_path: &Path, repo: &str, log: &mut F) -> Result<()> {
    let fname = file_path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    for attempt in 1..=3 {
        let sz_mb = std::fs::metadata(file_path)?.len() as f64 / (1024.0 * 1024.0);
        log(&format!("  上傳 {fname} ({sz_mb:.1} MB) [第 {attempt} 次嘗試]..."));
        let args = vec![
            "release".to_string(),
            "upload".to_string(),
            tag.to_string(),
            file_path.to_string_lossy().to_string(),
            "--repo".to_string(),
            repo.to_string(),
            "--clobber".to_string(),
        ];
        if run_gh_captured(&args, log).is_ok() {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_secs(5 * attempt as u64));
    }
    bail!("上傳多次失敗：{}", file_path.display());
}

pub fn run_publish(opts: PublishOptions) -> Result<PublishResult> {
    run_publish_with_logger(opts, |line| println!("{line}"))
}

pub fn run_publish_with_logger<F: FnMut(&str)>(
    opts: PublishOptions,
    mut log: F,
) -> Result<PublishResult> {
    let tools_dir = opts.workspace_root.join("02_更新器與發佈工具");
    let baselines_dir = tools_dir.join("baselines");
    let products_root = opts.workspace_root.join("05_成品區");
    let dist_dir = tools_dir.join("dist");

    let is_overlay = !opts.overlay_files.is_empty()
        || !opts.delete_rel_paths.is_empty()
        || !opts.server_only_files.is_empty()
        || !opts.server_only_delete_rel_paths.is_empty();

    let (src_ver_dir_opt, src_ver_name) = if !is_overlay {
        let raw_src = opts
            .source_dir
            .ok_or_else(|| anyhow::anyhow!("完整比對模式請指定 --source-dir。"))?;
        let resolved = resolve_version_dir(&raw_src)
            .ok_or_else(|| anyhow::anyhow!("找不到有效的版本資料夾（需包含 mods）：{}", raw_src.display()))?;
        let leaf = resolved
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        (Some(resolved), leaf)
    } else {
        (None, String::new())
    };

    let mut tag = opts
        .tag
        .ok_or_else(|| anyhow::anyhow!("版本標籤 --tag 不可為空。"))?
        .trim()
        .to_string();
    if tag.is_empty() {
        bail!("版本標籤不可為空。");
    }
    if let Some(rest) = tag.strip_prefix('V') {
        tag = format!("v{rest}");
    } else if !tag.starts_with('v') {
        tag = format!("v{tag}");
    }
    let version_name = opts
        .version_name
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("方可夢 {}", &tag[1..]));

    let stage_root = tools_dir.join("_staging").join(&tag);
    if stage_root.exists() {
        let _ = std::fs::remove_dir_all(&stage_root);
    }
    std::fs::create_dir_all(&stage_root)?;

    let final_out_dir = opts.out_dir.unwrap_or_else(|| {
        if opts.dry_run {
            opts.workspace_root.join("03_差異補丁輸出區").join(&tag)
        } else {
            stage_root.join("out")
        }
    });
    std::fs::create_dir_all(&final_out_dir)?;

    log("============================================================");
    if is_overlay {
        log("  方可夢整合包 — 快推模式（免重封底包）");
    } else {
        log("  方可夢整合包 — 純增量補丁發佈工具");
    }
    log(&format!(
        "  標籤：{tag} | 基準：{} | 名稱：{version_name}{}",
        opts.base_tag,
        if opts.dry_run { " [DryRun]" } else { "" }
    ));
    log("============================================================");

    log("[1/4] 讀取基準舊版索引...");
    let (prev_tag, prev_manifest, prev_index) = load_previous_baseline(
        &opts.repo,
        &tag,
        &opts.base_tag,
        &baselines_dir,
        &tools_dir,
        &stage_root,
        &mut log,
    )?;

    let fallback_srv_mods = prev_manifest
        .as_ref()
        .map(|m| m.server_managed_mods.clone())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| load_fallback_server_managed_mods(&opts.workspace_root));

    let file_index: FileIndex;
    let effective_src_dir: PathBuf;
    let mut overlay_rels: HashSet<String> = HashSet::new();

    if is_overlay {
        log(&format!("[2/4] 正在以 {prev_tag} 索引為基底套用快推檔案..."));
        let mut idx_map = prev_index.clone();
        let overlay_root = stage_root.join("overlay_root");
        std::fs::create_dir_all(&overlay_root)?;

        for spec in &opts.overlay_files {
            let (rel, local_path, _) = resolve_overlay_mapping(spec, &products_root)?;
            if is_excluded_rel_path(&rel, None) {
                bail!("目標路徑屬於排除清單，無法快推：{rel}");
            }
            let dst = overlay_root.join(&rel);
            if let Some(p) = dst.parent() {
                std::fs::create_dir_all(p)?;
            }
            std::fs::copy(&local_path, &dst)?;
            let sz = std::fs::metadata(&dst)?.len();
            let sha = compute_sha256(&dst)?;
            remove_index_key_ci(&mut idx_map, &rel);
            idx_map.insert(rel.clone(), FileIndexEntry { sha256: sha, size: sz });
            overlay_rels.insert(rel.to_lowercase());
            log(&format!(
                "  + Overlay: {rel} ({:.2} MB)",
                sz as f64 / (1024.0 * 1024.0)
            ));
        }

        let mut conflicts = Vec::new();
        let mut resolved_deletes = Vec::new();
        for del_raw in &opts.delete_rel_paths {
            let del_rel = resolve_delete_rel_path(del_raw, Some(&prev_index), &fallback_srv_mods)?;
            if overlay_rels.contains(&del_rel.to_lowercase()) {
                conflicts.push(del_rel.clone());
            }
            resolved_deletes.push(del_rel);
        }
        if !conflicts.is_empty() {
            bail!(
                "同一檔案不可同時出現在「新增／更新」與「刪除」清單：{}",
                conflicts.join("、")
            );
        }
        for del_rel in resolved_deletes {
            if remove_index_key_ci(&mut idx_map, &del_rel) {
                log(&format!("  - Delete: {del_rel}"));
            } else {
                log(&format!(
                    "  [警告] 基準索引 ({prev_tag}) 中找不到要刪除的路徑：{del_rel}"
                ));
            }
        }
        file_index = idx_map;
        effective_src_dir = overlay_root;
    } else {
        log("[2/4] 正在使用 Rayon 平行計算版本資料夾 SHA-256 索引...");
        let src_dir = src_ver_dir_opt.unwrap();
        let vn_ref = src_ver_name.clone();
        file_index = build_file_index_parallel(&src_dir, |rel| {
            is_excluded_rel_path(rel, Some(&vn_ref))
        })?;
        effective_src_dir = src_dir;
    }

    let mut managed_mods: Vec<String> = file_index
        .keys()
        .filter(|k| {
            let l = k.to_lowercase();
            l.starts_with("mods/") && l.ends_with(".jar")
        })
        .filter_map(|k| k.rsplit('/').next().map(|s| s.to_string()))
        .collect();
    managed_mods.sort_by_key(|a| a.to_lowercase());

    let file_index_json = serde_json::to_string_pretty(&file_index)?;
    let file_index_path = final_out_dir.join("file-index.json");
    write_text_utf8_no_bom(&file_index_path, &file_index_json)?;
    log(&format!(
        "  索引完成：共 {} 檔（mods={}）",
        file_index.len(),
        managed_mods.len()
    ));

    // Diff calculation
    log("[3/4] 正在計算差異並打包純增量補丁...");
    let mut added: Vec<String> = Vec::new();
    let mut modified: Vec<String> = Vec::new();
    let mut deleted: Vec<String> = Vec::new();
    let mut group_stats: BTreeMap<String, usize> = BTreeMap::new();

    for (k, v) in &file_index {
        match prev_index.get(k) {
            None => {
                added.push(k.clone());
                *group_stats.entry(get_diff_group(k).to_string()).or_insert(0) += 1;
            }
            Some(old_v) if !old_v.sha256.eq_ignore_ascii_case(&v.sha256) => {
                modified.push(k.clone());
                *group_stats.entry(get_diff_group(k).to_string()).or_insert(0) += 1;
            }
            _ => {}
        }
    }
    for k in prev_index.keys() {
        if is_excluded_rel_path(k, None) {
            continue;
        }
        if !file_index.contains_key(k) {
            deleted.push(k.clone());
            *group_stats.entry(get_diff_group(k).to_string()).or_insert(0) += 1;
        }
    }

    if added.is_empty()
        && modified.is_empty()
        && deleted.is_empty()
        && opts.server_only_files.is_empty()
        && opts.server_only_delete_rel_paths.is_empty()
    {
        bail!("所有指定檔案與上一版 ({prev_tag}) 完全相同，無須發佈。");
    }

    let mut srv_deletes_norm = Vec::new();
    for sd_raw in &opts.server_only_delete_rel_paths {
        let sd_rel = resolve_delete_rel_path(sd_raw, Some(&prev_index), &fallback_srv_mods)?;
        srv_deletes_norm.push(sd_rel);
    }

    let release_notes = match opts.release_notes.filter(|s| !s.trim().is_empty()) {
        Some(n) => n,
        None => {
            let mut lines = Vec::new();
            let is_jar_path = |s: &str| {
                let l = s.to_lowercase();
                l.starts_with("mods/") && l.ends_with(".jar")
            };
            let added_mods: Vec<_> = added.iter().filter(|s| is_jar_path(s)).filter_map(|s| s.rsplit('/').next()).collect();
            let mod_mods: Vec<_> = modified.iter().filter(|s| is_jar_path(s)).filter_map(|s| s.rsplit('/').next()).collect();
            let del_mods: Vec<_> = deleted.iter().filter(|s| is_jar_path(s)).filter_map(|s| s.rsplit('/').next()).collect();
            if !added_mods.is_empty() { lines.push(format!("• 新增模組：{}", added_mods.join("、"))); }
            if !mod_mods.is_empty() { lines.push(format!("• 更新模組：{}", mod_mods.join("、"))); }
            if !del_mods.is_empty() { lines.push(format!("• 移除舊模組：{}", del_mods.join("、"))); }
            if !opts.server_only_files.is_empty() {
                let names: Vec<_> = opts.server_only_files.iter().filter_map(|s| Path::new(s.split('=').next_back().unwrap_or(s)).file_name().map(|n| n.to_string_lossy().to_string())).collect();
                lines.push(format!("• 純伺服端更新（玩家免下載）：{}", names.join("、")));
            }
            if !srv_deletes_norm.is_empty() {
                lines.push(format!("• 移除純伺服端舊檔：{}", srv_deletes_norm.join("、")));
            }
            if lines.is_empty() {
                lines.push(format!("• {version_name} 常規維護與檔案同步"));
            }
            lines.join("\n")
        }
    };

    let base_url = release_download_base_url_for_repo(&opts.repo, &tag);
    let client_patch_name = format!("patch-client-{prev_tag}-to-{tag}.zip");
    let server_patch_name = format!("patch-server-{prev_tag}-to-{tag}.zip");
    let mut files_to_upload: Vec<PathBuf> = Vec::new();

    // Classify server vs client actions FIRST so we can build cleanly split ZIPs!
    let mut client_zip_files: Vec<String> = Vec::new();
    let mut client_delete_files: Vec<String> = Vec::new();
    let mut server_zip_files: Vec<String> = Vec::new();
    let mut server_zip_seen: HashSet<String> = HashSet::new();
    let srv_root = stage_root.join("server_patch_root");
    std::fs::create_dir_all(&srv_root)?;

    let mut server_apply: Vec<SyncActionItem> = Vec::new();
    let mut server_delete: Vec<SyncActionItem> = Vec::new();
    let mut server_protected: Vec<SyncActionItem> = Vec::new();
    let mut client_only: Vec<SyncActionItem> = Vec::new();
    let mut all_patch_metas: Vec<DiffPatchMeta> = Vec::new();

    for (change, list) in [("added", &added), ("modified", &modified)] {
        for k in list {
            let full = effective_src_dir.join(k);
            let cls = classify_file_for_sync(k, change, Some(&full));
            let entry = &file_index[k];
            if cls.scope != "server-only" {
                client_zip_files.push(k.clone());
            }
            if cls.scope == "both" || cls.scope == "server-only" {
                let dst = srv_root.join(k);
                if let Some(p) = dst.parent() {
                    std::fs::create_dir_all(p)?;
                }
                std::fs::copy(&full, &dst)?;
                if server_zip_seen.insert(k.to_lowercase()) {
                    server_zip_files.push(k.clone());
                }
            }
            let src_patch = if cls.scope == "client-only" {
                client_patch_name.clone()
            } else {
                server_patch_name.clone()
            };
            let rec = SyncActionItem {
                source_patch: src_patch,
                path: k.clone(),
                change: change.to_string(),
                category: cls.category,
                scope: cls.scope.clone(),
                reason: cls.reason,
                sha256: entry.sha256.clone(),
                size: entry.size,
            };
            match cls.scope.as_str() {
                "client-only" => client_only.push(rec),
                "server-protected" => server_protected.push(rec),
                _ => server_apply.push(rec),
            }
        }
    }

    for k in &deleted {
        let cls = classify_file_for_sync(k, "deleted", None);
        if cls.scope != "server-only" {
            client_delete_files.push(k.clone());
        }
        let src_patch = if cls.scope == "client-only" {
            client_patch_name.clone()
        } else {
            server_patch_name.clone()
        };
        let rec = SyncActionItem {
            source_patch: src_patch,
            path: k.clone(),
            change: "deleted".to_string(),
            category: cls.category,
            scope: cls.scope.clone(),
            reason: cls.reason,
            sha256: String::new(),
            size: 0,
        };
        match cls.scope.as_str() {
            "client-only" => client_only.push(rec),
            "server-protected" => server_protected.push(rec),
            _ => server_delete.push(rec),
        }
    }

    // Pre-check server-only files against prev_index & server-only deletes to prevent duplicate/conflicting releases
    let srv_del_set: HashSet<String> = srv_deletes_norm.iter().map(|s| s.to_lowercase()).collect();
    let mut srv_conflicts = Vec::new();
    let mut overlay_srv_overlap = Vec::new();
    let mut resolved_server_only: Vec<(String, PathBuf, u64, String, bool)> = Vec::new();
    for spec in &opts.server_only_files {
        let (rel, local_path, _) = resolve_overlay_mapping(spec, &products_root)?;
        let rel_lower = rel.to_lowercase();
        if srv_del_set.contains(&rel_lower) {
            srv_conflicts.push(rel.clone());
        }
        if overlay_rels.contains(&rel_lower) {
            overlay_srv_overlap.push(rel.clone());
        }
        let sz = std::fs::metadata(&local_path)?.len();
        let sha = compute_sha256(&local_path)?;
        let is_dup = get_index_entry_ci(&prev_index, &rel)
            .map(|old| old.sha256.eq_ignore_ascii_case(&sha))
            .unwrap_or(false);
        if is_dup {
            log(&format!("  [警告] {rel} 內容與上一版 ({prev_tag}) 完全相同！"));
        }
        resolved_server_only.push((rel, local_path, sz, sha, is_dup));
    }
    if !srv_conflicts.is_empty() {
        bail!(
            "同一純伺服端檔案不可同時出現在「新增／更新」與「刪除」清單：{}",
            srv_conflicts.join("、")
        );
    }
    if !overlay_srv_overlap.is_empty() {
        bail!(
            "同一檔案不可同時出現在一般 --overlay 與 --server-only 清單：{}",
            overlay_srv_overlap.join("、")
        );
    }

    if added.is_empty()
        && modified.is_empty()
        && deleted.is_empty()
        && srv_deletes_norm.is_empty()
        && !resolved_server_only.is_empty()
        && resolved_server_only.iter().all(|(_, _, _, _, is_dup)| *is_dup)
    {
        bail!("所有指定的純伺服端檔案與上一版 ({prev_tag}) 完全相同，無須重複發佈。");
    }

    // Add explicit --server-only files ONLY into server_patch_root (0 MB for players!)
    for (rel, local_path, sz, sha, _) in resolved_server_only {
        let dst = srv_root.join(&rel);
        if let Some(p) = dst.parent() {
            std::fs::create_dir_all(p)?;
        }
        std::fs::copy(&local_path, &dst)?;
        if server_zip_seen.insert(rel.to_lowercase()) {
            server_zip_files.push(rel.clone());
        }
        server_apply.push(SyncActionItem {
            source_patch: server_patch_name.clone(),
            path: rel.clone(),
            change: "server-only".to_string(),
            category: get_diff_group(&rel).to_string(),
            scope: "server-only".to_string(),
            reason: "純伺服端檔案（玩家免下載）".to_string(),
            sha256: sha,
            size: sz,
        });
        *group_stats.entry(get_diff_group(&rel).to_string()).or_insert(0) += 1;
        log(&format!(
            "  + [Server-Only] {rel} ({:.2} MB)",
            sz as f64 / (1024.0 * 1024.0)
        ));
    }

    // Build client split patch (only if client has files)
    let (c_size, c_hash, c_url) = if !client_zip_files.is_empty() {
        let client_zip = final_out_dir.join(&client_patch_name);
        let sz = build_patch_zip(&effective_src_dir, &client_zip_files, &client_zip)?;
        let sha = compute_sha256(&client_zip)?;
        let url = format!("{base_url}/{client_patch_name}");
        files_to_upload.push(client_zip);
        all_patch_metas.push(DiffPatchMeta {
            from_tag: prev_tag.clone(),
            to_tag: tag.clone(),
            file_name: client_patch_name.clone(),
            url: url.clone(),
            sha256: sha.clone(),
            size: sz,
        });
        log(&format!(
            "  [Client Patch] {client_patch_name} ({} 檔, {:.2} MB)",
            client_zip_files.len(),
            sz as f64 / (1024.0 * 1024.0)
        ));
        (sz, sha, url)
    } else {
        log("  [Client Patch] 無客戶端檔案變更，略過打包（玩家免下載）");
        (0, String::new(), String::new())
    };

    // Build server split patch (only if server has files)
    let (s_size, s_hash, s_url) = if !server_zip_files.is_empty() {
        let srv_zip = final_out_dir.join(&server_patch_name);
        let sz = build_patch_zip(&srv_root, &server_zip_files, &srv_zip)?;
        let sha = compute_sha256(&srv_zip)?;
        let url = format!("{base_url}/{server_patch_name}");
        files_to_upload.push(srv_zip);
        all_patch_metas.push(DiffPatchMeta {
            from_tag: prev_tag.clone(),
            to_tag: tag.clone(),
            file_name: server_patch_name.clone(),
            url: url.clone(),
            sha256: sha.clone(),
            size: sz,
        });
        log(&format!(
            "  [Server Patch] {server_patch_name} ({} 檔, {:.2} MB)",
            server_zip_files.len(),
            sz as f64 / (1024.0 * 1024.0)
        ));
        (sz, sha, url)
    } else {
        log("  [Server Patch] 無伺服端檔案變更，略過打包（免停服同步）");
        (0, String::new(), String::new())
    };

    let mut patches: Vec<PatchInfo> = prev_manifest
        .as_ref()
        .map(|m| m.patches.clone())
        .unwrap_or_default();
    patches.push(PatchInfo {
        from_tag: prev_tag.clone(),
        to_tag: tag.clone(),
        file_name: if c_size > 0 { client_patch_name.clone() } else { String::new() },
        url: c_url.clone(),
        sha256: c_hash.clone(),
        size: c_size,
        release_notes: release_notes.clone(),
        delete_files: client_delete_files,
    });

    let primary_meta = if s_size > 0 {
        DiffPatchMeta {
            from_tag: prev_tag.clone(),
            to_tag: tag.clone(),
            file_name: server_patch_name.clone(),
            url: s_url.clone(),
            sha256: s_hash.clone(),
            size: s_size,
        }
    } else {
        DiffPatchMeta {
            from_tag: prev_tag.clone(),
            to_tag: tag.clone(),
            file_name: if c_size > 0 { client_patch_name.clone() } else { String::new() },
            url: c_url.clone(),
            sha256: c_hash.clone(),
            size: c_size,
        }
    };

    for sd_rel in &srv_deletes_norm {
        log(&format!("  - [Server-Only Delete] {sd_rel}"));
        server_delete.push(SyncActionItem {
            source_patch: server_patch_name.clone(),
            path: sd_rel.clone(),
            change: "deleted".to_string(),
            category: get_diff_group(sd_rel).to_string(),
            scope: "server-only".to_string(),
            reason: "移除純伺服端舊檔（玩家端無需處理）".to_string(),
            sha256: String::new(),
            size: 0,
        });
        *group_stats.entry(get_diff_group(sd_rel).to_string()).or_insert(0) += 1;
    }

    // Authoritative serverManagedMods
    let mut srv_managed_set: HashSet<String> = HashSet::new();
    let mut srv_managed_case_map: BTreeMap<String, String> = BTreeMap::new();
    fn add_srv_mod(
        set: &mut HashSet<String>,
        map: &mut BTreeMap<String, String>,
        name: String,
    ) {
        let lower = name.to_lowercase();
        if set.insert(lower.clone()) {
            map.insert(lower, name);
        }
    }
    for m in &fallback_srv_mods {
        if !m.trim().is_empty() {
            add_srv_mod(&mut srv_managed_set, &mut srv_managed_case_map, m.trim().to_string());
        }
    }
    if !srv_managed_set.is_empty() {
        for del in &deleted {
            if del.to_lowercase().starts_with("mods/") && del.to_lowercase().ends_with(".jar") {
                if let Some(leaf) = del.rsplit('/').next() {
                    let l = leaf.to_lowercase();
                    srv_managed_set.remove(&l);
                    srv_managed_case_map.remove(&l);
                }
            }
        }
        for sai in &server_apply {
            let lp = sai.path.to_lowercase();
            if lp.starts_with("mods/") && lp.ends_with(".jar") {
                if let Some(leaf) = sai.path.rsplit('/').next() {
                    add_srv_mod(&mut srv_managed_set, &mut srv_managed_case_map, leaf.to_string());
                }
            }
        }
        let srv_only_dir = opts.workspace_root.join("06_伺服器專區").join("server_only_mods");
        if srv_only_dir.is_dir() {
            for e in std::fs::read_dir(&srv_only_dir)?.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if name.to_lowercase().ends_with(".jar") {
                    add_srv_mod(&mut srv_managed_set, &mut srv_managed_case_map, name);
                }
            }
        }
        for sd in &srv_deletes_norm {
            if sd.to_lowercase().starts_with("mods/") && sd.to_lowercase().ends_with(".jar") {
                if let Some(leaf) = sd.rsplit('/').next() {
                    let l = leaf.to_lowercase();
                    srv_managed_set.remove(&l);
                    srv_managed_case_map.remove(&l);
                }
            }
        }
    }
    let server_managed_mods: Vec<String> = srv_managed_case_map.into_values().collect();
    let effective_base_tag = prev_manifest
        .as_ref()
        .map(|m| m.base_tag.clone())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| opts.base_tag.clone());
    let published_iso = Utc::now().to_rfc3339();

    let added_count = added.len();
    let modified_count = modified.len();
    let deleted_count = deleted.len() + srv_deletes_norm.len();

    let diff_summary = DiffSummary {
        schema_version: 2,
        from_tag: prev_tag.clone(),
        to_tag: tag.clone(),
        base_tag: effective_base_tag.clone(),
        version_name: version_name.clone(),
        published_at: published_iso.clone(),
        patch: Some(all_patch_metas.first().cloned().unwrap_or(primary_meta.clone())),
        patches: all_patch_metas.clone(),
        category_stats: group_stats,
        server_actions: ServerActions {
            apply_from_patch: server_apply.clone(),
            delete_on_server: server_delete.clone(),
            server_protected_skipped: server_protected.clone(),
            protected_server_paths: DEFAULT_PROTECTED_SERVER_PATHS
                .iter()
                .map(|s| s.to_string())
                .collect(),
        },
        client_only_changes: client_only.clone(),
        added,
        modified,
        deleted,
    };
    let diff_json = serde_json::to_string_pretty(&diff_summary)?;
    let diff_path = final_out_dir.join("diff-summary.json");
    write_text_utf8_no_bom(&diff_path, &diff_json)?;

    let sync_md = build_server_sync_markdown(&ServerSyncMarkdownInput {
        from_tag: &prev_tag,
        to_tag: &tag,
        ver_name: &version_name,
        server_patch_name: &server_patch_name,
        server_patch_url: &s_url,
        server_patch_sha256: &s_hash,
        server_patch_size: s_size,
        client_patch_name: &client_patch_name,
        client_patch_size: c_size,
        release_notes: &release_notes,
        apply_items: &server_apply,
        delete_items: &server_delete,
        protected_skipped: &server_protected,
        client_only_items: &client_only,
    });
    let sync_md_path = final_out_dir.join("server-sync.md");
    write_text_utf8_no_bom(&sync_md_path, &sync_md)?;

    // Copy updater executables from dist/
    let client_exe_src = dist_dir.join("CobblemonUpdater.exe");
    let server_exe_src = dist_dir.join("CobblemonServerUpdater.exe");
    let client_exe_out = final_out_dir.join("CobblemonUpdater.exe");
    let server_exe_out = final_out_dir.join("CobblemonServerUpdater.exe");

    let updater_exe_info = if client_exe_src.is_file() {
        std::fs::copy(&client_exe_src, &client_exe_out)?;
        let ver = read_exe_product_version(&client_exe_out)
            .or_else(|| prev_manifest.as_ref().and_then(|m| m.updater_exe.as_ref()).map(|u| u.version.clone()))
            .unwrap_or_else(|| "3.0.0".to_string());
        Some(UpdaterExeInfo {
            version: ver,
            url: format!("{base_url}/CobblemonUpdater.exe"),
            sha256: compute_sha256(&client_exe_out)?,
            size: std::fs::metadata(&client_exe_out)?.len(),
        })
    } else {
        prev_manifest.as_ref().and_then(|m| m.updater_exe.clone())
    };

    let server_updater_exe_info = if server_exe_src.is_file() {
        std::fs::copy(&server_exe_src, &server_exe_out)?;
        let ver = read_exe_product_version(&server_exe_out)
            .or_else(|| prev_manifest.as_ref().and_then(|m| m.server_updater_exe.as_ref()).map(|u| u.version.clone()))
            .unwrap_or_else(|| "2.0.0".to_string());
        Some(UpdaterExeInfo {
            version: ver,
            url: format!("{base_url}/CobblemonServerUpdater.exe"),
            sha256: compute_sha256(&server_exe_out)?,
            size: std::fs::metadata(&server_exe_out)?.len(),
        })
    } else {
        prev_manifest.as_ref().and_then(|m| m.server_updater_exe.clone())
    };

    let manifest = Manifest {
        schema_version: 2,
        mode: "patch-only".to_string(),
        tag: tag.clone(),
        base_tag: effective_base_tag,
        version_name: version_name.clone(),
        published_at: published_iso,
        release_notes: release_notes.clone(),
        updater_exe: updater_exe_info.clone(),
        server_updater_exe: server_updater_exe_info.clone(),
        patches,
        managed_mods,
        server_managed_mods: server_managed_mods.clone(),
    };
    let manifest_json = serde_json::to_string_pretty(&manifest)?;
    write_text_utf8_no_bom(&final_out_dir.join("manifest.json"), &manifest_json)?;

    let meta_zip_path = final_out_dir.join("metadata.zip");
    let meta_sz = pack_metadata_zip(&meta_zip_path, &manifest_json, &diff_json, &file_index_json, &sync_md)?;
    log(&format!(
        "  已封裝中繼檔：metadata.zip ({:.1} KB, serverManagedMods={})",
        meta_sz as f64 / 1024.0,
        server_managed_mods.len()
    ));

    let published_baseline = BaselineSnapshot {
        prev_tag: tag.clone(),
        manifest: Some(manifest),
        file_index,
        server_managed_mods,
    };

    if opts.dry_run {
        let _ = std::fs::remove_dir_all(&stage_root);
        log(&format!("[DryRun] 打包完成（未上傳 GitHub）：{}", final_out_dir.display()));
        return Ok(PublishResult {
            tag,
            version_name,
            out_dir: final_out_dir,
            release_url: None,
            client_patch_size: c_size,
            server_patch_size: s_size,
            added_count,
            modified_count,
            deleted_count,
            baseline: published_baseline,
        });
    }

    log("[4/4] 正在建立 GitHub Draft Release 並上傳資產...");
    let upd_ver = updater_exe_info.as_ref().map(|u| u.version.as_str()).unwrap_or("3.0.0");
    let srv_ver = server_updater_exe_info.as_ref().map(|u| u.version.as_str()).unwrap_or("2.0.0");
    let notes_md = format!(
        "{release_notes}\n\n---\n- **玩家更新**：下載 `CobblemonUpdater.exe`（v{upd_ver}）\n- **伺服器管理員**：下載 `CobblemonServerUpdater.exe`（v{srv_ver}）\n- **伺服器 AI 手冊**：[docs/SERVER_AI_README.md](https://github.com/{}/blob/main/docs/SERVER_AI_README.md)\n- **中繼清單**：全部 JSON 與 `server-sync.md` 已封裝於 `metadata.zip`\n",
        opts.repo
    );
    let notes_file = stage_root.join("notes.md");
    write_text_utf8_no_bom(&notes_file, &notes_md)?;

    let mut create_args: Vec<String> = vec![
        "release".into(),
        "create".into(),
        tag.clone(),
        meta_zip_path.to_string_lossy().to_string(),
    ];
    if client_exe_out.is_file() {
        create_args.push(client_exe_out.to_string_lossy().to_string());
    }
    if server_exe_out.is_file() {
        create_args.push(server_exe_out.to_string_lossy().to_string());
    }
    create_args.extend([
        "--repo".into(),
        opts.repo.clone(),
        "--title".into(),
        format!("{version_name} ({tag})"),
        "--notes-file".into(),
        notes_file.to_string_lossy().to_string(),
        "--draft".into(),
    ]);

    cleanup_conflicting_releases_for_tag(&opts.repo, &tag, &mut log)?;
    run_gh_captured(&create_args, &mut log)?;

    for fp in &files_to_upload {
        upload_with_retry(&tag, fp, &opts.repo, &mut log)?;
    }

    let edit_args = vec![
        "release".to_string(),
        "edit".to_string(),
        tag.clone(),
        "--repo".to_string(),
        opts.repo.clone(),
        "--draft=false".to_string(),
        "--latest".to_string(),
    ];
    run_gh_captured(&edit_args, &mut log)?;

    std::fs::create_dir_all(&baselines_dir)?;
    std::fs::copy(&file_index_path, baselines_dir.join(format!("{tag}_file-index.json")))?;
    std::fs::copy(&diff_path, baselines_dir.join(format!("{tag}_diff-summary.json")))?;
    std::fs::copy(&sync_md_path, baselines_dir.join(format!("{tag}_server-sync.md")))?;
    let _ = std::fs::remove_dir_all(&stage_root);

    let url = format!("https://github.com/{}/releases/tag/{tag}", opts.repo);
    log(&format!("發佈成功！{version_name} ({tag})"));
    log(&format!("Release：{url}"));

    Ok(PublishResult {
        tag,
        version_name,
        out_dir: final_out_dir,
        release_url: Some(url),
        client_patch_size: c_size,
        server_patch_size: s_size,
        added_count,
        modified_count,
        deleted_count,
        baseline: published_baseline,
    })
}

pub fn verify_manifest_with_logger<F: FnMut(&str)>(user_agent: &str, mut log: F) -> Result<()> {
    let raw = fetch_manifest_json(user_agent, 25)?;
    let manifest: Manifest = serde_json::from_str(&raw)?;
    log(&format!("Tag: {} ({})", manifest.tag, manifest.version_name));
    log(&format!("BaseTag: {}", manifest.base_tag));
    log(&format!(
        "ManagedMods: {} | ServerManagedMods: {}",
        manifest.managed_mods.len(),
        manifest.server_managed_mods.len()
    ));
    let mut failed = 0usize;
    if let Some(ref u) = manifest.updater_exe {
        let (ok, info) = head_check(&u.url, user_agent);
        log(&format!("  [{}] Client Updater v{}: {info}", if ok { "OK" } else { "FAIL" }, u.version));
        if !ok {
            failed += 1;
        }
    }
    if let Some(ref su) = manifest.server_updater_exe {
        let (ok, info) = head_check(&su.url, user_agent);
        log(&format!("  [{}] Server Updater v{}: {info}", if ok { "OK" } else { "FAIL" }, su.version));
        if !ok {
            failed += 1;
        }
    }
    for p in &manifest.patches {
        if p.url.is_empty() {
            continue;
        }
        let (ok, info) = head_check(&p.url, user_agent);
        log(&format!("  [{}] Client Patch {} ({} -> {}): {info}", if ok { "OK" } else { "FAIL" }, p.file_name, p.from_tag, p.to_tag));
        if !ok {
            failed += 1;
        }
    }
    if let Ok(diff_raw) = fetch_diff_summary_json(&manifest.tag, user_agent, 25) {
        if let Ok(diff) = serde_json::from_str::<DiffSummary>(&diff_raw) {
            for dp in &diff.patches {
                if dp.url.is_empty() {
                    continue;
                }
                if manifest.patches.iter().any(|mp| mp.url == dp.url) {
                    continue;
                }
                let (ok, info) = head_check(&dp.url, user_agent);
                log(&format!("  [{}] Split Patch {} ({} -> {}): {info}", if ok { "OK" } else { "FAIL" }, dp.file_name, dp.from_tag, dp.to_tag));
                if !ok {
                    failed += 1;
                }
            }
        }
    }
    if failed > 0 {
        bail!("Manifest 驗證失敗：{failed} 個資源無法存取。");
    }
    log("ALL OK");
    Ok(())
}
