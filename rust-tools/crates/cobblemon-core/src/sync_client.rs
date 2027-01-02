use crate::hash::compute_sha256;
use crate::net::{download_file, is_safe_https_url};
use crate::path_safety::{
    clear_readonly_if_exists, contains_path_boundary, format_bytes, normalize_rel,
    resolve_safe_child_path, strip_bom, write_text_utf8_no_bom,
};
use crate::protection::personal;
use crate::schema::{ClientUserSettings, PatchInfo, UpdaterState};
use anyhow::{bail, Context, Result};
use chrono::Utc;
use std::collections::HashSet;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use sysinfo::System;
use zip::ZipArchive;

pub fn resolve_version_dir(selected_path: &Path) -> Option<PathBuf> {
    if !selected_path.exists() {
        return None;
    }
    if selected_path.join("mods").is_dir() || selected_path.join("options.txt").is_file() {
        return Some(selected_path.to_path_buf());
    }
    let roots = [
        selected_path.join(".minecraft").join("versions"),
        selected_path.join("versions"),
    ];
    for root in roots {
        if !root.is_dir() {
            continue;
        }
        let mut candidates = Vec::new();
        if let Ok(entries) = std::fs::read_dir(&root) {
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() && (p.join("mods").is_dir() || p.join("options.txt").is_file()) {
                    candidates.push(p);
                }
            }
        }
        if candidates.len() == 1 {
            return candidates.into_iter().next();
        }
        if candidates.len() > 1 {
            if let Some(c) = candidates.iter().find(|p| {
                p.file_name()
                    .map(|n| n.to_string_lossy().to_lowercase().contains("cobblemon"))
                    .unwrap_or(false)
            }) {
                return Some(c.clone());
            }
            return candidates.into_iter().next();
        }
    }
    None
}

pub fn find_pcl_exe(version_dir: &Path) -> Option<PathBuf> {
    let mut cur = Some(version_dir);
    for _ in 0..5 {
        let dir = cur?;
        let candidate = dir.join("Plain Craft Launcher 2.exe");
        if candidate.is_file() {
            return Some(candidate);
        }
        cur = dir.parent();
    }
    None
}

pub fn is_version_running(version_dir: &Path) -> bool {
    let norm = version_dir
        .to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_lowercase();
    if norm.is_empty() {
        return false;
    }
    let mut sys = System::new();
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    for proc_info in sys.processes().values() {
        let name = proc_info.name().to_string_lossy().to_lowercase();
        if !name.contains("java") {
            continue;
        }
        let cmdline = proc_info
            .cmd()
            .iter()
            .map(|s| s.to_string_lossy().replace('\\', "/").to_lowercase())
            .collect::<Vec<_>>()
            .join(" ");
        let exe = proc_info
            .exe()
            .map(|p| p.to_string_lossy().replace('\\', "/").to_lowercase())
            .unwrap_or_default();
        let cwd = proc_info
            .cwd()
            .map(|p| p.to_string_lossy().replace('\\', "/").trim_end_matches('/').to_lowercase())
            .unwrap_or_default();
        if contains_path_boundary(&cmdline, &norm)
            || contains_path_boundary(&exe, &norm)
            || (!cwd.is_empty() && (cwd == norm || cwd.starts_with(&format!("{norm}/"))))
        {
            return true;
        }
    }
    false
}

pub fn default_client_settings_path() -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(local) = dirs::data_local_dir() {
            return local.join("CobblemonAutoUpdater").join("settings.json");
        }
    }
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("CobblemonAutoUpdater")
        .join("settings.json")
}

pub fn load_client_settings(path: &Path) -> ClientUserSettings {
    if let Ok(txt) = std::fs::read_to_string(path) {
        if let Ok(s) = serde_json::from_str::<ClientUserSettings>(strip_bom(&txt)) {
            return s;
        }
    }
    ClientUserSettings::default()
}

pub fn save_client_settings(path: &Path, settings: &ClientUserSettings) -> Result<()> {
    let json = serde_json::to_string_pretty(settings)?;
    write_text_utf8_no_bom(path, &json)
}

