mod publish;

use anyhow::{bail, Result};
use clap::{Parser, Subcommand};
use cobblemon_core::net::{fetch_diff_summary_json, fetch_manifest_json, head_check};
use cobblemon_core::path_safety::format_bytes;
use cobblemon_core::schema::{DiffSummary, Manifest};
use cobblemon_core::sync_server::{
    apply_sync_plan, build_sync_plan, load_server_sync_state, resolve_server_dir,
    rollback_from_backup,
};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

const CLI_VERSION: &str = "1.1.0";
const USER_AGENT: &str = "CobblemonCli/1.1.0";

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
        #[arg(long, default_value_t = true)]
        protect_configs: bool,
        #[arg(long)]
        json: bool,
    },
    /// 無頭同步伺服器（跨平台 Windows / Linux，適用 GSM 面板整合）
    ServerSync {
        #[arg(long)]
        server_dir: PathBuf,
        #[arg(long, default_value_t = true)]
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

fn suggest_next_tag(current_tag: Option<&str>) -> String {
    if let Some(tag) = current_tag {
        if let Some(dot) = tag.rfind('.') {
            if let Ok(n) = tag[dot + 1..].parse::<u32>() {
                return format!("{}.{}", &tag[..dot], n + 1);
            }
        }
        return format!("{tag}.1");
    }
    "v6.1FIX.6".to_string()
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
            source_dir,
            overlay_files,
            delete_rel_paths,
            server_only_files,
            server_only_delete_rel_paths,
            tag,
            version_name,
            notes,
            base_tag,
            repo,
            out_dir,
            workspace_root,
            dry_run,
        } => {
            let ws = detect_workspace_root(workspace_root.as_deref())?;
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
            tag,
            notes,
            dry_run,
        } => {
            let ws = detect_workspace_root(None)?;
            if files.is_empty() {
                println!("=== 方可夢整合包 — 單檔／多檔快推（Rust CLI） ===");
                let inp = prompt_line("請拖曳或輸入要快推的檔案路徑（多個請用分號 ; 分隔）：");
                if inp.is_empty() {
                    bail!("未指定任何檔案，已取消。");
                }
                files = inp
                    .split(';')
                    .map(|s| s.trim().trim_matches('"').to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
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
                let confirm = prompt_line(&format!("確定發佈 {final_tag} 到 GitHub？(y/N)："));
                if !confirm.eq_ignore_ascii_case("y") && !confirm.eq_ignore_ascii_case("yes") {
                    println!("已取消發佈。");
                    return Ok(());
                }
            }
            publish::run_publish(publish::PublishOptions {
                source_dir: None,
                overlay_files: files,
                delete_rel_paths: vec![],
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
            if files.is_empty() && deletes.is_empty() {
                println!("=== 方可夢整合包 — 純伺服端快推（玩家免下載，0 MB） ===");
                let inp = prompt_line("請拖曳或輸入要推送至伺服器的檔案路徑（直接 Enter 跳過新增／更新）：");
                if !inp.is_empty() {
                    files = inp
                        .split(';')
                        .map(|s| s.trim().trim_matches('"').to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                }
                let del_inp = prompt_line("請輸入要從伺服器刪除的相對路徑（例如 mods/old.jar，直接 Enter 跳過）：");
                if !del_inp.is_empty() {
                    deletes = del_inp
                        .split(';')
                        .map(|s| s.trim().trim_matches('"').to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                }
                if files.is_empty() && deletes.is_empty() {
                    bail!("未指定任何新增或刪除項目，已取消。");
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
