use crate::hash::compute_sha256;
use crate::net::{download_file, fetch_diff_summary_json, is_safe_https_url};
use crate::patch_chain::find_patch_chain_with_fallback;
use crate::path_safety::{
    clear_readonly_if_exists, contains_path_boundary, format_bytes, normalize_rel,
    resolve_safe_child_path, strip_bom, write_text_utf8_no_bom,
};
use crate::protection::server as srv_prot;
use crate::schema::{
    DiffSummary, Manifest, RollbackManifest, ServerSyncState, ServerUserSettings, SyncActionItem,
};
use crate::zip_util::build_zip_entry_index_map;
use anyhow::{bail, Context, Result};
use chrono::{Local, Utc};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use sysinfo::System;
use zip::ZipArchive;

#[derive(Debug, Clone)]
pub struct SyncPatchRef {
    pub file_name: String,
    pub url: String,
    pub sha256: String,
    pub size: u64,
}

#[derive(Debug, Clone, Default)]
pub struct SyncPlan {
    pub from_tag: String,
    pub to_tag: String,
    pub version_name: String,
    pub needed_apply: Vec<SyncActionItem>,
    pub needed_delete: Vec<SyncActionItem>,
    pub protected_skipped: Vec<SyncActionItem>,
    pub needed_patches: Vec<SyncPatchRef>,
    pub already_synced_count: usize,
    pub client_only_skipped_count: usize,
    pub total_download_bytes: u64,
    pub release_notes_list: Vec<String>,
    pub official_server_paths: HashSet<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModLockKind {
    OfficialUnlocked = 0,
    CustomKeepEntry = 1,
    OfficialLocked = 2,
    CustomMod = 3,
}

#[derive(Debug, Clone)]
pub struct ModLockRow {
    pub rel_path: String,
    pub kind: ModLockKind,
    pub exists_on_disk: bool,
    pub desc: String,
}

pub fn default_server_settings_path() -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(local) = dirs::data_local_dir() {
            return local.join("CobblemonServerUpdater").join("settings.json");
        }
    }
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("CobblemonServerUpdater")
        .join("settings.json")
}

pub fn load_server_settings(path: &Path) -> ServerUserSettings {
    if let Ok(txt) = std::fs::read_to_string(path) {
        if let Ok(s) = serde_json::from_str::<ServerUserSettings>(strip_bom(&txt)) {
            return s;
        }
    }
    ServerUserSettings::default()
}

pub fn save_server_settings(path: &Path, settings: &ServerUserSettings) -> Result<()> {
    let json = serde_json::to_string_pretty(settings)?;
    write_text_utf8_no_bom(path, &json)
}

pub fn load_server_sync_state(server_dir: &Path) -> ServerSyncState {
    let p = server_dir.join("server_sync_state.json");
    if let Ok(txt) = std::fs::read_to_string(&p) {
        if let Ok(s) = serde_json::from_str::<ServerSyncState>(strip_bom(&txt)) {
            return s;
        }
    }
    ServerSyncState::default()
}

pub fn save_server_sync_state(server_dir: &Path, state: &mut ServerSyncState) -> Result<()> {
    state.updated_at = Utc::now().to_rfc3339();
    let json = serde_json::to_string_pretty(state)?;
    write_text_utf8_no_bom(&server_dir.join("server_sync_state.json"), &json)
}

pub fn resolve_server_dir(selected_path: &Path) -> Option<PathBuf> {
    if !selected_path.exists() {
        return None;
    }
    if selected_path.join("server.properties").is_file() {
        return Some(selected_path.to_path_buf());
    }
    for sub in ["sever", "server"] {
        let cand = selected_path.join(sub);
        if cand.join("server.properties").is_file() {
            return Some(cand);
        }
    }
    None
}

pub fn is_server_running(server_dir: &Path) -> bool {
    let norm = server_dir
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

    // Secondary lock check: <level-name>/session.lock and world/session.lock
    let world_name = srv_prot::get_world_dir_name(server_dir);
    let mut lock_paths = vec![server_dir.join(&world_name).join("session.lock")];
    if !world_name.eq_ignore_ascii_case("world") {
        lock_paths.push(server_dir.join("world").join("session.lock"));
    }

    for lock_file in lock_paths {
        if lock_file.is_file() && is_file_locked_exclusively(&lock_file) {
            return true;
        }
    }
    false
}