pub fn load_updater_state(version_dir: &Path) -> UpdaterState {
    let p = version_dir.join("updater_state.json");
    if let Ok(txt) = std::fs::read_to_string(&p) {
        if let Ok(s) = serde_json::from_str::<UpdaterState>(strip_bom(&txt)) {
            return s;
        }
    }
    UpdaterState::default()
}

pub fn save_updater_state(version_dir: &Path, state: &mut UpdaterState) -> Result<()> {
    state.updated_at = Utc::now().to_rfc3339();
    let json = serde_json::to_string_pretty(state)?;
    write_text_utf8_no_bom(&version_dir.join("updater_state.json"), &json)
}

/// Two-phase patch chain application:
/// Phase 1 downloads & SHA-256 verifies ALL patch zips into `cache_dir`.
/// Phase 2 applies safe deletions and extracts files while preserving personal settings.
pub fn apply_client_patch_chain<S, L>(
    version_dir: &Path,
    patch_chain: &[&PatchInfo],
    user_agent: &str,
    mut on_status: S,
    mut on_log: L,
) -> Result<()>
where
    S: FnMut(String, String, u32),
    L: FnMut(String),
{
    let cache_dir = version_dir.join(".updater_cache");
    std::fs::create_dir_all(&cache_dir)?;

    on_log(format!(
        "開始下載並驗證補丁（共 {} 個，全部通過校驗後才會更動遊戲檔案）...",
        patch_chain.len()
    ));

    let mut downloaded_paths: Vec<Option<PathBuf>> = Vec::with_capacity(patch_chain.len());

    // Phase 1: Download & strictly verify
    for (i, p) in patch_chain.iter().enumerate() {
        if p.size == 0 && p.url.is_empty() {
            downloaded_paths.push(None);
            continue;
        }
        if !is_safe_https_url(&p.url) {
            bail!("拒絕不安全的補丁下載網址：{}", p.url);
        }
        if p.sha256.trim().is_empty() {
            bail!("補丁缺少 SHA-256 校驗碼，已基於安全考量中止更新：{}", p.file_name);
        }
        let safe_name = Path::new(&p.file_name)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if safe_name.is_empty() {
            bail!("補丁檔名無效。");
        }
        let zip_path = resolve_safe_child_path(&cache_dir, &safe_name)?;
        let base_pct = (i as f64 * 800.0 / patch_chain.len().max(1) as f64) as u32;
        let span = (800.0 / patch_chain.len().max(1) as f64) as u32;

        on_log(format!(
            "下載補丁 {}/{}：{} ({})",
            i + 1,
            patch_chain.len(),
            safe_name,
            format_bytes(p.size)
        ));
        let idx = i + 1;
        let total_n = patch_chain.len();
        download_file(&p.url, &zip_path, p.size, user_agent, |done, total, mbps| {
            let pct = if total > 0 {
                base_pct + ((done as f64 * (span as f64 * 0.85)) / total as f64) as u32
            } else {
                base_pct
            };
            let show_pct = done
                .saturating_mul(100)
                .checked_div(total)
                .unwrap_or(0)
                .min(100);
            on_status(
                format!(
                    "下載補丁 ({idx}/{total_n})：{} / {}",
                    format_bytes(done),
                    format_bytes(total)
                ),
                format!("{show_pct}%  ·  {mbps:.1} MB/s"),
                pct.min(850),
            );
        })?;

        on_status(
            format!("校驗補丁 ({}/{})...", i + 1, patch_chain.len()),
            "校驗中".to_string(),
            (base_pct + (span as f64 * 0.9) as u32).min(850),
        );
        let actual = compute_sha256(&zip_path)?;
        if !actual.eq_ignore_ascii_case(p.sha256.trim()) {
            let _ = std::fs::remove_file(&zip_path);
            bail!("補丁檔案校驗失敗 (SHA-256 不符)，遊戲檔案未被更動：{safe_name}");
        }
        downloaded_paths.push(Some(zip_path));
    }

    // Phase 2: Apply deletions and extract
    on_log("所有補丁校驗通過，開始套用更新（自動保留所有個人設定與自加模組）...".to_string());
    for (i, p) in patch_chain.iter().enumerate() {
        let apply_pct = (820 + ((i + 1) as f64 * 160.0 / patch_chain.len().max(1) as f64) as u32).min(980);
        let leaf = Path::new(&p.file_name)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| p.file_name.clone());
        on_status(
            format!("套用補丁 ({}/{})：{}", i + 1, patch_chain.len(), leaf),
            "套用中".to_string(),
            apply_pct,
        );
        apply_client_deletions(version_dir, &p.delete_files);

        if let Some(ref zip_path) = downloaded_paths[i] {
            if zip_path.exists() {
                let skipped = extract_patch_into_version_dir(zip_path, version_dir)?;
                if skipped > 0 {
                    on_log(format!("  已保護並跳過 {skipped} 個個人化檔案。"));
                }
                let _ = std::fs::remove_file(zip_path);
            }
        }
    }

    let _ = std::fs::remove_dir_all(&cache_dir);
    Ok(())
}

