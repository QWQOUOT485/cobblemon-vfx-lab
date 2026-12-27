mod publish;

use anyhow::{bail, Result};
use clap::{Parser, Subcommand};
use cobblemon_core::classify::classify_file_for_sync;
use cobblemon_core::net::{fetch_diff_summary_json, fetch_manifest_json, head_check};
use cobblemon_core::path_safety::format_bytes;
use cobblemon_core::schema::{DiffSummary, Manifest};
use cobblemon_core::sync_server::{
    apply_sync_plan, build_sync_plan, load_server_sync_state, resolve_server_dir,
    rollback_from_backup,
};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

const CLI_VERSION: &str = env!("CARGO_PKG_VERSION");
const USER_AGENT: &str = concat!("CobblemonCli/", env!("CARGO_PKG_VERSION"));

#[derive(Parser)]
#[command(
    name = "cobblemon-cli",
    version = CLI_VERSION,
    about = "方可夢整合包跨平台發佈與伺服端同步 CLI（取代 PowerShell 腳本，支援 Windows / Linux）"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// 發佈純增量差異補丁（支援完整資料夾比對、Overlay 快推、純伺服端補丁與 DryRun）
    Publish {
        #[arg(long)]
        source_dir: Option<PathBuf>,
        #[arg(long = "overlay")]
        overlay_files: Vec<String>,
        #[arg(long = "delete")]
        delete_rel_paths: Vec<String>,
        #[arg(long = "server-only")]
        server_only_files: Vec<String>,
        #[arg(long = "server-only-delete")]
        server_only_delete_rel_paths: Vec<String>,
        #[arg(long)]
        tag: Option<String>,
        #[arg(long)]
        version_name: Option<String>,
        #[arg(long)]
        notes: Option<String>,
        #[arg(long, default_value = "v6.1FIX")]
        base_tag: String,
        #[arg(long, default_value = cobblemon_core::REPO_SLUG)]
        repo: String,
        #[arg(long)]
        out_dir: Option<PathBuf>,
        #[arg(long)]
        workspace_root: Option<PathBuf>,
        #[arg(long)]
        dry_run: bool,
    },
    /// 互動式單檔／多檔快推（雙端或客戶端）
    QuickPush {
        files: Vec<String>,
        #[arg(long = "delete")]
        deletes: Vec<String>,
        #[arg(long)]
        tag: Option<String>,
        #[arg(long)]
        notes: Option<String>,
        #[arg(long)]
        dry_run: bool,
    },
    /// 互動式純伺服端快推（玩家免下載，0 MB）
    QuickPushServer {
        files: Vec<String>,
        #[arg(long = "delete")]
        deletes: Vec<String>,
        #[arg(long)]
        tag: Option<String>,
        #[arg(long)]
        notes: Option<String>,
        #[arg(long)]
        dry_run: bool,
    },
    /// 檢查伺服器目前狀態與最新補丁差異（不下載、不更動檔案）
    ServerCheck {
        #[arg(long)]
        server_dir: PathBuf,
        #[arg(long, default_value_t = true, action = clap::ArgAction::Set)]
        protect_configs: bool,
        #[arg(long)]
        json: bool,
    },
    /// 無頭同步伺服器（跨平台 Windows / Linux，適用 GSM 面板整合）
    ServerSync {
        #[arg(long)]
        server_dir: PathBuf,
        #[arg(long, default_value_t = true, action = clap::ArgAction::Set)]
        protect_configs: bool,
        #[arg(long)]
        skip_running_check: bool,
    },
    /// 還原伺服器上次備份（或指定備份目錄）
    ServerRollback {
        #[arg(long)]
        server_dir: PathBuf,
        #[arg(long)]
        backup_dir: Option<PathBuf>,
    },
    /// 驗證線上最新 Release 的 metadata.zip 與所有資產 HEAD 狀態
    VerifyManifest,
}

fn prompt_line(prompt: &str) -> String {
    print!("{prompt}");
    let _ = io::stdout().flush();
    let mut s = String::new();
    let _ = io::stdin().read_line(&mut s);
    s.trim().to_string()
}