#[cfg(windows)]
fn is_file_locked_exclusively(path: &Path) -> bool {
    use std::os::windows::fs::OpenOptionsExt;
    match OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(0)
        .open(path)
    {
        Ok(_) => false,
        Err(e) => e.raw_os_error() == Some(32) || e.raw_os_error() == Some(33),
    }
}

#[cfg(not(windows))]
fn is_file_locked_exclusively(path: &Path) -> bool {
    // On Unix, Minecraft holds an advisory lock (flock/fcntl) on session.lock.
    match OpenOptions::new().read(true).write(true).open(path) {
        Ok(file) => match file.try_lock() {
            Ok(()) => {
                let _ = file.unlock();
                false
            }
            Err(_) => true,
        },
        Err(_) => true,
    }
}

pub fn build_sync_plan_from_diffs(
    from_tag: &str,
    to_tag: &str,
    version_name: &str,
    diffs: &[DiffSummary],
    release_notes_list: Vec<String>,
    server_dir: &Path,
    protect_existing_configs: bool,
) -> Result<SyncPlan> {
    let mut plan = SyncPlan {
        from_tag: from_tag.to_string(),
        to_tag: to_tag.to_string(),
        version_name: version_name.to_string(),
        release_notes_list,
        ..Default::default()
    };

    let mut patch_refs: HashMap<String, SyncPatchRef> = HashMap::new();
    let mut merged_apply: BTreeMap<String, SyncActionItem> = BTreeMap::new();
    let mut merged_delete: BTreeMap<String, SyncActionItem> = BTreeMap::new();
    let mut client_only_set: HashSet<String> = HashSet::new();

    for diff in diffs {
        for pm in &diff.patches {
            if !pm.file_name.is_empty() {
                patch_refs.insert(
                    pm.file_name.to_lowercase(),
                    SyncPatchRef {
                        file_name: pm.file_name.clone(),
                        url: pm.url.clone(),
                        sha256: pm.sha256.to_lowercase(),
                        size: pm.size,
                    },
                );
            }
        }
        if let Some(ref pm) = diff.patch {
            if !pm.file_name.is_empty() {
                patch_refs.insert(
                    pm.file_name.to_lowercase(),
                    SyncPatchRef {
                        file_name: pm.file_name.clone(),
                        url: pm.url.clone(),
                        sha256: pm.sha256.to_lowercase(),
                        size: pm.size,
                    },
                );
            }
        }

        for co in &diff.client_only_changes {
            let p = normalize_rel(&co.path);
            if !p.is_empty() {
                client_only_set.insert(p.to_lowercase());
            }
        }

        for it in &diff.server_actions.apply_from_patch {
            let rel = normalize_rel(&it.path);
            if rel.is_empty() {
                continue;
            }
            let key = rel.to_lowercase();
            let mut item = it.clone();
            item.path = rel;
            item.sha256 = item.sha256.to_lowercase();
            merged_delete.remove(&key);
            merged_apply.insert(key, item);
        }

        for it in &diff.server_actions.delete_on_server {
            let rel = normalize_rel(&it.path);
            if rel.is_empty() {
                continue;
            }
            let key = rel.to_lowercase();
            let mut item = it.clone();
            item.path = rel;
            item.change = "deleted".to_string();
            merged_apply.remove(&key);
            merged_delete.insert(key, item);
        }
    }

    plan.client_only_skipped_count = client_only_set.len();
    let custom_world_dir = srv_prot::get_world_dir_name(server_dir);
    let custom_keep = srv_prot::load_custom_keep_list(server_dir);
    let mut needed_patch_names: Vec<String> = Vec::new();
    let mut needed_patch_set: HashSet<String> = HashSet::new();

    for it in merged_apply.values() {
        if !srv_prot::is_hard_protected(&it.path, &custom_world_dir)
            && !srv_prot::is_runtime_auto_managed(&it.path)
        {
            plan.official_server_paths.insert(it.path.clone());
        }
    }

    for mut it in merged_apply.into_values() {
        if srv_prot::is_hard_protected(&it.path, &custom_world_dir) {
            it.reason = "受保護伺服器本機檔（硬性鎖定）".to_string();
            plan.protected_skipped.push(it);
            continue;
        }
        if srv_prot::is_runtime_auto_managed(&it.path) {
            it.reason = "Cobblemon 啟動時自動管理（showdown/）".to_string();
            plan.protected_skipped.push(it);
            continue;
        }
        if srv_prot::is_custom_kept(&it.path, &custom_keep) {
            it.reason = "server_updater_keep.txt 自訂保留".to_string();
            plan.protected_skipped.push(it);
            continue;
        }

        let full = resolve_safe_child_path(server_dir, &it.path)?;
        let exists = full.is_file();

        if exists && protect_existing_configs && srv_prot::is_config_path(&it.path) {
            it.reason = "既有伺服器設定檔（已保護不覆蓋）".to_string();
            plan.protected_skipped.push(it);
            continue;
        }

        let need_apply = if !exists {
            true
        } else if !it.sha256.is_empty() {
            let local_sha = compute_sha256(&full)?;
            !local_sha.eq_ignore_ascii_case(&it.sha256)
        } else {
            false
        };

        if need_apply {
            if !it.source_patch.is_empty() && needed_patch_set.insert(it.source_patch.to_lowercase())
            {
                needed_patch_names.push(it.source_patch.clone());
            }
            plan.needed_apply.push(it);
        } else {
            plan.already_synced_count += 1;
        }
    }

    for mut it in merged_delete.into_values() {
        if srv_prot::is_hard_protected(&it.path, &custom_world_dir)
            || srv_prot::is_runtime_auto_managed(&it.path)
        {
            plan.protected_skipped.push(it);
            continue;
        }
        if srv_prot::is_custom_kept(&it.path, &custom_keep) {
            it.reason = "server_updater_keep.txt 自訂保留（不刪除）".to_string();
            plan.protected_skipped.push(it);
            continue;
        }
        let full = resolve_safe_child_path(server_dir, &it.path)?;
        if !full.is_file() {
            continue;
        }
        if protect_existing_configs && srv_prot::is_config_path(&it.path) {
            it.reason = "既有伺服器設定檔（已保護不刪除）".to_string();
            plan.protected_skipped.push(it);
            continue;
        }
        plan.needed_delete.push(it);
    }

    for pn in needed_patch_names {
        let Some(pr) = patch_refs.get(&pn.to_lowercase()) else {
            bail!("diff-summary.json 缺少補丁檔案資訊：{pn}");
        };
        plan.total_download_bytes += pr.size;
        plan.needed_patches.push(pr.clone());
    }

    Ok(plan)
}