pub fn apply_client_deletions(version_dir: &Path, delete_files: &[String]) {
    for raw in delete_files {
        let rel = normalize_rel(raw);
        if personal::is_protected_relative_to_version(&rel)
            || personal::is_options_txt_relative_to_version(&rel)
        {
            continue;
        }
        if let Ok(full) = resolve_safe_child_path(version_dir, &rel) {
            if full.is_file() {
                clear_readonly_if_exists(&full);
                let _ = std::fs::remove_file(&full);
            }
        }
    }
}

pub fn extract_patch_into_version_dir(zip_path: &Path, dest_version_dir: &Path) -> Result<usize> {
    let mut skipped = 0usize;
    let file = File::open(zip_path)
        .with_context(|| format!("無法開啟補丁封存檔：{}", zip_path.display()))?;
    let mut archive = ZipArchive::new(file)?;

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let rel_path = normalize_rel(entry.name());
        if rel_path.is_empty() {
            continue;
        }
        let out_path = resolve_safe_child_path(dest_version_dir, &rel_path)?;
        if entry.is_dir() || rel_path.ends_with('/') {
            std::fs::create_dir_all(&out_path)?;
            continue;
        }

        if personal::is_options_txt_relative_to_version(&rel_path) {
            let mut buf = Vec::new();
            entry.read_to_end(&mut buf)?;
            personal::merge_options_from_new_bytes(&out_path, &buf)?;
            continue;
        }
        if personal::is_protected_relative_to_version(&rel_path) && out_path.exists() {
            skipped += 1;
            continue;
        }

        if let Some(parent) = out_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        clear_readonly_if_exists(&out_path);
        let mut out_file = File::create(&out_path)?;
        std::io::copy(&mut entry, &mut out_file)?;
    }

    Ok(skipped)
}

pub fn prune_previously_managed_obsolete_mods(
    mods_dir: &Path,
    prev_managed: &[String],
    new_managed: &[String],
) -> usize {
    if !mods_dir.is_dir() || prev_managed.is_empty() {
        return 0;
    }
    let prev_set: HashSet<String> = prev_managed.iter().map(|s| s.to_lowercase()).collect();
    let new_set: HashSet<String> = new_managed.iter().map(|s| s.to_lowercase()).collect();

    let mut removed = 0usize;
    if let Ok(entries) = std::fs::read_dir(mods_dir) {
        for e in entries.flatten() {
            let p = e.path();
            if !p.is_file() {
                continue;
            }
            let name = e.file_name().to_string_lossy().to_string();
            let lower = name.to_lowercase();
            if lower.ends_with(".jar") && prev_set.contains(&lower) && !new_set.contains(&lower) {
                clear_readonly_if_exists(&p);
                if std::fs::remove_file(&p).is_ok() {
                    removed += 1;
                }
            }
        }
    }
    removed
}