/// Parses multi-path user input from paste or Windows drag-and-drop:
/// - Single existing file path (even with spaces and no quotes) -> kept intact
/// - Semicolon-separated list (`a;b;c`) -> split on `;`
/// - Space-separated list with optional quotes (`"C:\a b\x.jar" D:\y.jar`) -> tokenized respecting quotes
/// - Supports `rel/path=local/path` specs in both semicolon and quote-delimited forms
fn parse_multi_path_input(input: &str) -> Vec<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    if trimmed.contains(';') {
        return trimmed
            .split(';')
            .map(|s| s.trim().trim_matches('"').to_string())
            .filter(|s| !s.is_empty())
            .collect();
    }
    let unquoted = trimmed.trim_matches('"');
    if !trimmed.contains('"') && Path::new(unquoted).is_file() {
        return vec![unquoted.to_string()];
    }
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    for ch in trimmed.chars() {
        match ch {
            '"' => {
                in_quotes = !in_quotes;
            }
            c if c.is_whitespace() && !in_quotes => {
                let s = cur.trim().to_string();
                if !s.is_empty() {
                    out.push(s);
                }
                cur.clear();
            }
            c => cur.push(c),
        }
    }
    let last = cur.trim().to_string();
    if !last.is_empty() {
        out.push(last);
    }
    // Fallback: only for unquoted input, if splitting produced pieces that don't exist, keep it as a single spec
    if !trimmed.contains('"')
        && out.len() > 1
        && out.iter().all(|p| !p.contains('=') && !Path::new(p).exists())
    {
        return vec![unquoted.to_string()];
    }
    out
}

#[cfg(windows)]
fn pick_files_windows(title: &str) -> Vec<String> {
    rfd::FileDialog::new()
        .set_title(title)
        .pick_files()
        .unwrap_or_default()
        .into_iter()
        .map(|p| p.to_string_lossy().to_string())
        .collect()
}

#[cfg(not(windows))]
fn pick_files_windows(_title: &str) -> Vec<String> {
    Vec::new()
}

#[cfg(windows)]
fn pick_folder_windows(title: &str) -> Option<PathBuf> {
    rfd::FileDialog::new().set_title(title).pick_folder()
}

#[cfg(not(windows))]
fn pick_folder_windows(_title: &str) -> Option<PathBuf> {
    None
}

fn suggest_next_tag(current_tag: Option<&str>) -> String {
    if let Some(tag) = current_tag {
        if let Some(dot) = tag.rfind('.') {
            if let Ok(n) = tag[dot + 1..].parse::<u32>() {
                return format!("{}.{}", &tag[..dot], n + 1);
            }
        }
        return format!("{tag}.1");
    }
    "v6.1FIX.7".to_string()
}

fn print_quick_push_preview(
    files: &[String],
    deletes: &[String],
    products_root: &Path,
    server_only: bool,
) {
    println!("\n--- 發佈內容預覽 ---");
    for spec in files {
        match publish::preview_overlay_mapping(spec, products_root) {
            Ok((rel, local_path, _)) => {
                let sz_txt = std::fs::metadata(&local_path)
                    .map(|m| format_bytes(m.len()))
                    .unwrap_or_else(|_| "?".to_string());
                if server_only {
                    println!("  + [僅伺服端 / patch-server] {rel} ({sz_txt})");
                } else {
                    let cls = classify_file_for_sync(&rel, "modified", Some(&local_path));
                    let target_tag = match cls.scope.as_str() {
                        "client-only" => "僅玩家 / patch-client",
                        "server-only" => "僅伺服端 / patch-server",
                        "server-protected" => "受保護（伺服端略過）",
                        _ => "雙端 / patch-client + patch-server",
                    };
                    println!("  + [{target_tag}] {rel} ({sz_txt})");
                }
            }
            Err(e) => {
                println!("  ! [路徑警告] {spec} -> {e}");
            }
        }
    }
    for d in deletes {
        if server_only {
            println!("  - [僅伺服端刪除] {d}");
        } else {
            println!("  - [刪除] {d}");
        }
    }
    if server_only {
        println!("  （純伺服端更新：玩家端免下載，0 MB）");
    }
    println!("--------------------");
}