pub fn build_sync_plan(
    manifest: &Manifest,
    server_dir: &Path,
    installed_tag: &str,
    protect_existing_configs: bool,
    user_agent: &str,
) -> Result<SyncPlan> {
    // Fast path when already on the latest tag: fetch only the latest diff-summary.json
    // unless any official server mod is missing on disk (in which case walk the full chain).
    if !installed_tag.is_empty() && installed_tag.eq_ignore_ascii_case(&manifest.tag) {
        let custom_keep = srv_prot::load_custom_keep_list(server_dir);
        let any_missing_official = manifest.server_managed_mods.iter().any(|fn_name| {
            let leaf = Path::new(fn_name.trim())
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if leaf.is_empty() {
                return false;
            }
            let rel = format!("mods/{leaf}");
            if srv_prot::is_custom_kept(&rel, &custom_keep) {
                return false;
            }
            !resolve_safe_child_path(server_dir, &rel)
                .map(|p| p.is_file())
                .unwrap_or(false)
        });
        if !any_missing_official {
            let raw = fetch_diff_summary_json(&manifest.tag, user_agent, 25)?;
            let diff: DiffSummary = serde_json::from_str(&raw)
                .with_context(|| format!("無法解析 diff-summary.json ({})", manifest.tag))?;
            let notes = if !manifest.release_notes.trim().is_empty() {
                vec![format!("【{}】\n{}", manifest.tag, manifest.release_notes)]
            } else {
                Vec::new()
            };
            return build_sync_plan_from_diffs(
                installed_tag,
                &manifest.tag,
                &manifest.version_name,
                &[diff],
                notes,
                server_dir,
                protect_existing_configs,
            );
        }
    }

    let from_tag = if !installed_tag.is_empty() && !installed_tag.eq_ignore_ascii_case(&manifest.tag) {
        installed_tag
    } else {
        &manifest.base_tag
    };

    let Some((chain, _used_fallback)) = find_patch_chain_with_fallback(
        &manifest.patches,
        from_tag,
        &manifest.base_tag,
        &manifest.tag,
    ) else {
        bail!("找不到從 {} 到 {} 的補丁鏈。", from_tag, manifest.tag);
    };

    let mut diffs = Vec::new();
    let mut notes = Vec::new();
    for hop in &chain {
        let raw = fetch_diff_summary_json(&hop.to_tag, user_agent, 25)?;
        let diff: DiffSummary = serde_json::from_str(&raw)
            .with_context(|| format!("無法解析 diff-summary.json ({})", hop.to_tag))?;
        diffs.push(diff);
        if !hop.release_notes.trim().is_empty() {
            notes.push(format!("【{}】\n{}", hop.to_tag, hop.release_notes));
        }
    }
    if notes.is_empty() && !manifest.release_notes.trim().is_empty() {
        notes.push(format!("【{}】\n{}", manifest.tag, manifest.release_notes));
    }

    build_sync_plan_from_diffs(
        from_tag,
        &manifest.tag,
        &manifest.version_name,
        &diffs,
        notes,
        server_dir,
        protect_existing_configs,
    )
}

fn sanitize_tag_for_path(tag: &str) -> String {
    tag.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

pub fn apply_sync_plan<S, L>(
    plan: &SyncPlan,
    server_dir: &Path,
    user_agent: &str,
    mut on_status: S,
    mut on_log: L,
    skip_running_check: bool,
) -> Result<PathBuf>
where
    S: FnMut(String, String, u32),
    L: FnMut(String),
{
    if !server_dir.is_dir() {
        bail!("伺服器資料夾不存在：{}", server_dir.display());
    }
    if !server_dir.join("server.properties").is_file() {
        bail!("此資料夾找不到 server.properties，請確認是否選到正確的伺服器根目錄。");
    }
    if !skip_running_check && is_server_running(server_dir) {
        bail!("偵測到 Minecraft 伺服器正在運行中！請先在 GSM 或主控台執行 save-all 與 stop 完全關服後再同步。");
    }

    let cache_dir = server_dir.join(".server_updater_cache");
    std::fs::create_dir_all(&cache_dir)?;
    let mut local_zip_map: HashMap<String, PathBuf> = HashMap::new();

    let result = (|| -> Result<PathBuf> {
        // Phase 1: Download & strictly verify ALL needed patch zips BEFORE touching server files
        let patch_count = plan.needed_patches.len().max(1);
        for (i, pr) in plan.needed_patches.iter().enumerate() {
            if !is_safe_https_url(&pr.url) {
                bail!("拒絕不安全的非 HTTPS 補丁網址：{}", pr.url);
            }
            if pr.sha256.trim().is_empty() {
                bail!("補丁缺少 SHA-256 校驗碼：{}", pr.file_name);
            }
            let safe_name = Path::new(&pr.file_name)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            let zip_path = resolve_safe_child_path(&cache_dir, &safe_name)?;
            let base_pct = (i as f64 * 750.0 / patch_count as f64) as u32;
            let span = (750.0 / patch_count as f64) as u32;

            on_log(format!(
                "下載補丁 ({}/{})：{} ({})",
                i + 1,
                plan.needed_patches.len(),
                safe_name,
                format_bytes(pr.size)
            ));
            let idx = i + 1;
            let total_n = plan.needed_patches.len();
            download_file(&pr.url, &zip_path, pr.size, user_agent, |done, total, mbps| {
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
                    pct.min(780),
                );
            })?;

            on_status(
                format!("驗證補丁 SHA-256：{safe_name}"),
                "校驗中".to_string(),
                (base_pct + (span as f64 * 0.92) as u32).min(800),
            );
            let actual = compute_sha256(&zip_path)?;
            if !actual.eq_ignore_ascii_case(&pr.sha256) {
                let _ = std::fs::remove_file(&zip_path);
                bail!("補丁壓縮包 SHA-256 校驗失敗，伺服器未受任何更動：{safe_name}");
            }
            local_zip_map.insert(pr.file_name.to_lowercase(), zip_path);
        }

        // Phase 2: Backup existing files
        apply_sync_plan_with_local_zips(plan, server_dir, &local_zip_map, &mut on_status, &mut on_log)
    })();

    let _ = std::fs::remove_dir_all(&cache_dir);
    result
}