fn detect_workspace_root(explicit: Option<&Path>) -> Result<PathBuf> {
    if let Some(p) = explicit {
        return Ok(p.to_path_buf());
    }
    if let Ok(exe) = std::env::current_exe() {
        for anc in exe.ancestors() {
            if anc.join("02_更新器與發佈工具").is_dir() {
                return Ok(anc.to_path_buf());
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        for anc in cwd.ancestors() {
            if anc.join("02_更新器與發佈工具").is_dir() {
                return Ok(anc.to_path_buf());
            }
        }
    }
    Ok(PathBuf::from(r"D:\寶可夢工作"))
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Publish {
            mut source_dir,
            overlay_files,
            delete_rel_paths,
            server_only_files,
            server_only_delete_rel_paths,
            mut tag,
            mut version_name,
            mut notes,
            base_tag,
            repo,
            out_dir,
            workspace_root,
            dry_run,
        } => {
            let ws = detect_workspace_root(workspace_root.as_deref())?;
            let is_overlay = !overlay_files.is_empty()
                || !delete_rel_paths.is_empty()
                || !server_only_files.is_empty()
                || !server_only_delete_rel_paths.is_empty();

            if !is_overlay && source_dir.is_none() {
                println!("=== 方可夢整合包 — 完整版本差異比對發佈（Rust CLI v{CLI_VERSION}） ===");
                if let Some(picked) = pick_folder_windows("請選擇新版整合包資料夾（外層、.minecraft 或版本目錄）") {
                    println!("已選擇資料夾：{}", picked.display());
                    source_dir = Some(picked);
                } else {
                    let inp = prompt_line("請拖曳或輸入新版整合包資料夾路徑（直接 Enter 取消）：");
                    if inp.is_empty() {
                        println!("已取消發佈。");
                        return Ok(());
                    }
                    source_dir = Some(PathBuf::from(inp.trim_matches('"')));
                }

                if tag.is_none() {
                    let latest_tag = publish::fetch_latest_github_tag(&repo);
                    let default_tag = suggest_next_tag(latest_tag.as_deref());
                    let t = prompt_line(&format!("輸入版本標籤 [預設 {default_tag}]："));
                    tag = Some(if t.is_empty() { default_tag } else { t });
                }
                if version_name.is_none() {
                    let vn = prompt_line("輸入顯示名稱（直接 Enter 自動產生）：");
                    if !vn.is_empty() {
                        version_name = Some(vn);
                    }
                }
                if notes.is_none() {
                    let n = prompt_line("輸入更新說明（直接 Enter 自動產生）：");
                    if !n.is_empty() {
                        notes = Some(n);
                    }
                }
                if !dry_run {
                    let show_tag = tag.as_deref().unwrap_or("");
                    let show_dir = source_dir
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_default();
                    println!("\n--- 發佈摘要 ---");
                    println!("  來源資料夾：{show_dir}");
                    println!("  目標標籤：{show_tag}");
                    println!("  倉庫：{repo}");
                    println!("----------------");
                    let confirm = prompt_line(&format!("確定發佈 {show_tag} 到 GitHub？(y/N)："));
                    if !confirm.eq_ignore_ascii_case("y") && !confirm.eq_ignore_ascii_case("yes") {
                        println!("已取消發佈。");
                        return Ok(());
                    }
                }
            }

            let opts = publish::PublishOptions {
                source_dir,
                overlay_files,
                delete_rel_paths,
                server_only_files,
                server_only_delete_rel_paths,
                tag,
                version_name,
                release_notes: notes,
                base_tag,
                repo,
                out_dir,
                workspace_root: ws,
                dry_run,
            };
            publish::run_publish(opts)?;
        }

        Commands::QuickPush {
            mut files,
            mut deletes,
            tag,
            notes,
            dry_run,
        } => {
            let ws = detect_workspace_root(None)?;
            let products_root = ws.join("05_成品區");
            if files.is_empty() && deletes.is_empty() {
                println!("=== 方可夢整合包 — 單檔／多檔快推（Rust CLI v{CLI_VERSION}） ===");
                let inp = if cfg!(windows) {
                    prompt_line("直接按 Enter 開啟檔案選擇視窗（可多選），或貼上／拖曳路徑：")
                } else {
                    prompt_line("請拖曳或輸入要快推的檔案路徑（多個可用空白或分號 ; 分隔）：")
                };
                if inp.is_empty() && cfg!(windows) {
                    files = pick_files_windows("選擇要快推的檔案（可多選，雙端自動分流）");
                } else if !inp.is_empty() {
                    files = parse_multi_path_input(&inp);
                }
                let del_inp = prompt_line("要刪除的相對路徑（例如 mods/old.jar，直接 Enter 跳過）：");
                if !del_inp.is_empty() {
                    deletes = parse_multi_path_input(&del_inp);
                }
                if files.is_empty() && deletes.is_empty() {
                    println!("未指定任何新增或刪除項目，已取消。");
                    return Ok(());
                }
            }
            let latest_tag = publish::fetch_latest_github_tag(cobblemon_core::REPO_SLUG);
            let default_tag = suggest_next_tag(latest_tag.as_deref());
            let final_tag = tag.unwrap_or_else(|| {
                let t = prompt_line(&format!("輸入版本標籤 [預設 {default_tag}]："));
                if t.is_empty() { default_tag } else { t }
            });
            let final_notes = notes.or_else(|| {
                let n = prompt_line("輸入更新說明（直接 Enter 自動產生）：");
                if n.is_empty() { None } else { Some(n) }
            });
            if !dry_run {
                print_quick_push_preview(&files, &deletes, &products_root, false);
                let confirm = prompt_line(&format!("確定發佈 {final_tag} 到 GitHub？(y/N)："));
                if !confirm.eq_ignore_ascii_case("y") && !confirm.eq_ignore_ascii_case("yes") {
                    println!("已取消發佈。");
                    return Ok(());
                }
            }
            publish::run_publish(publish::PublishOptions {
                source_dir: None,
                overlay_files: files,
                delete_rel_paths: deletes,
                server_only_files: vec![],
                server_only_delete_rel_paths: vec![],
                tag: Some(final_tag),
                version_name: None,
                release_notes: final_notes,
                base_tag: "v6.1FIX".to_string(),
                repo: cobblemon_core::REPO_SLUG.to_string(),
                out_dir: None,
                workspace_root: ws,
                dry_run,
            })?;
        }

        Commands::QuickPushServer {
            mut files,
            mut deletes,
            tag,
            notes,
            dry_run,
        } => {
            let ws = detect_workspace_root(None)?;
            let products_root = ws.join("05_成品區");
            if files.is_empty() && deletes.is_empty() {
                println!("=== 方可夢整合包 — 純伺服端快推（玩家免下載，0 MB） ===");
                let inp = if cfg!(windows) {
                    prompt_line("直接按 Enter 開啟檔案選擇視窗（可多選），或貼上／拖曳路徑（輸入 - 跳過新增）：")
                } else {
                    prompt_line("請拖曳或輸入要推送至伺服器的檔案路徑（直接 Enter 跳過新增／更新）：")
                };
                if inp.is_empty() && cfg!(windows) {
                    files = pick_files_windows("選擇要快推的純伺服端檔案（可多選，玩家免下載）");
                } else if !inp.is_empty() && inp != "-" {
                    files = parse_multi_path_input(&inp);
                }
                let del_inp = prompt_line("要從伺服器刪除的相對路徑（例如 mods/old.jar，直接 Enter 跳過）：");
                if !del_inp.is_empty() {
                    deletes = parse_multi_path_input(&del_inp);
                }
                if files.is_empty() && deletes.is_empty() {
                    println!("未指定任何新增或刪除項目，已取消。");
                    return Ok(());
                }
            }
            let latest_tag = publish::fetch_latest_github_tag(cobblemon_core::REPO_SLUG);
            let default_tag = suggest_next_tag(latest_tag.as_deref());
            let final_tag = tag.unwrap_or_else(|| {
                let t = prompt_line(&format!("輸入版本標籤 [預設 {default_tag}]："));
                if t.is_empty() { default_tag } else { t }
            });
            let final_notes = notes.or_else(|| {
                let n = prompt_line("輸入更新說明（直接 Enter 自動產生）：");
                if n.is_empty() { None } else { Some(n) }
            });
            if !dry_run {
                print_quick_push_preview(&files, &deletes, &products_root, true);
                let confirm = prompt_line(&format!("確定發佈純伺服端補丁 {final_tag} 到 GitHub？(y/N)："));
                if !confirm.eq_ignore_ascii_case("y") && !confirm.eq_ignore_ascii_case("yes") {
                    println!("已取消發佈。");
                    return Ok(());
                }
            }
            publish::run_publish(publish::PublishOptions {
                source_dir: None,
                overlay_files: vec![],
                delete_rel_paths: vec![],
                server_only_files: files,
                server_only_delete_rel_paths: deletes,
                tag: Some(final_tag),
                version_name: None,
                release_notes: final_notes,
                base_tag: "v6.1FIX".to_string(),
                repo: cobblemon_core::REPO_SLUG.to_string(),
                out_dir: None,
                workspace_root: ws,
                dry_run,
            })?;
        }

        Commands::ServerCheck {
            server_dir,
            protect_configs,
            json,
        } => {
            let resolved = resolve_server_dir(&server_dir)
                .ok_or_else(|| anyhow::anyhow!("找不到有效伺服器根目錄（需包含 server.properties）：{}", server_dir.display()))?;
            let state = load_server_sync_state(&resolved);
            let raw = fetch_manifest_json(USER_AGENT, 25)?;
            let manifest: Manifest = serde_json::from_str(&raw)?;
            let plan = build_sync_plan(&manifest, &resolved, &state.tag, protect_configs, USER_AGENT)?;

            if json {
                let summary = serde_json::json!({
                    "serverDir": resolved.to_string_lossy(),
                    "installedTag": state.tag,
                    "latestTag": manifest.tag,
                    "versionName": manifest.version_name,
                    "neededApplyCount": plan.needed_apply.len(),
                    "neededDeleteCount": plan.needed_delete.len(),
                    "protectedSkippedCount": plan.protected_skipped.len(),
                    "alreadySyncedCount": plan.already_synced_count,
                    "clientOnlySkippedCount": plan.client_only_skipped_count,
                    "totalDownloadBytes": plan.total_download_bytes,
                    "applyPaths": plan.needed_apply.iter().map(|i| &i.path).collect::<Vec<_>>(),
                    "deletePaths": plan.needed_delete.iter().map(|i| &i.path).collect::<Vec<_>>(),
                });
                println!("{}", serde_json::to_string_pretty(&summary)?);
            } else {
                println!("伺服器目錄：{}", resolved.display());
                println!("目前版本：{}  ->  最新：{} ({})", if state.tag.is_empty() { "未記錄" } else { &state.tag }, manifest.tag, manifest.version_name);
                println!(
                    "待套用：{} 檔 ｜ 待刪除：{} 檔 ｜ 已保護略過：{} 檔 ｜ 已同步：{} 檔 ｜ 略過純客戶端：{} 檔",
                    plan.needed_apply.len(),
                    plan.needed_delete.len(),
                    plan.protected_skipped.len(),
                    plan.already_synced_count,
                    plan.client_only_skipped_count
                );
                println!("預估下載：{}", format_bytes(plan.total_download_bytes));
            }
        }

        Commands::ServerSync {
            server_dir,
            protect_configs,
            skip_running_check,
        } => {
            let resolved = resolve_server_dir(&server_dir)
                .ok_or_else(|| anyhow::anyhow!("找不到有效伺服器根目錄（需包含 server.properties）：{}", server_dir.display()))?;
            let state = load_server_sync_state(&resolved);
            let raw = fetch_manifest_json(USER_AGENT, 25)?;
            let manifest: Manifest = serde_json::from_str(&raw)?;
            let plan = build_sync_plan(&manifest, &resolved, &state.tag, protect_configs, USER_AGENT)?;

            if plan.needed_apply.is_empty() && plan.needed_delete.is_empty() {
                println!("伺服器已是最新狀態 ({})，無須同步任何檔案。", manifest.tag);
                return Ok(());
            }

            let backup_dir = apply_sync_plan(
                &plan,
                &resolved,
                USER_AGENT,
                |msg, extra, pct| {
                    if pct == 1000 || pct % 100 == 0 {
                        println!("[{:>3}%] {} {}", pct / 10, msg, extra);
                    }
                },
                |log| println!("  {log}"),
                skip_running_check,
            )?;
            println!("同步完成！備份位置：{}", backup_dir.display());
            println!("請至 GSM 面板或主控台手動啟動伺服器。");
        }

        Commands::ServerRollback {
            server_dir,
            backup_dir,
        } => {
            let resolved = resolve_server_dir(&server_dir)
                .ok_or_else(|| anyhow::anyhow!("找不到有效伺服器根目錄：{}", server_dir.display()))?;
            let bk = match backup_dir {
                Some(b) => b,
                None => {
                    let st = load_server_sync_state(&resolved);
                    if st.last_backup_dir.is_empty() {
                        bail!("找不到上次備份紀錄，請以 --backup-dir 指定備份資料夾。");
                    }
                    PathBuf::from(st.last_backup_dir)
                }
            };
            let (restored, removed) = rollback_from_backup(&resolved, &bk)?;
            println!("還原完成：恢復 {restored} 個舊檔，移除 {removed} 個新增檔。");
        }

        Commands::VerifyManifest => {
            let raw = fetch_manifest_json(USER_AGENT, 25)?;
            let manifest: Manifest = serde_json::from_str(&raw)?;
            println!("Tag: {} ({})", manifest.tag, manifest.version_name);
            println!("BaseTag: {}", manifest.base_tag);
            println!(
                "ManagedMods: {} | ServerManagedMods: {}",
                manifest.managed_mods.len(),
                manifest.server_managed_mods.len()
            );
            let mut failed = 0usize;
            if let Some(ref u) = manifest.updater_exe {
                let (ok, info) = head_check(&u.url, USER_AGENT);
                println!("  [{}] Client Updater v{}: {info}", if ok { "OK" } else { "FAIL" }, u.version);
                if !ok {
                    failed += 1;
                }
            }
            if let Some(ref su) = manifest.server_updater_exe {
                let (ok, info) = head_check(&su.url, USER_AGENT);
                println!("  [{}] Server Updater v{}: {info}", if ok { "OK" } else { "FAIL" }, su.version);
                if !ok {
                    failed += 1;
                }
            }
            for p in &manifest.patches {
                if p.url.is_empty() {
                    continue;
                }
                let (ok, info) = head_check(&p.url, USER_AGENT);
                println!("  [{}] Client Patch {} ({} -> {}): {info}", if ok { "OK" } else { "FAIL" }, p.file_name, p.from_tag, p.to_tag);
                if !ok {
                    failed += 1;
                }
            }
            if let Ok(diff_raw) = fetch_diff_summary_json(&manifest.tag, USER_AGENT, 25) {
                if let Ok(diff) = serde_json::from_str::<DiffSummary>(&diff_raw) {
                    for dp in &diff.patches {
                        if dp.url.is_empty() {
                            continue;
                        }
                        if manifest.patches.iter().any(|mp| mp.url == dp.url) {
                            continue;
                        }
                        let (ok, info) = head_check(&dp.url, USER_AGENT);
                        println!("  [{}] Split Patch {} ({} -> {}): {info}", if ok { "OK" } else { "FAIL" }, dp.file_name, dp.from_tag, dp.to_tag);
                        if !ok {
                            failed += 1;
                        }
                    }
                }
            }
            if failed > 0 {
                bail!("Manifest 驗證失敗：{failed} 個資源無法存取。");
            }
            println!("ALL OK");
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::parse_multi_path_input;

    #[test]
    fn parse_empty_and_semicolon() {
        assert!(parse_multi_path_input("   ").is_empty());
        assert_eq!(
            parse_multi_path_input(r#" "C:\a b\1.jar" ; C:\2.jar ; mods/a.jar=C:\x.jar "#),
            vec![r"C:\a b\1.jar", r"C:\2.jar", r"mods/a.jar=C:\x.jar"]
        );
    }

    #[test]
    fn parse_space_and_quote_drag_drop() {
        assert_eq!(
            parse_multi_path_input(r#""C:\My Folder\mod a.jar" "D:\b\mod b.jar""#),
            vec![r"C:\My Folder\mod a.jar", r"D:\b\mod b.jar"]
        );
        assert_eq!(
            parse_multi_path_input(r#"mods/a.jar="C:\My Folder\mod a.jar" mods/b.jar=D:\b.jar"#),
            vec![r"mods/a.jar=C:\My Folder\mod a.jar", r"mods/b.jar=D:\b.jar"]
        );
    }

    #[test]
    fn parse_single_unquoted_path_with_spaces_if_exists() {
        let tmp_dir = std::env::temp_dir().join(format!("cobblemon cli test {}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp_dir);
        let f = tmp_dir.join("mod with spaces.jar");
        let _ = std::fs::write(&f, b"test");
        let s = f.to_string_lossy().to_string();
        assert_eq!(parse_multi_path_input(&s), vec![s]);
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
}