/// Applies a sync plan using pre-downloaded/local patch ZIPs (also used by automated tests).
pub fn apply_sync_plan_with_local_zips<S, L>(
    plan: &SyncPlan,
    server_dir: &Path,
    local_zip_map: &HashMap<String, PathBuf>,
    on_status: &mut S,
    on_log: &mut L,
) -> Result<PathBuf>
where
    S: FnMut(String, String, u32),
    L: FnMut(String),
{
    let ts = Local::now().format("%Y%m%d%H%M%S").to_string();
    let backups_root = server_dir.join("backups");
    let base_name = format!("sync_{}_{ts}", sanitize_tag_for_path(&plan.to_tag));
    let mut backup_dir = backups_root.join(&base_name);
    let mut suffix = 1u32;
    while backup_dir.exists() {
        backup_dir = backups_root.join(format!("{base_name}-{suffix}"));
        suffix += 1;
    }
    std::fs::create_dir_all(&backup_dir)?;

    let mut rb = RollbackManifest {
        from_tag: plan.from_tag.clone(),
        to_tag: plan.to_tag.clone(),
        created_at: Utc::now().to_rfc3339(),
        ..Default::default()
    };

    on_status("正在備份即將異動的舊檔...".to_string(), "備份中".to_string(), 820);
    on_log(format!("建立備份：{}", backup_dir.display()));

    for it in &plan.needed_apply {
        let full = resolve_safe_child_path(server_dir, &it.path)?;
        if full.is_file() {
            let bk = resolve_safe_child_path(&backup_dir, &it.path)?;
            if let Some(parent) = bk.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(&full, &bk)?;
            rb.overwritten_files.push(it.path.clone());
        } else {
            rb.added_files.push(it.path.clone());
        }
    }
    for it in &plan.needed_delete {
        let full = resolve_safe_child_path(server_dir, &it.path)?;
        if full.is_file() {
            let bk = resolve_safe_child_path(&backup_dir, &it.path)?;
            if let Some(parent) = bk.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(&full, &bk)?;
            rb.deleted_files.push(it.path.clone());
        }
    }
    let rb_json = serde_json::to_string_pretty(&rb)?;
    write_text_utf8_no_bom(&backup_dir.join("rollback_manifest.json"), &rb_json)?;

    // Phase 3: Whitelist extract & delete with automatic rollback on ANY error
    let apply_res = (|| -> Result<()> {
        on_status(
            "正在套用白名單檔案（受保護設定絕不動）...".to_string(),
            "套用中".to_string(),
            880,
        );
        let mut open_zips: HashMap<String, (ZipArchive<File>, HashMap<String, usize>)> = HashMap::new();
        for (k, path) in local_zip_map {
            let f = File::open(path)?;
            let mut za = ZipArchive::new(f)?;
            let index_map = build_zip_entry_index_map(&mut za);
            open_zips.insert(k.to_lowercase(), (za, index_map));
        }

        for it in &plan.needed_apply {
            let key = it.source_patch.to_lowercase();
            let Some((za, index_map)) = open_zips.get_mut(&key) else {
                bail!("找不到對應補丁封存檔：{}", it.source_patch);
            };
            let entry_key = it.path.replace('\\', "/").trim_start_matches('/').to_lowercase();
            let Some(&entry_idx) = index_map.get(&entry_key) else {
                bail!("補丁 {} 內找不到檔案：{}", it.source_patch, it.path);
            };
            let mut entry = za.by_index(entry_idx)?;
            let dst = resolve_safe_child_path(server_dir, &it.path)?;
            if let Some(parent) = dst.parent() {
                std::fs::create_dir_all(parent)?;
            }
            clear_readonly_if_exists(&dst);
            let mut out = File::create(&dst)?;
            std::io::copy(&mut entry, &mut out)?;
        }

        for it in &plan.needed_delete {
            let dst = resolve_safe_child_path(server_dir, &it.path)?;
            if dst.is_file() {
                clear_readonly_if_exists(&dst);
                std::fs::remove_file(&dst)?;
            }
        }
        Ok(())
    })();

    if let Err(err) = apply_res {
        on_log(format!("套用過程發生錯誤，正在自動回滾至備份：{err}"));
        match rollback_from_backup_internal(server_dir, &backup_dir, false, false) {
            Ok((restored, removed)) => {
                on_log(format!(
                    "自動回滾完成：已恢復 {restored} 個舊檔、移除 {removed} 個新增檔。"
                ));
                return Err(err);
            }
            Err(rb_err) => {
                on_log(format!("自動回滾失敗：{rb_err}（備份位於 {}）", backup_dir.display()));
                bail!("套用失敗：{err}\n且自動回滾也失敗：{rb_err}\n備份目錄：{}", backup_dir.display());
            }
        }
    }

    let mut state = ServerSyncState {
        tag: plan.to_tag.clone(),
        version_name: plan.version_name.clone(),
        updated_at: String::new(),
        applied_count: plan.needed_apply.len(),
        deleted_count: plan.needed_delete.len(),
        last_backup_dir: backup_dir.to_string_lossy().to_string(),
    };
    save_server_sync_state(server_dir, &mut state)?;
    on_status("伺服器同步完成！".to_string(), "100%".to_string(), 1000);
    Ok(backup_dir)
}

pub fn rollback_from_backup(server_dir: &Path, backup_dir: &Path) -> Result<(usize, usize)> {
    rollback_from_backup_internal(server_dir, backup_dir, true, true)
}

fn rollback_from_backup_internal(
    server_dir: &Path,
    backup_dir: &Path,
    check_running: bool,
    update_state: bool,
) -> Result<(usize, usize)> {
    if check_running && is_server_running(server_dir) {
        bail!("偵測到 Minecraft 伺服器正在運行中！請先在 GSM 或主控台安全存檔並完全關服後再還原備份。");
    }
    let manifest_path = backup_dir.join("rollback_manifest.json");
    if !manifest_path.is_file() {
        bail!("找不到備份清單 rollback_manifest.json：{}", backup_dir.display());
    }
    let raw = std::fs::read_to_string(&manifest_path)?;
    let rb: RollbackManifest = serde_json::from_str(strip_bom(&raw))?;

    let mut restored = 0usize;
    let mut removed = 0usize;

    for rel in rb.overwritten_files.iter().chain(rb.deleted_files.iter()) {
        let bk = resolve_safe_child_path(backup_dir, rel)?;
        let dst = resolve_safe_child_path(server_dir, rel)?;
        if bk.is_file() {
            if let Some(p) = dst.parent() {
                std::fs::create_dir_all(p)?;
            }
            clear_readonly_if_exists(&dst);
            std::fs::copy(&bk, &dst)?;
            restored += 1;
        }
    }

    for rel in &rb.added_files {
        let dst = resolve_safe_child_path(server_dir, rel)?;
        if dst.is_file() {
            clear_readonly_if_exists(&dst);
            std::fs::remove_file(&dst)?;
            removed += 1;
        }
    }

    if update_state && !rb.from_tag.is_empty() {
        let mut state = load_server_sync_state(server_dir);
        state.tag = rb.from_tag;
        state.last_backup_dir.clear();
        let _ = save_server_sync_state(server_dir, &mut state);
    }

    Ok((restored, removed))
}

/// Builds the sorted mod-lock list for `模組鎖定管理`.
/// Unlocked items and custom keep entries are ALWAYS sorted to the top.
pub fn build_mod_lock_rows(
    server_dir: &Path,
    manifest: Option<&Manifest>,
    plan: Option<&SyncPlan>,
    custom_keep: &HashSet<String>,
) -> Vec<ModLockRow> {
    let custom_world_dir = srv_prot::get_world_dir_name(server_dir);
    let mut patch_server_set: HashSet<String> = HashSet::new();
    let mut managed_set: HashSet<String> = HashSet::new();
    let mut official_set: BTreeMap<String, String> = BTreeMap::new();

    if let Some(pl) = plan {
        for p in &pl.official_server_paths {
            let norm = normalize_rel(p);
            if !norm.is_empty()
                && !srv_prot::is_hard_protected(&norm, &custom_world_dir)
                && !srv_prot::is_runtime_auto_managed(&norm)
            {
                let key = norm.to_lowercase();
                patch_server_set.insert(key.clone());
                official_set.entry(key).or_insert(norm);
            }
        }
    }

    if let Some(m) = manifest {
        if !m.server_managed_mods.is_empty() {
            for fn_name in &m.server_managed_mods {
                let leaf = Path::new(fn_name.trim())
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                if leaf.is_empty() {
                    continue;
                }
                let rel = format!("mods/{leaf}");
                let key = rel.to_lowercase();
                managed_set.insert(key.clone());
                official_set.entry(key).or_insert(rel);
            }
        } else {
            for fn_name in &m.managed_mods {
                let leaf = Path::new(fn_name.trim())
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                if leaf.is_empty() {
                    continue;
                }
                let rel = format!("mods/{leaf}");
                let key = rel.to_lowercase();
                managed_set.insert(key.clone());
                if patch_server_set.contains(&key) {
                    continue;
                }
                let exists = resolve_safe_child_path(server_dir, &rel)
                    .map(|p| p.is_file())
                    .unwrap_or(false);
                if exists || srv_prot::is_custom_kept(&rel, custom_keep) {
                    official_set.entry(key).or_insert(rel);
                }
            }
        }
    }

    let mut matched_keep: HashSet<String> = HashSet::new();
    let mut rows: Vec<ModLockRow> = Vec::new();

    for (key, rel) in &official_set {
        let exists = resolve_safe_child_path(server_dir, rel)
            .map(|p| p.is_file())
            .unwrap_or(false);
        let unlocked = srv_prot::is_custom_kept(rel, custom_keep);
        let in_patch = patch_server_set.contains(key);
        if unlocked {
            matched_keep.insert(key.clone());
            if let Some(leaf) = rel.rsplit('/').next() {
                matched_keep.insert(leaf.to_lowercase());
            }
        }
        let desc = if unlocked {
            if exists {
                "已略過（不覆蓋／不刪除）"
            } else {
                "已略過（不自動補回）"
            }
        } else if in_patch {
            if exists {
                "官方補丁同步檔（跟隨官方）"
            } else {
                "官方補丁必備檔（本機缺少，同步補回）"
            }
        } else if exists {
            "官方伺服端模組（本機已安裝）"
        } else {
            "官方伺服端模組（本機目前缺少）"
        };
        rows.push(ModLockRow {
            rel_path: rel.clone(),
            kind: if unlocked {
                ModLockKind::OfficialUnlocked
            } else {
                ModLockKind::OfficialLocked
            },
            exists_on_disk: exists,
            desc: desc.to_string(),
        });
    }

    let mods_dir = server_dir.join("mods");
    if mods_dir.is_dir() {
        if let Ok(entries) = std::fs::read_dir(&mods_dir) {
            for e in entries.flatten() {
                let p = e.path();
                if !p.is_file() {
                    continue;
                }
                let name = e.file_name().to_string_lossy().to_string();
                if !name.to_lowercase().ends_with(".jar") {
                    continue;
                }
                let rel = format!("mods/{name}");
                let key = rel.to_lowercase();
                if official_set.contains_key(&key) || managed_set.contains(&key) {
                    continue;
                }
                rows.push(ModLockRow {
                    rel_path: rel,
                    kind: ModLockKind::CustomMod,
                    exists_on_disk: true,
                    desc: "自動保留（不會覆蓋或刪除）".to_string(),
                });
            }
        }
    }

    for kp in custom_keep {
        let norm = normalize_rel(kp);
        if !norm.is_empty() && !matched_keep.contains(&norm.to_lowercase()) {
            rows.push(ModLockRow {
                rel_path: norm,
                kind: ModLockKind::CustomKeepEntry,
                exists_on_disk: false,
                desc: "server_updater_keep.txt 自訂條目".to_string(),
            });
        }
    }

    rows.sort_by(|a, b| {
        (a.kind as u8)
            .cmp(&(b.kind as u8))
            .then_with(|| a.rel_path.to_lowercase().cmp(&b.rel_path.to_lowercase()))
    });

    rows
}
