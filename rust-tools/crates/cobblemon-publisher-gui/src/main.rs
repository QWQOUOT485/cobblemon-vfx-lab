#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[allow(dead_code)]
mod orbit {
    pub fn prefers_reduced_motion() -> bool {
        false
    }
}
#[allow(dead_code)]
mod theme;

use chrono::Local;
use cobblemon_core::classify::classify_file_for_sync;
use cobblemon_core::path_safety::{format_bytes, normalize_safe_rel_path};
use cobblemon_core::publish::{
    detect_workspace_root, fetch_baseline_snapshot, preview_overlay_mapping,
    resolve_delete_rel_path, run_publish_with_logger, suggest_next_tag,
    verify_manifest_with_logger, BaselineSnapshot, PublishOptions, PublishResult,
};
use cobblemon_core::schema::{FileIndex, FileIndexEntry, Manifest};
use cobblemon_core::sync_client::resolve_version_dir;
use eframe::egui::{
    self, Align, Color32, CornerRadius, Frame, Layout, Margin, RichText, Stroke, Vec2,
};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const USER_AGENT: &str = concat!("CobblemonPublisher/", env!("CARGO_PKG_VERSION"));
const ICON_ICO: &[u8] = include_bytes!("../../../assets/mewtwo_icon.ico");

#[derive(Clone, Copy, PartialEq, Eq)]
enum PublishMode {
    QuickPush,
    QuickPushServer,
    FullDiff,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DeleteFilter {
    Mods,
    Packs,
    Config,
    All,
}

#[derive(Clone)]
struct StagedAdd {
    local_path: PathBuf,
    rel_path: String,
    size: u64,
    scope_label: String,
    scope_color: Color32,
}

#[derive(Clone)]
struct StagedDelete {
    rel_path: String,
    in_baseline: bool,
}

#[derive(Clone)]
struct LogLine {
    time: String,
    text: String,
    color: Color32,
    bold: bool,
}

#[allow(clippy::large_enum_variant)]
enum WorkerMsg {
    Log(String, Color32, bool),
    BaselineLoaded(BaselineSnapshot),
    BaselineFailed(String),
    VerifyDone(Result<(), String>),
    PublishDone(PublishResult),
    PublishFailed(String),
}

struct PublisherApp {
    workspace_root: PathBuf,
    mode: PublishMode,
    baseline: Option<BaselineSnapshot>,
    baseline_loading: bool,
    baseline_error: Option<String>,
    // Staged operations
    staged_adds: Vec<StagedAdd>,
    staged_deletes: Vec<StagedDelete>,
    // Delete browser controls
    delete_search: String,
    delete_filter: DeleteFilter,
    manual_delete_input: String,
    // FullDiff controls
    full_diff_source: Option<PathBuf>,
    full_diff_resolved: Option<PathBuf>,
    // Release metadata
    tag_input: String,
    tag_auto_filled: bool,
    version_name_input: String,
    notes_input: String,
    dry_run: bool,
    last_output_dir: Option<PathBuf>,
    // Execution state & UI modals
    is_busy: bool,
    show_confirm_modal: bool,
    error_popup: Option<String>,
    info_popup: Option<(String, String)>,
    logs: Vec<LogLine>,
    tx: Sender<WorkerMsg>,
    rx: Receiver<WorkerMsg>,
    // Preview support
    preview_out: Option<PathBuf>,
    frame_count: u32,
    screenshot_requested: bool,
}

impl PublisherApp {
    fn new(cc: &eframe::CreationContext<'_>, preview_out: Option<PathBuf>) -> Self {
        theme::install_cjk_fonts(&cc.egui_ctx);
        theme::apply_theme(&cc.egui_ctx);

        let (tx, rx) = mpsc::channel();
        let workspace_root = detect_workspace_root(None);
        let is_preview = preview_out.is_some();

        let mut app = Self {
            workspace_root,
            mode: PublishMode::QuickPush,
            baseline: None,
            baseline_loading: false,
            baseline_error: None,
            staged_adds: Vec::new(),
            staged_deletes: Vec::new(),
            delete_search: String::new(),
            delete_filter: DeleteFilter::Mods,
            manual_delete_input: String::new(),
            full_diff_source: None,
            full_diff_resolved: None,
            tag_input: String::new(),
            tag_auto_filled: true,
            version_name_input: String::new(),
            notes_input: String::new(),
            dry_run: false,
            last_output_dir: None,
            is_busy: false,
            show_confirm_modal: false,
            error_popup: None,
            info_popup: None,
            logs: Vec::new(),
            tx,
            rx,
            preview_out,
            frame_count: 0,
            screenshot_requested: false,
        };

        if is_preview {
            app.populate_preview_state();
        } else {
            app.log(
                format!(
                    "已啟動方可夢版本發佈器 v{APP_VERSION}（工作區：{}）",
                    app.workspace_root.display()
                ),
                theme::TEXT_SECONDARY,
                false,
            );
            app.reload_baseline();
        }

        app
    }

    fn populate_preview_state(&mut self) {
        let mut idx = FileIndex::new();
        for (k, sz) in [
            ("mods/cobblemon-mega-limit.jar", 9359),
            ("mods/cobblemon-evolution-vfx.jar", 2_731_976),
            ("mods/san-cobblemon招式技能.jar", 145_853_866),
            ("mods/san-cobblemon神兽特效扩展-1.0.0.jar", 385_000_000),
            ("mods/jo包扩展-cobblemon战斗特效-2.0.1.jar", 404_644_000),
            ("mods/[功能-蘋果皮]appleskin-fabric-mc1.21-3.0.6.jar", 64_200),
            ("mods/[寶可夢-本體]Cobblemon-fabric-1.8.4+1.21.1.jar", 128_000_000),
            ("resourcepacks/Mega Eclipse Wide Radiance.zip", 340_502),
            ("config/cobblemon-mega-limit.properties", 240),
        ] {
            idx.insert(
                k.to_string(),
                FileIndexEntry {
                    sha256: "preview".into(),
                    size: sz,
                },
            );
        }
        let srv_mods = vec![
            "cobblemon-mega-limit.jar".to_string(),
            "san-cobblemon招式技能.jar".to_string(),
            "old-unused-example-1.0.0.jar".to_string(),
            "legacy-helper-0.9.jar".to_string(),
            "[功能-蘋果皮]appleskin-fabric-mc1.21-3.0.6.jar".to_string(),
            "[寶可夢-本體]Cobblemon-fabric-1.8.4+1.21.1.jar".to_string(),
        ];
        self.baseline = Some(BaselineSnapshot {
            prev_tag: "v6.1FIX.12".to_string(),
            manifest: Some(Manifest {
                tag: "v6.1FIX.12".to_string(),
                managed_mods: vec!["x".to_string(); 248],
                server_managed_mods: (0..204).map(|i| format!("mod_{i}.jar")).collect(),
                ..Default::default()
            }),
            file_index: idx,
            server_managed_mods: srv_mods,
        });
        self.tag_input = "v6.1FIX.13".to_string();
        self.notes_input = "移除過時範例模組，並更新特效模組".to_string();
        self.staged_adds.push(StagedAdd {
            local_path: PathBuf::from(r"D:\寶可夢工作\05_成品區\cobblemon-evolution-vfx.jar"),
            rel_path: "mods/cobblemon-evolution-vfx.jar".to_string(),
            size: 2_731_976,
            scope_label: "純客戶端".to_string(),
            scope_color: theme::ACCENT_CYAN,
        });
        self.staged_adds.push(StagedAdd {
            local_path: PathBuf::from(r"D:\寶可夢工作\05_成品區\jo包扩展-cobblemon战斗特效-2.0.1.jar"),
            rel_path: "mods/jo包扩展-cobblemon战斗特效-2.0.1.jar".to_string(),
            size: 404_644_000,
            scope_label: "雙端".to_string(),
            scope_color: theme::ACCENT_GREEN,
        });
        self.staged_deletes.push(StagedDelete {
            rel_path: "mods/san-cobblemon招式技能.jar".to_string(),
            in_baseline: true,
        });
        self.staged_deletes.push(StagedDelete {
            rel_path: "mods/san-cobblemon神兽特效扩展-1.0.0.jar".to_string(),
            in_baseline: true,
        });
        self.log("已載入線上基準 v6.1FIX.12（管理模組 248 / 伺服端 204）", theme::ACCENT_GREEN, false);
        self.log("提示：拖曳本機舊檔或點選右側清單，只會記錄相對路徑（mods/xxx.jar）。", theme::TEXT_SECONDARY, false);
    }

    fn log(&mut self, msg: impl Into<String>, color: Color32, bold: bool) {
        self.logs.push(LogLine {
            time: Local::now().format("%H:%M:%S").to_string(),
            text: msg.into(),
            color,
            bold,
        });
        if self.logs.len() > 400 {
            let drain = self.logs.len() - 400;
            self.logs.drain(0..drain);
        }
    }

    fn reload_baseline(&mut self) {
        if self.baseline_loading || self.is_busy {
            return;
        }
        self.baseline_loading = true;
        self.baseline_error = None;
        self.log("正在讀取 GitHub 最新線上基準（metadata.zip）...", theme::TEXT_SECONDARY, false);

        let tx = self.tx.clone();
        let ws = self.workspace_root.clone();
        thread::spawn(move || {
            match fetch_baseline_snapshot(cobblemon_core::REPO_SLUG, "v6.1FIX", &ws, USER_AGENT) {
                Ok(snap) => {
                    let _ = tx.send(WorkerMsg::BaselineLoaded(snap));
                }
                Err(e) => {
                    let _ = tx.send(WorkerMsg::BaselineFailed(e.to_string()));
                }
            }
        });
    }

    fn run_verify_manifest(&mut self) {
        if self.is_busy {
            return;
        }
        self.is_busy = true;
        self.log("開始驗證線上最新 Release 清單與下載連結...", theme::ACCENT_AMBER, true);
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = verify_manifest_with_logger(USER_AGENT, |line| {
                let col = if line.contains("[FAIL]") {
                    theme::ACCENT_RED
                } else if line.contains("[OK]") || line == "ALL OK" {
                    theme::ACCENT_GREEN
                } else {
                    theme::TEXT_SECONDARY
                };
                let _ = tx.send(WorkerMsg::Log(line.to_string(), col, line == "ALL OK"));
            });
            let _ = tx.send(WorkerMsg::VerifyDone(res.map_err(|e| e.to_string())));
        });
    }

    fn classify_badge(&self, rel_path: &str, local_path: &Path) -> (String, Color32) {
        if self.mode == PublishMode::QuickPushServer {
            return ("純伺服端".to_string(), theme::ACCENT_PURPLE);
        }
        let cls = classify_file_for_sync(rel_path, "modified", Some(local_path));
        match cls.scope.as_str() {
            "client-only" => ("純客戶端".to_string(), theme::ACCENT_CYAN),
            "server-only" => ("純伺服端".to_string(), theme::ACCENT_PURPLE),
            "server-protected" => ("保護檔".to_string(), theme::ACCENT_AMBER),
            _ => ("雙端".to_string(), theme::ACCENT_GREEN),
        }
    }

    fn refresh_add_badges(&mut self) {
        for i in 0..self.staged_adds.len() {
            let rel = self.staged_adds[i].rel_path.clone();
            let lp = self.staged_adds[i].local_path.clone();
            let (label, color) = self.classify_badge(&rel, &lp);
            self.staged_adds[i].scope_label = label;
            self.staged_adds[i].scope_color = color;
        }
    }

    fn add_local_files(&mut self, paths: Vec<PathBuf>) {
        let products_root = self.workspace_root.join("05_成品區");
        for path in paths {
            if !path.is_file() {
                self.log(
                    format!("略過非檔案項目：{}", path.display()),
                    theme::ACCENT_AMBER,
                    false,
                );
                continue;
            }
            let spec = path.to_string_lossy().to_string();
            match preview_overlay_mapping(&spec, &products_root) {
                Ok((rel, full_local, _)) => {
                    let size = std::fs::metadata(&full_local).map(|m| m.len()).unwrap_or(0);
                    let (scope_label, scope_color) = self.classify_badge(&rel, &full_local);
                    if let Some(existing) = self
                        .staged_adds
                        .iter_mut()
                        .find(|a| a.rel_path.eq_ignore_ascii_case(&rel))
                    {
                        existing.local_path = full_local;
                        existing.size = size;
                        existing.scope_label = scope_label;
                        existing.scope_color = scope_color;
                        self.log(format!("已更新待發佈檔案：{rel}"), theme::TEXT_SECONDARY, false);
                    } else {
                        self.staged_adds.push(StagedAdd {
                            local_path: full_local,
                            rel_path: rel.clone(),
                            size,
                            scope_label,
                            scope_color,
                        });
                        self.log(format!("＋ 加入新增/更新：{rel}"), theme::ACCENT_GREEN, false);
                    }
                }
                Err(e) => {
                    let file_name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default();
                    let fallback_rel = format!("config/{file_name}");
                    if !file_name.is_empty() && normalize_safe_rel_path(&fallback_rel).is_ok() {
                        let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                        let (scope_label, scope_color) = self.classify_badge(&fallback_rel, &path);
                        if let Some(existing) = self
                            .staged_adds
                            .iter_mut()
                            .find(|a| a.rel_path.eq_ignore_ascii_case(&fallback_rel))
                        {
                            existing.local_path = path;
                            existing.size = size;
                            existing.scope_label = scope_label;
                            existing.scope_color = scope_color;
                        } else {
                            self.staged_adds.push(StagedAdd {
                                local_path: path,
                                rel_path: fallback_rel.clone(),
                                size,
                                scope_label,
                                scope_color,
                            });
                        }
                        self.log(
                            format!("⚠ 無法自動推斷目標位置，已暫以 {fallback_rel} 加入，請手動確認並編輯目標相對路徑。"),
                            theme::ACCENT_AMBER,
                            false,
                        );
                    } else {
                        self.log(format!("無法加入 {}：{e}", path.display()), theme::ACCENT_RED, false);
                        self.error_popup = Some(format!(
                            "無法加入此檔案：\n{}\n\n{e}",
                            path.display()
                        ));
                    }
                }
            }
        }
    }

    fn is_in_baseline(&self, rel_path: &str) -> bool {
        if let Some(ref bl) = self.baseline {
            if bl.file_index.keys().any(|k| k.eq_ignore_ascii_case(rel_path)) {
                return true;
            }
            if rel_path.to_lowercase().starts_with("mods/") {
                if let Some(leaf) = rel_path.rsplit('/').next() {
                    if bl
                        .server_managed_mods
                        .iter()
                        .any(|m| m.eq_ignore_ascii_case(leaf))
                    {
                        return true;
                    }
                }
            }
        }
        false
    }

    fn refresh_delete_flags(&mut self) {
        for i in 0..self.staged_deletes.len() {
            let rel = self.staged_deletes[i].rel_path.clone();
            self.staged_deletes[i].in_baseline = self.is_in_baseline(&rel);
        }
    }

    fn toggle_delete_rel(&mut self, rel_path: &str) {
        if let Some(pos) = self
            .staged_deletes
            .iter()
            .position(|d| d.rel_path.eq_ignore_ascii_case(rel_path))
        {
            let removed = self.staged_deletes.remove(pos);
            self.log(format!("取消刪除：{}", removed.rel_path), theme::TEXT_MUTED, false);
        } else {
            let in_bl = self.is_in_baseline(rel_path);
            self.staged_deletes.push(StagedDelete {
                rel_path: rel_path.to_string(),
                in_baseline: in_bl,
            });
            self.log(format!("－ 加入刪除：{rel_path}"), theme::ACCENT_AMBER, false);
        }
    }

    fn add_delete_inputs(&mut self, inputs: Vec<String>) {
        let resolved: Vec<(String, Result<String, String>)> = {
            let prev_idx = self.baseline.as_ref().map(|b| &b.file_index);
            let srv_mods: Vec<String> = self
                .baseline
                .as_ref()
                .map(|b| b.server_managed_mods.clone())
                .unwrap_or_default();
            inputs
                .into_iter()
                .filter_map(|raw| {
                    let t = raw.trim().to_string();
                    if t.is_empty() {
                        None
                    } else {
                        let r = resolve_delete_rel_path(&t, prev_idx, &srv_mods)
                            .map_err(|e| e.to_string());
                        Some((t, r))
                    }
                })
                .collect()
        };
        for (t, res) in resolved {
            match res {
                Ok(norm) => {
                    if self
                        .staged_deletes
                        .iter()
                        .any(|d| d.rel_path.eq_ignore_ascii_case(&norm))
                    {
                        self.log(format!("已在刪除清單中：{norm}"), theme::TEXT_MUTED, false);
                        continue;
                    }
                    let in_bl = self.is_in_baseline(&norm);
                    self.staged_deletes.push(StagedDelete {
                        rel_path: norm.clone(),
                        in_baseline: in_bl,
                    });
                    if t != norm {
                        self.log(
                            format!("－ 已自動轉為相對路徑加入刪除：{norm}（來源：{t}）"),
                            theme::ACCENT_AMBER,
                            false,
                        );
                    } else {
                        self.log(format!("－ 加入刪除：{norm}"), theme::ACCENT_AMBER, false);
                    }
                }
                Err(e) => {
                    self.error_popup = Some(format!("刪除路徑無法解析：\n{t}\n\n{e}"));
                }
            }
        }
    }

    fn validate_and_open_confirm(&mut self) {
        let tag = self.tag_input.trim();
        if tag.is_empty() {
            self.error_popup = Some("請輸入目標版本標籤（例如 v6.1FIX.13）。".to_string());
            return;
        }
        if let Some(ref bl) = self.baseline {
            let norm_tag = if tag.starts_with('v') {
                tag.to_string()
            } else {
                format!("v{tag}")
            };
            if norm_tag.eq_ignore_ascii_case(&bl.prev_tag) && !self.dry_run {
                self.error_popup = Some(format!(
                    "版本標籤 {norm_tag} 與線上最新版相同！請遞增版號（例如 {}）後再發佈。",
                    suggest_next_tag(Some(&bl.prev_tag))
                ));
                return;
            }
        }

        match self.mode {
            PublishMode::QuickPush | PublishMode::QuickPushServer => {
                if self.staged_adds.is_empty() && self.staged_deletes.is_empty() {
                    self.error_popup = Some("請至少加入一個「新增／更新檔案」或「刪除舊檔」。".to_string());
                    return;
                }
                for a in &self.staged_adds {
                    if let Err(e) = normalize_safe_rel_path(&a.rel_path) {
                        self.error_popup = Some(format!("目標相對路徑不合法：\n{}\n\n{e}", a.rel_path));
                        return;
                    }
                }
                for d in &self.staged_deletes {
                    if let Err(e) = normalize_safe_rel_path(&d.rel_path) {
                        self.error_popup = Some(format!("刪除相對路徑不合法：\n{}\n\n{e}", d.rel_path));
                        return;
                    }
                }
                let add_set: std::collections::HashSet<String> = self
                    .staged_adds
                    .iter()
                    .filter_map(|a| normalize_safe_rel_path(&a.rel_path).ok().map(|s| s.to_lowercase()))
                    .collect();
                let conflicts: Vec<String> = self
                    .staged_deletes
                    .iter()
                    .filter_map(|d| {
                        let norm = normalize_safe_rel_path(&d.rel_path).ok()?;
                        if add_set.contains(&norm.to_lowercase()) {
                            Some(norm)
                        } else {
                            None
                        }
                    })
                    .collect();
                if !conflicts.is_empty() {
                    self.error_popup = Some(format!(
                        "以下檔案同時出現在「新增／更新」與「刪除」清單中，請移除其中一邊再發佈：\n{}",
                        conflicts.join("\n")
                    ));
                    return;
                }
            }
            PublishMode::FullDiff => {
                if self.full_diff_resolved.is_none() {
                    self.error_popup = Some("請先選擇有效的整合包新版資料夾（需包含 mods/）。".to_string());
                    return;
                }
            }
        }

        self.show_confirm_modal = true;
    }

    fn start_publish(&mut self) {
        self.show_confirm_modal = false;
        self.is_busy = true;

        let tag = self.tag_input.trim().to_string();
        let version_name = {
            let s = self.version_name_input.trim().to_string();
            if s.is_empty() { None } else { Some(s) }
        };
        let release_notes = {
            let s = self.notes_input.trim().to_string();
            if s.is_empty() { None } else { Some(s) }
        };
        let ws = self.workspace_root.clone();
        let dry_run = self.dry_run;

        let opts = match self.mode {
            PublishMode::QuickPush => {
                let overlay_files: Vec<String> = self
                    .staged_adds
                    .iter()
                    .map(|a| format!("{}={}", a.rel_path.trim(), a.local_path.display()))
                    .collect();
                let delete_rel_paths: Vec<String> =
                    self.staged_deletes.iter().map(|d| d.rel_path.clone()).collect();
                PublishOptions {
                    source_dir: None,
                    overlay_files,
                    delete_rel_paths,
                    server_only_files: vec![],
                    server_only_delete_rel_paths: vec![],
                    tag: Some(tag),
                    version_name,
                    release_notes,
                    base_tag: "v6.1FIX".to_string(),
                    repo: cobblemon_core::REPO_SLUG.to_string(),
                    out_dir: None,
                    workspace_root: ws,
                    dry_run,
                }
            }
            PublishMode::QuickPushServer => {
                let server_only_files: Vec<String> = self
                    .staged_adds
                    .iter()
                    .map(|a| format!("{}={}", a.rel_path.trim(), a.local_path.display()))
                    .collect();
                let server_only_delete_rel_paths: Vec<String> =
                    self.staged_deletes.iter().map(|d| d.rel_path.clone()).collect();
                PublishOptions {
                    source_dir: None,
                    overlay_files: vec![],
                    delete_rel_paths: vec![],
                    server_only_files,
                    server_only_delete_rel_paths,
                    tag: Some(tag),
                    version_name,
                    release_notes,
                    base_tag: "v6.1FIX".to_string(),
                    repo: cobblemon_core::REPO_SLUG.to_string(),
                    out_dir: None,
                    workspace_root: ws,
                    dry_run,
                }
            }
            PublishMode::FullDiff => PublishOptions {
                source_dir: self.full_diff_resolved.clone(),
                overlay_files: vec![],
                delete_rel_paths: vec![],
                server_only_files: vec![],
                server_only_delete_rel_paths: vec![],
                tag: Some(tag),
                version_name,
                release_notes,
                base_tag: "v6.1FIX".to_string(),
                repo: cobblemon_core::REPO_SLUG.to_string(),
                out_dir: None,
                workspace_root: ws,
                dry_run,
            },
        };

        let tx = self.tx.clone();
        thread::spawn(move || {
            match run_publish_with_logger(opts, |line| {
                let col = if line.contains("失敗") || line.contains("[錯誤]") {
                    theme::ACCENT_RED
                } else if line.contains("警告") || line.contains("[警告]") {
                    theme::ACCENT_AMBER
                } else if line.contains("發佈成功") || line.contains("[DryRun] 打包完成") {
                    theme::ACCENT_GREEN
                } else {
                    theme::TEXT_SECONDARY
                };
                let bold = line.contains("發佈成功") || line.starts_with('[');
                let _ = tx.send(WorkerMsg::Log(line.to_string(), col, bold));
            }) {
                Ok(res) => {
                    let _ = tx.send(WorkerMsg::PublishDone(res));
                }
                Err(e) => {
                    let _ = tx.send(WorkerMsg::PublishFailed(e.to_string()));
                }
            }
        });
    }

    fn drain_messages(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                WorkerMsg::Log(text, color, bold) => self.log(text, color, bold),
                WorkerMsg::BaselineLoaded(snap) => {
                    self.baseline_loading = false;
                    self.baseline_error = None;
                    let mod_cnt = snap
                        .manifest
                        .as_ref()
                        .map(|m| m.managed_mods.len())
                        .unwrap_or_else(|| {
                            snap.file_index
                                .keys()
                                .filter(|k| {
                                    let l = k.to_lowercase();
                                    l.starts_with("mods/") && l.ends_with(".jar")
                                })
                                .count()
                        });
                    let srv_cnt = snap.server_managed_mods.len();
                    let next_tag = suggest_next_tag(Some(&snap.prev_tag));
                    self.log(
                        format!(
                            "已載入線上基準 {}（管理模組 {mod_cnt} / 伺服端 {srv_cnt}），預設下一版：{next_tag}",
                            snap.prev_tag
                        ),
                        theme::ACCENT_GREEN,
                        false,
                    );
                    if self.tag_auto_filled || self.tag_input.trim().is_empty() {
                        self.tag_input = next_tag;
                        self.tag_auto_filled = true;
                    }
                    self.baseline = Some(snap);
                    self.refresh_delete_flags();
                }
                WorkerMsg::BaselineFailed(err) => {
                    self.baseline_loading = false;
                    self.baseline_error = Some(err.clone());
                    self.log(format!("載入基準失敗：{err}"), theme::ACCENT_RED, false);
                }
                WorkerMsg::VerifyDone(res) => {
                    self.is_busy = false;
                    match res {
                        Ok(()) => {
                            self.info_popup = Some((
                                "驗證通過".to_string(),
                                "線上最新 Release 的 metadata.zip 與所有補丁／更新器連結皆回傳 HTTP 200。".to_string(),
                            ));
                        }
                        Err(e) => {
                            self.error_popup = Some(format!("線上清單驗證失敗：\n{e}"));
                        }
                    }
                }
                WorkerMsg::PublishDone(res) => {
                    self.is_busy = false;
                    self.last_output_dir = Some(res.out_dir.clone());
                    if let Some(url) = res.release_url {
                        self.info_popup = Some((
                            "發佈成功".to_string(),
                            format!(
                                "{} ({}) 已發佈至 GitHub！\n\n新增：{} 檔 ｜ 更新：{} 檔 ｜ 刪除：{} 檔\n玩家補丁：{} ｜ 伺服補丁：{}\n\n{url}",
                                res.version_name,
                                res.tag,
                                res.added_count,
                                res.modified_count,
                                res.deleted_count,
                                format_bytes(res.client_patch_size),
                                format_bytes(res.server_patch_size),
                            ),
                        ));
                        self.staged_adds.clear();
                        self.staged_deletes.clear();
                        self.notes_input.clear();
                        self.version_name_input.clear();
                        let next_tag = suggest_next_tag(Some(&res.tag));
                        let mod_cnt = res
                            .baseline
                            .manifest
                            .as_ref()
                            .map(|m| m.managed_mods.len())
                            .unwrap_or(0);
                        let srv_cnt = res.baseline.server_managed_mods.len();
                        self.baseline = Some(res.baseline);
                        self.baseline_error = None;
                        self.tag_input = next_tag.clone();
                        self.tag_auto_filled = true;
                        self.refresh_delete_flags();
                        self.log(
                            format!(
                                "已直接更新本機基準至 {}（管理模組 {mod_cnt} / 伺服端 {srv_cnt}），預設下一版：{next_tag}",
                                res.tag
                            ),
                            theme::ACCENT_GREEN,
                            false,
                        );
                    } else {
                        self.info_popup = Some((
                            "DryRun 打包完成".to_string(),
                            format!(
                                "已完成本機 DryRun 測試打包（未上傳 GitHub）：\n{}\n\n新增：{} 檔 ｜ 更新：{} 檔 ｜ 刪除：{} 檔\n玩家補丁：{} ｜ 伺服補丁：{}",
                                res.out_dir.display(),
                                res.added_count,
                                res.modified_count,
                                res.deleted_count,
                                format_bytes(res.client_patch_size),
                                format_bytes(res.server_patch_size),
                            ),
                        ));
                    }
                }
                WorkerMsg::PublishFailed(err) => {
                    self.is_busy = false;
                    self.log(format!("發佈失敗：{err}"), theme::ACCENT_RED, true);
                    self.error_popup = Some(format!("發佈失敗：\n{err}"));
                }
            }
        }
    }

    fn filtered_baseline_paths(&self) -> Vec<String> {
        let Some(ref bl) = self.baseline else {
            return Vec::new();
        };
        let q = self.delete_search.trim().to_lowercase();
        let mut set: BTreeSet<String> = BTreeSet::new();

        for k in bl.file_index.keys() {
            let l = k.to_lowercase();
            let pass_cat = match self.delete_filter {
                DeleteFilter::Mods => l.starts_with("mods/") && l.ends_with(".jar"),
                DeleteFilter::Packs => {
                    l.starts_with("resourcepacks/") || l.starts_with("shaderpacks/") || l.starts_with("global_packs/")
                }
                DeleteFilter::Config => l.starts_with("config/") || l.starts_with("defaultconfigs/"),
                DeleteFilter::All => true,
            };
            if !pass_cat {
                continue;
            }
            if self.mode == PublishMode::QuickPushServer && matches!(self.delete_filter, DeleteFilter::Mods) {
                if let Some(leaf) = k.rsplit('/').next() {
                    if !bl.server_managed_mods.is_empty()
                        && !bl.server_managed_mods.iter().any(|m| m.eq_ignore_ascii_case(leaf))
                    {
                        continue;
                    }
                }
            }
            if !q.is_empty() && !l.contains(&q) {
                continue;
            }
            set.insert(k.clone());
        }

        // Include server-only mods absent from client file_index when viewing Mods/All in Server mode.
        if self.mode == PublishMode::QuickPushServer
            && matches!(self.delete_filter, DeleteFilter::Mods | DeleteFilter::All)
        {
            for sm in &bl.server_managed_mods {
                let rel = format!("mods/{sm}");
                let l = rel.to_lowercase();
                if !q.is_empty() && !l.contains(&q) {
                    continue;
                }
                if !set.iter().any(|x| x.eq_ignore_ascii_case(&rel)) {
                    set.insert(rel);
                }
            }
        }

        set.into_iter().take(350).collect()
    }

    fn open_folder(path: &Path) {
        #[cfg(windows)]
        {
            let _ = Command::new("explorer.exe").arg(path).spawn();
        }
        #[cfg(target_os = "macos")]
        {
            let _ = Command::new("open").arg(path).spawn();
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            let _ = Command::new("xdg-open").arg(path).spawn();
        }
    }

    fn handle_screenshot(&mut self, ctx: &egui::Context) {
        if self.preview_out.is_none() {
            return;
        }
        self.frame_count += 1;
        let elapsed = ctx.input(|i| i.time);
        if self.frame_count >= 5 && elapsed >= 0.35 && !self.screenshot_requested {
            self.screenshot_requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
        ctx.input(|i| {
            for ev in &i.events {
                if let egui::Event::Screenshot { image, .. } = ev {
                    if let Some(ref out_path) = self.preview_out {
                        let [w, h] = image.size;
                        let mut rgba = Vec::with_capacity(w * h * 4);
                        for p in &image.pixels {
                            rgba.extend_from_slice(&p.to_srgba_unmultiplied());
                        }
                        if let Some(buf) = image::RgbaImage::from_raw(w as u32, h as u32, rgba) {
                            let _ = buf.save(out_path);
                        }
                    }
                    std::process::exit(0);
                }
            }
        });
        ctx.request_repaint();
    }

    fn draw_header(&mut self, ui: &mut egui::Ui) {
        let header_frame = Frame::NONE
            .fill(theme::BG_MAIN)
            .inner_margin(Margin::symmetric(20, 14));
        let resp = header_frame.show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("方可夢版本發佈器")
                                .size(22.0)
                                .strong()
                                .color(theme::TEXT_PRIMARY),
                        );
                        ui.add_space(4.0);
                        Frame::NONE
                            .fill(Color32::from_rgb(74, 48, 18))
                            .stroke(Stroke::new(1.0_f32, theme::ACCENT_AMBER.gamma_multiply(0.55)))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(7, 2))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(format!("v{APP_VERSION}"))
                                        .size(11.0)
                                        .strong()
                                        .color(theme::ACCENT_AMBER),
                                );
                            });
                    });
                    ui.label(
                        RichText::new("視覺化單檔／純伺服端快推與完整比對（刪除自動轉相對路徑，不受對方電腦路徑影響）")
                            .size(12.0)
                            .color(theme::TEXT_SECONDARY),
                    );
                });

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if theme::secondary_button(
                        ui,
                        !self.is_busy,
                        "驗證線上清單",
                        12.0,
                        Vec2::new(98.0, 30.0),
                    )
                    .clicked()
                    {
                        self.run_verify_manifest();
                    }
                    if theme::secondary_button(
                        ui,
                        !self.baseline_loading && !self.is_busy,
                        if self.baseline_loading { "載入中..." } else { "重載基準" },
                        12.0,
                        Vec2::new(78.0, 30.0),
                    )
                    .clicked()
                    {
                        self.reload_baseline();
                    }

                    let (pill_txt, dot_col) = if self.baseline_loading {
                        ("讀取基準中...".to_string(), theme::ACCENT_AMBER)
                    } else if let Some(ref bl) = self.baseline {
                        let mods = bl
                            .manifest
                            .as_ref()
                            .map(|m| m.managed_mods.len())
                            .unwrap_or(0);
                        let srv = bl
                            .manifest
                            .as_ref()
                            .map(|m| m.server_managed_mods.len())
                            .filter(|&n| n > 0)
                            .unwrap_or(bl.server_managed_mods.len());
                        (
                            format!("基準 {} · 模組 {} / 伺服 {}", bl.prev_tag, mods, srv),
                            theme::ACCENT_GREEN,
                        )
                    } else {
                        ("尚未載入基準".to_string(), theme::ACCENT_RED)
                    };
                    Frame::NONE
                        .fill(theme::BG_CARD)
                        .stroke(Stroke::new(1.0_f32, theme::BORDER_CONTROL))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                theme::paint_status_dot(ui, dot_col);
                                ui.label(RichText::new(pill_txt).size(11.5).color(theme::TEXT_PRIMARY));
                            });
                        });
                });
            });
        });
        let rect = resp.response.rect;
        ui.painter().line_segment(
            [
                egui::pos2(rect.left(), rect.bottom() - 0.5),
                egui::pos2(rect.right(), rect.bottom() - 0.5),
            ],
            Stroke::new(1.0_f32, theme::HERO_HAIRLINE),
        );
    }

    fn draw_mode_tabs(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let tabs = [
                (PublishMode::QuickPush, "雙端／客戶端快推"),
                (PublishMode::QuickPushServer, "純伺服端快推（玩家 0 MB）"),
                (PublishMode::FullDiff, "完整資料夾比對"),
            ];
            for (m, label) in tabs {
                let active = self.mode == m;
                let btn = egui::Button::new(
                    RichText::new(label)
                        .size(12.5)
                        .strong()
                        .color(if active { Color32::WHITE } else { theme::TEXT_SECONDARY }),
                )
                .fill(if active { theme::BRAND_DEEP } else { theme::BG_CONTROL })
                .stroke(Stroke::new(
                    1.0_f32,
                    if active {
                        theme::ACCENT_AMBER.gamma_multiply(0.85)
                    } else {
                        theme::BORDER_CONTROL
                    },
                ))
                .corner_radius(CornerRadius::same(8))
                .min_size(Vec2::new(146.0, 32.0));
                if ui.add_enabled(!self.is_busy, btn).clicked() && self.mode != m {
                    self.mode = m;
                    self.refresh_add_badges();
                }
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(match self.mode {
                        PublishMode::QuickPush => "拖曳檔案＝新增/更新 ｜ 按住 Shift 拖曳＝加入刪除",
                        PublishMode::QuickPushServer => "僅打包伺服端補丁，玩家端無須下載",
                        PublishMode::FullDiff => "拖曳新版整合包資料夾至視窗即可自動比對",
                    })
                    .size(11.5)
                    .color(theme::TEXT_MUTED),
                );
            });
        });
    }

    fn draw_add_card(&mut self, ui: &mut egui::Ui, width: f32, height: f32) {
        ui.allocate_ui_with_layout(
            Vec2::new(width, height),
            Layout::top_down(Align::LEFT),
            |ui| {
                theme::card_frame()
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_min_size(Vec2::new(width - 24.0, height - 24.0));
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("新增／更新檔案（{}）", self.staged_adds.len()))
                                    .size(14.0)
                                    .strong()
                                    .color(theme::TEXT_PRIMARY),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if theme::secondary_button(
                                    ui,
                                    !self.is_busy,
                                    "＋ 選擇檔案",
                                    11.5,
                                    Vec2::new(88.0, 26.0),
                                )
                                .clicked()
                                {
                                    if let Some(files) = rfd::FileDialog::new()
                                        .set_title("選擇要發佈的新增／更新檔案（可多選）")
                                        .pick_files()
                                    {
                                        self.add_local_files(files);
                                    }
                                }
                            });
                        });
                        ui.label(
                            RichText::new("可拖曳 .jar / .zip 進視窗；若路徑不同可直接編輯目標相對路徑。")
                                .size(11.0)
                                .color(theme::TEXT_MUTED),
                        );
                        ui.add_space(6.0);

                        let list_h = (height - 96.0).max(120.0);
                        let mut remove_idx: Option<usize> = None;
                        let mut need_rebadge = false;
                        theme::inset_frame()
                            .inner_margin(Margin::same(8))
                            .show(ui, |ui| {
                                ui.set_min_size(Vec2::new(width - 42.0, list_h));
                                egui::ScrollArea::vertical()
                                    .id_salt("adds_scroll")
                                    .max_height(list_h)
                                    .show(ui, |ui| {
                                        if self.staged_adds.is_empty() {
                                            ui.add_space(28.0);
                                            ui.vertical_centered(|ui| {
                                                ui.label(
                                                    RichText::new("尚未加入新增／更新檔案")
                                                        .size(12.5)
                                                        .color(theme::TEXT_MUTED),
                                                );
                                                ui.label(
                                                    RichText::new("（純刪除發佈可留空）")
                                                        .size(11.0)
                                                        .color(theme::TEXT_MUTED),
                                                );
                                            });
                                        }
                                        for (i, item) in self.staged_adds.iter_mut().enumerate() {
                                            Frame::NONE
                                                .fill(theme::BG_ELEVATED)
                                                .stroke(Stroke::new(1.0_f32, theme::BORDER_CONTROL))
                                                .corner_radius(CornerRadius::same(7))
                                                .inner_margin(Margin::symmetric(8, 6))
                                                .show(ui, |ui| {
                                                    ui.horizontal(|ui| {
                                                        Frame::NONE
                                                            .fill(item.scope_color.gamma_multiply(0.18))
                                                            .stroke(Stroke::new(1.0_f32, item.scope_color.gamma_multiply(0.5)))
                                                            .corner_radius(CornerRadius::same(5))
                                                            .inner_margin(Margin::symmetric(6, 2))
                                                            .show(ui, |ui| {
                                                                ui.label(
                                                                    RichText::new(&item.scope_label)
                                                                        .size(10.5)
                                                                        .strong()
                                                                        .color(item.scope_color),
                                                                );
                                                            });
                                                        ui.label(
                                                            RichText::new(format_bytes(item.size))
                                                                .size(10.5)
                                                                .color(theme::TEXT_MUTED),
                                                        );
                                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                            if ui
                                                                .add_enabled(
                                                                    !self.is_busy,
                                                                    egui::Button::new(
                                                                        RichText::new("×").size(13.0).color(theme::ACCENT_RED),
                                                                    )
                                                                    .min_size(Vec2::new(22.0, 20.0))
                                                                    .frame(false),
                                                                )
                                                                .clicked()
                                                            {
                                                                remove_idx = Some(i);
                                                            }
                                                        });
                                                    });
                                                    let te = egui::TextEdit::singleline(&mut item.rel_path)
                                                        .font(egui::FontId::proportional(11.5))
                                                        .desired_width(f32::INFINITY);
                                                    if ui.add_enabled(!self.is_busy, te).changed() {
                                                        need_rebadge = true;
                                                    }
                                                });
                                            ui.add_space(4.0);
                                        }
                                    });
                            });
                        if let Some(idx) = remove_idx {
                            let rem = self.staged_adds.remove(idx);
                            self.log(format!("移除待發佈檔案：{}", rem.rel_path), theme::TEXT_MUTED, false);
                        }
                        if need_rebadge {
                            self.refresh_add_badges();
                        }
                    });
            },
        );
    }

    fn draw_delete_card(&mut self, ui: &mut egui::Ui, width: f32, height: f32) {
        let baseline_paths = self.filtered_baseline_paths();
        ui.allocate_ui_with_layout(
            Vec2::new(width, height),
            Layout::top_down(Align::LEFT),
            |ui| {
                theme::card_frame()
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_min_size(Vec2::new(width - 24.0, height - 24.0));
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("刪除舊檔（{}）", self.staged_deletes.len()))
                                    .size(14.0)
                                    .strong()
                                    .color(theme::TEXT_PRIMARY),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if theme::secondary_button(
                                    ui,
                                    !self.is_busy,
                                    "挑本機檔轉刪除",
                                    11.5,
                                    Vec2::new(108.0, 26.0),
                                )
                                .clicked()
                                {
                                    if let Some(files) = rfd::FileDialog::new()
                                        .set_title("選擇要刪除的舊檔（自動只取相對路徑）")
                                        .pick_files()
                                    {
                                        let list: Vec<String> = files
                                            .into_iter()
                                            .map(|p| p.to_string_lossy().to_string())
                                            .collect();
                                        self.add_delete_inputs(list);
                                    }
                                }
                            });
                        });
                        ui.label(
                            RichText::new("點選下方線上基準即可標記刪除；只會記錄相對路徑（如 mods/xxx.jar）。")
                                .size(11.0)
                                .color(theme::TEXT_MUTED),
                        );
                        ui.add_space(4.0);

                        // Selected delete rows (stacked full-width so long filenames never clip)
                        if !self.staged_deletes.is_empty() {
                            let mut remove_del: Option<usize> = None;
                            egui::ScrollArea::vertical()
                                .id_salt("del_selected_scroll")
                                .max_height(60.0)
                                .show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    for (i, d) in self.staged_deletes.iter().enumerate() {
                                        let tag_col = if d.in_baseline {
                                            theme::ACCENT_GREEN
                                        } else {
                                            theme::ACCENT_AMBER
                                        };
                                        let tag_txt = if d.in_baseline { "基準內" } else { "自訂" };
                                        Frame::NONE
                                            .fill(Color32::from_rgb(56, 24, 24))
                                            .stroke(Stroke::new(
                                                1.0_f32,
                                                theme::ACCENT_RED.gamma_multiply(0.55),
                                            ))
                                            .corner_radius(CornerRadius::same(6))
                                            .inner_margin(Margin::symmetric(7, 3))
                                            .show(ui, |ui| {
                                                ui.horizontal(|ui| {
                                                    let row_w = ui.available_width();
                                                    let right_reserve = 68.0_f32;
                                                    ui.add_sized(
                                                        [(row_w - right_reserve).max(80.0), 16.0],
                                                        egui::Label::new(
                                                            RichText::new(format!("- {}", d.rel_path))
                                                                .size(10.5)
                                                                .color(tag_col),
                                                        )
                                                        .truncate(),
                                                    );
                                                    ui.with_layout(
                                                        Layout::right_to_left(Align::Center),
                                                        |ui| {
                                                            if ui
                                                                .add_enabled(
                                                                    !self.is_busy,
                                                                    egui::Button::new(
                                                                        RichText::new("×")
                                                                            .size(11.5)
                                                                            .color(theme::ACCENT_RED),
                                                                    )
                                                                    .min_size(Vec2::new(18.0, 16.0))
                                                                    .frame(false),
                                                                )
                                                                .clicked()
                                                            {
                                                                remove_del = Some(i);
                                                            }
                                                            ui.label(
                                                                RichText::new(format!("[{tag_txt}]"))
                                                                    .size(10.0)
                                                                    .color(tag_col.gamma_multiply(0.9)),
                                                            );
                                                        },
                                                    );
                                                });
                                            });
                                        ui.add_space(3.0);
                                    }
                                });
                            if let Some(idx) = remove_del {
                                self.staged_deletes.remove(idx);
                            }
                            ui.add_space(4.0);
                        }

                        // Search & filter toolbar
                        ui.horizontal(|ui| {
                            let te = egui::TextEdit::singleline(&mut self.delete_search)
                                .hint_text("搜尋線上基準檔名...")
                                .desired_width((width - 268.0).max(100.0));
                            ui.add(te);
                            if !self.delete_search.is_empty()
                                && ui
                                    .add(egui::Button::new("×").min_size(Vec2::new(22.0, 22.0)))
                                    .clicked()
                            {
                                self.delete_search.clear();
                            }
                            for (f, lbl) in [
                                (DeleteFilter::Mods, "模組"),
                                (DeleteFilter::Packs, "資源"),
                                (DeleteFilter::Config, "設定"),
                                (DeleteFilter::All, "全部"),
                            ] {
                                let act = self.delete_filter == f;
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(lbl).size(10.5).color(if act {
                                                Color32::WHITE
                                            } else {
                                                theme::TEXT_SECONDARY
                                            }),
                                        )
                                        .fill(if act {
                                            theme::BRAND_DEEP
                                        } else {
                                            theme::BG_CONTROL
                                        })
                                        .min_size(Vec2::new(38.0, 22.0)),
                                    )
                                    .clicked()
                                {
                                    self.delete_filter = f;
                                }
                            }
                        });
                        ui.add_space(4.0);

                        let chips_reserve = if self.staged_deletes.is_empty() { 0.0 } else { 52.0 };
                        let list_h = (height - 166.0 - chips_reserve).max(74.0);
                        let mut clicked_rel: Option<String> = None;
                        theme::inset_frame()
                            .inner_margin(Margin::same(6))
                            .show(ui, |ui| {
                                ui.set_min_size(Vec2::new(width - 42.0, list_h));
                                egui::ScrollArea::vertical()
                                    .id_salt("baseline_browser_scroll")
                                    .max_height(list_h)
                                    .show(ui, |ui| {
                                        if self.baseline.is_none() {
                                            ui.label(
                                                RichText::new(if self.baseline_loading {
                                                    "正在載入線上基準清單..."
                                                } else {
                                                    "尚未載入線上基準（仍可手動輸入或挑本機檔加入刪除）"
                                                })
                                                .size(11.5)
                                                .color(theme::TEXT_MUTED),
                                            );
                                        } else if baseline_paths.is_empty() {
                                            ui.label(
                                                RichText::new("沒有符合搜尋條件的檔案")
                                                    .size(11.5)
                                                    .color(theme::TEXT_MUTED),
                                            );
                                        }
                                        for rel in &baseline_paths {
                                            let selected = self
                                                .staged_deletes
                                                .iter()
                                                .any(|d| d.rel_path.eq_ignore_ascii_case(rel));
                                            let (rect, resp) = ui.allocate_exact_size(
                                                Vec2::new(ui.available_width(), 22.0),
                                                egui::Sense::click(),
                                            );
                                            let hovered = resp.hovered() && !self.is_busy;
                                            let fill = if selected {
                                                Color32::from_rgb(56, 24, 24)
                                            } else if hovered {
                                                theme::BG_CONTROL_HOVER
                                            } else {
                                                Color32::TRANSPARENT
                                            };
                                            if fill != Color32::TRANSPARENT {
                                                ui.painter().rect_filled(
                                                    rect,
                                                    CornerRadius::same(5),
                                                    fill,
                                                );
                                            }
                                            let label_str = if selected {
                                                format!("✓ [將刪除] {rel}")
                                            } else {
                                                rel.clone()
                                            };
                                            let text_col = if selected {
                                                theme::ACCENT_RED
                                            } else if hovered {
                                                Color32::WHITE
                                            } else {
                                                theme::TEXT_SECONDARY
                                            };
                                            ui.painter().with_clip_rect(rect.shrink2(Vec2::new(6.0, 0.0))).text(
                                                egui::pos2(rect.left() + 8.0, rect.center().y),
                                                egui::Align2::LEFT_CENTER,
                                                label_str,
                                                egui::FontId::proportional(11.5),
                                                text_col,
                                            );
                                            if !self.is_busy && resp.clicked() {
                                                clicked_rel = Some(rel.clone());
                                            }
                                        }
                                    });
                            });
                        if let Some(r) = clicked_rel {
                            self.toggle_delete_rel(&r);
                        }

                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            let te = egui::TextEdit::singleline(&mut self.manual_delete_input)
                                .hint_text("手動輸入檔名（如 old.jar）或貼上本機路徑")
                                .desired_width((width - 122.0).max(120.0));
                            let resp = ui.add_enabled(!self.is_busy, te);
                            let enter = resp.lost_focus()
                                && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            let clicked = theme::secondary_button(
                                ui,
                                !self.is_busy && !self.manual_delete_input.trim().is_empty(),
                                "加入刪除",
                                11.5,
                                Vec2::new(76.0, 26.0),
                            )
                            .clicked();
                            if enter || clicked {
                                let raw = self.manual_delete_input.trim().to_string();
                                if !raw.is_empty() {
                                    self.manual_delete_input.clear();
                                    self.add_delete_inputs(vec![raw]);
                                }
                            }
                        });
                    });
            },
        );
    }

    fn draw_full_diff_card(&mut self, ui: &mut egui::Ui, width: f32, height: f32) {
        theme::card_frame()
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                ui.set_min_size(Vec2::new(width - 32.0, height - 32.0));
                ui.label(
                    RichText::new("完整整合包資料夾差異比對")
                        .size(15.0)
                        .strong()
                        .color(theme::TEXT_PRIMARY),
                );
                ui.label(
                    RichText::new("選擇或拖曳新版整合包資料夾（最外層、.minecraft 或版本資料夾皆可），系統會以 Rayon 平行掃描 SHA-256，與線上基準比對後自動拆分成玩家補丁與伺服端補丁。")
                        .size(12.0)
                        .color(theme::TEXT_SECONDARY),
                );
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    let display = self
                        .full_diff_source
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| "尚未選擇新版整合包資料夾".to_string());
                    theme::inset_frame().show(ui, |ui| {
                        ui.set_min_width((width - 200.0).max(200.0));
                        ui.label(RichText::new(display).size(12.5).color(theme::TEXT_PRIMARY));
                    });
                    if theme::secondary_button(
                        ui,
                        !self.is_busy,
                        "選擇資料夾",
                        12.5,
                        Vec2::new(108.0, 36.0),
                    )
                    .clicked()
                    {
                        if let Some(dir) = rfd::FileDialog::new()
                            .set_title("選擇新版整合包資料夾")
                            .pick_folder()
                        {
                            self.set_full_diff_dir(dir);
                        }
                    }
                });
                ui.add_space(8.0);
                if let Some(ref resolved) = self.full_diff_resolved {
                    ui.label(
                        RichText::new(format!("✓ 已解析版本目錄：{}", resolved.display()))
                            .size(12.0)
                            .color(theme::ACCENT_GREEN),
                    );
                } else if self.full_diff_source.is_some() {
                    ui.label(
                        RichText::new("⚠ 找不到有效的版本資料夾（需包含 mods/ 子資料夾）")
                            .size(12.0)
                            .color(theme::ACCENT_RED),
                    );
                }
            });
    }

    fn set_full_diff_dir(&mut self, dir: PathBuf) {
        let resolved = resolve_version_dir(&dir);
        if let Some(ref r) = resolved {
            self.log(
                format!("已選擇新版整合包資料夾：{}", r.display()),
                theme::ACCENT_GREEN,
                false,
            );
        } else {
            self.log(
                format!("找不到包含 mods/ 的有效版本資料夾：{}", dir.display()),
                theme::ACCENT_RED,
                false,
            );
        }
        self.full_diff_source = Some(dir);
        self.full_diff_resolved = resolved;
    }

    fn draw_release_card(&mut self, ui: &mut egui::Ui) {
        theme::card_frame()
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("版本標籤").size(12.0).color(theme::TEXT_SECONDARY));
                    let tag_resp = ui.add_enabled(
                        !self.is_busy,
                        egui::TextEdit::singleline(&mut self.tag_input)
                            .hint_text("v6.1FIX.13")
                            .desired_width(130.0),
                    );
                    if tag_resp.changed() {
                        self.tag_auto_filled = false;
                    }
                    ui.add_space(12.0);
                    ui.label(RichText::new("顯示名稱").size(12.0).color(theme::TEXT_SECONDARY));
                    ui.add_enabled(
                        !self.is_busy,
                        egui::TextEdit::singleline(&mut self.version_name_input)
                            .hint_text("留空自動產生（例：6.1FIX.13）")
                            .desired_width(250.0),
                    );
                    ui.add_space(12.0);
                    ui.add_enabled(
                        !self.is_busy,
                        egui::Checkbox::new(
                            &mut self.dry_run,
                            RichText::new("DryRun（僅本機打包預覽，不上傳 GitHub）")
                                .size(12.0)
                                .color(theme::TEXT_PRIMARY),
                        ),
                    );
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("更新說明").size(12.0).color(theme::TEXT_SECONDARY));
                    ui.add_enabled(
                        !self.is_busy,
                        egui::TextEdit::multiline(&mut self.notes_input)
                            .hint_text("留空將自動依新增／更新／刪除模組產生說明")
                            .desired_rows(2)
                            .desired_width(f32::INFINITY),
                    );
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let btn_label = if self.dry_run {
                        "執行本機 DryRun 打包"
                    } else {
                        "預覽並發佈到 GitHub"
                    };
                    if theme::primary_button(ui, !self.is_busy, btn_label, 13.0, Vec2::new(178.0, 34.0))
                        .clicked()
                    {
                        self.validate_and_open_confirm();
                    }
                    if theme::secondary_button(ui, !self.is_busy, "清空清單", 12.0, Vec2::new(82.0, 34.0))
                        .clicked()
                    {
                        self.staged_adds.clear();
                        self.staged_deletes.clear();
                        self.full_diff_source = None;
                        self.full_diff_resolved = None;
                        self.log("已清空待發佈清單", theme::TEXT_MUTED, false);
                    }
                    if theme::secondary_button(ui, true, "開啟工作區", 12.0, Vec2::new(92.0, 34.0))
                        .clicked()
                    {
                        Self::open_folder(&self.workspace_root);
                    }
                    if let Some(ref out_dir) = self.last_output_dir.clone() {
                        if out_dir.is_dir()
                            && theme::secondary_button(
                                ui,
                                true,
                                "開啟輸出資料夾",
                                12.0,
                                Vec2::new(112.0, 34.0),
                            )
                            .clicked()
                        {
                            Self::open_folder(out_dir);
                        }
                    }
                });
            });
    }

    fn draw_log_panel(&mut self, ui: &mut egui::Ui, avail_h: f32) {
        let log_h = avail_h.clamp(110.0, 210.0);
        theme::card_frame()
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("執行紀錄")
                            .size(12.0)
                            .strong()
                            .color(theme::TEXT_SECONDARY),
                    );
                    if self.is_busy {
                        ui.add_space(6.0);
                        ui.spinner();
                        ui.label(
                            RichText::new("處理中...")
                                .size(11.5)
                                .color(theme::ACCENT_AMBER),
                        );
                    }
                });
                theme::inset_frame()
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("pub_log_scroll")
                            .stick_to_bottom(true)
                            .max_height((log_h - 46.0).max(66.0))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                for line in &self.logs {
                                    let txt = format!("[{}] {}", line.time, line.text);
                                    let mut rt = RichText::new(txt).size(11.5).color(line.color);
                                    if line.bold {
                                        rt = rt.strong();
                                    }
                                    ui.label(rt);
                                }
                            });
                    });
            });
    }

    fn draw_modals(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.show_confirm_modal {
                self.show_confirm_modal = false;
            } else if self.error_popup.is_some() {
                self.error_popup = None;
            } else if self.info_popup.is_some() {
                self.info_popup = None;
            }
        }

        if self.show_confirm_modal {
            let mut cancel = false;
            let mut confirm = false;
            egui::Window::new("確認發佈內容（全相對路徑）")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_min_width(520.0);
                    ui.set_max_width(600.0);
                    let mode_txt = match self.mode {
                        PublishMode::QuickPush => "雙端／客戶端快推",
                        PublishMode::QuickPushServer => "純伺服端快推（玩家 0 MB）",
                        PublishMode::FullDiff => "完整資料夾比對",
                    };
                    let base_txt = self
                        .baseline
                        .as_ref()
                        .map(|b| b.prev_tag.as_str())
                        .unwrap_or("未載入");
                    let action_txt = if self.dry_run { "本機 DryRun 打包" } else { "上傳至 GitHub" };
                    ui.label(
                        RichText::new(format!(
                            "版本：{} ｜ 基準：{base_txt} ｜ 模式：{mode_txt} ｜ 動作：{action_txt}",
                            self.tag_input.trim()
                        ))
                        .size(12.5)
                        .strong()
                        .color(theme::ACCENT_AMBER),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("以下所有路徑皆為可移植的相對路徑，套用時會接在每位玩家／伺服器各自的資料夾後方：")
                            .size(11.5)
                            .color(theme::TEXT_SECONDARY),
                    );
                    ui.add_space(6.0);
                    theme::inset_frame().show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("confirm_preview_scroll")
                            .max_height(240.0)
                            .show(ui, |ui| {
                                if self.mode == PublishMode::FullDiff {
                                    if let Some(ref r) = self.full_diff_resolved {
                                        ui.label(
                                            RichText::new(format!("來源目錄：{}", r.display()))
                                                .size(12.0)
                                                .color(theme::TEXT_PRIMARY),
                                        );
                                    }
                                } else {
                                    for a in &self.staged_adds {
                                        ui.label(
                                            RichText::new(format!(
                                                "+ [{}] {} ({})",
                                                a.scope_label,
                                                a.rel_path,
                                                format_bytes(a.size)
                                            ))
                                            .size(12.0)
                                            .color(theme::ACCENT_GREEN),
                                        );
                                    }
                                    for d in &self.staged_deletes {
                                        let st = if d.in_baseline { "基準內" } else { "自訂" };
                                        ui.label(
                                            RichText::new(format!("- [刪除/{st}] {}", d.rel_path))
                                                .size(12.0)
                                                .color(theme::ACCENT_RED),
                                        );
                                    }
                                }
                            });
                    });
                    ui.add_space(12.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if theme::primary_button(
                            ui,
                            true,
                            if self.dry_run { "確定執行 DryRun" } else { "確定發佈至 GitHub" },
                            12.5,
                            Vec2::new(146.0, 32.0),
                        )
                        .clicked()
                        {
                            confirm = true;
                        }
                        if theme::secondary_button(ui, true, "取消", 12.5, Vec2::new(76.0, 32.0))
                            .clicked()
                        {
                            cancel = true;
                        }
                    });
                });
            if cancel {
                self.show_confirm_modal = false;
            }
            if confirm {
                self.start_publish();
            }
        }

        if let Some(err) = self.error_popup.clone() {
            egui::Window::new("操作提示")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_max_width(480.0);
                    ui.label(RichText::new(&err).size(12.5).color(theme::ACCENT_RED));
                    ui.add_space(10.0);
                    if theme::primary_button(ui, true, "確定", 12.0, Vec2::new(78.0, 30.0))
                        .clicked()
                    {
                        self.error_popup = None;
                    }
                });
        }

        if let Some((title, body)) = self.info_popup.clone() {
            egui::Window::new(&title)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_max_width(480.0);
                    ui.label(RichText::new(&body).size(12.5).color(theme::TEXT_PRIMARY));
                    ui.add_space(10.0);
                    if theme::primary_button(ui, true, "確定", 12.0, Vec2::new(78.0, 30.0))
                        .clicked()
                    {
                        self.info_popup = None;
                    }
                });
        }
    }
}

impl eframe::App for PublisherApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_messages();

        if ctx.input(|i| i.viewport().close_requested()) && self.is_busy {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.info_popup = Some((
                "發佈進行中".to_string(),
                "正在打包、驗證或上傳至 GitHub Release，請等待完成後再關閉視窗以免殘留草稿。".to_string(),
            ));
        }

        let (dropped, hovering, shift_down) = ctx.input(|i| {
            (
                i.raw.dropped_files.clone(),
                !i.raw.hovered_files.is_empty(),
                i.modifiers.shift,
            )
        });

        if !dropped.is_empty() && !self.is_busy {
            let paths: Vec<PathBuf> = dropped.into_iter().filter_map(|df| df.path).collect();
            if self.mode == PublishMode::FullDiff {
                if let Some(first) = paths.into_iter().next() {
                    let dir = if first.is_dir() {
                        first
                    } else {
                        first.parent().unwrap_or(&first).to_path_buf()
                    };
                    self.set_full_diff_dir(dir);
                }
            } else if shift_down {
                let raw: Vec<String> = paths
                    .into_iter()
                    .map(|p| p.to_string_lossy().to_string())
                    .collect();
                self.add_delete_inputs(raw);
            } else {
                self.add_local_files(paths);
            }
        }

        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(theme::BG_MAIN))
            .show(ctx, |ui| {
                self.draw_header(ui);
                Frame::NONE
                    .inner_margin(Margin::symmetric(18, 12))
                    .show(ui, |ui| {
                        self.draw_mode_tabs(ui);
                        ui.add_space(8.0);

                        let full_w = ui.available_width();
                        let split_h = 318.0_f32;
                        if matches!(self.mode, PublishMode::QuickPush | PublishMode::QuickPushServer) {
                            let gap = 12.0;
                            let left_w = ((full_w - gap) * 0.44).floor();
                            let right_w = full_w - gap - left_w;
                            ui.horizontal(|ui| {
                                self.draw_add_card(ui, left_w, split_h);
                                ui.add_space(gap);
                                self.draw_delete_card(ui, right_w, split_h);
                            });
                        } else {
                            self.draw_full_diff_card(ui, full_w, split_h);
                        }

                        ui.add_space(10.0);
                        self.draw_release_card(ui);
                        ui.add_space(10.0);
                        let rem_h = ui.available_height();
                        self.draw_log_panel(ui, rem_h);
                    });
            });

        self.draw_modals(ctx);

        if hovering && !self.is_busy {
            let screen = ctx.content_rect();
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("pub_drop_overlay"),
            ));
            let (bg, border, text) = if self.mode == PublishMode::FullDiff {
                (
                    Color32::from_rgba_unmultiplied(48, 32, 12, 215),
                    theme::ACCENT_AMBER,
                    "放開即可指定新版整合包資料夾",
                )
            } else if shift_down {
                (
                    Color32::from_rgba_unmultiplied(56, 20, 20, 215),
                    theme::ACCENT_RED,
                    "放開即可將檔案轉為「相對路徑」加入刪除清單",
                )
            } else {
                (
                    Color32::from_rgba_unmultiplied(18, 42, 34, 215),
                    theme::ACCENT_GREEN,
                    "放開加入「新增／更新」（按住 Shift 拖曳則加入刪除）",
                )
            };
            painter.rect_filled(screen, 0.0, bg);
            painter.rect_stroke(
                screen.shrink(16.0),
                CornerRadius::same(14),
                Stroke::new(2.0_f32, border),
                egui::StrokeKind::Inside,
            );
            painter.text(
                screen.center(),
                egui::Align2::CENTER_CENTER,
                text,
                egui::FontId::proportional(22.0),
                Color32::WHITE,
            );
        }

        if self.is_busy || self.baseline_loading {
            ctx.request_repaint_after(std::time::Duration::from_millis(80));
        }

        self.handle_screenshot(ctx);
    }
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let mut preview_out: Option<PathBuf> = None;
    let mut force_software = std::env::var("COBBLEMON_SOFTWARE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--version" => {
                println!("{APP_VERSION}");
                return Ok(());
            }
            "--software" => {
                force_software = true;
            }
            "--render-preview" if i + 1 < args.len() => {
                preview_out = Some(PathBuf::from(&args[i + 1]));
                i += 1;
            }
            _ => {}
        }
        i += 1;
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("方可夢版本發佈器")
        .with_inner_size([980.0, 760.0])
        .with_min_inner_size([880.0, 660.0])
        .with_resizable(true);
    if let Some(icon) = theme::load_window_icon(ICON_ICO) {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Wgpu,
        wgpu_options: theme::build_wgpu_configuration(force_software),
        ..Default::default()
    };

    if let Err(e) = eframe::run_native(
        "方可夢版本發佈器",
        options,
        Box::new(move |cc| Ok(Box::new(PublisherApp::new(cc, preview_out)))),
    ) {
        let log_path = std::env::temp_dir().join("cobblemon-publisher-startup-error.log");
        let msg = format!(
            "方可夢版本發佈器 v{APP_VERSION} 啟動失敗：\n{e}\n\n提示：若為顯示卡驅動或遠端桌面相容問題，請改用指令列加上 --software 參數啟動。"
        );
        let _ = std::fs::write(&log_path, &msg);
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("方可夢版本發佈器 — 啟動失敗")
            .set_description(format!("{msg}\n\n錯誤紀錄：{}\n", log_path.display()))
            .show();
        return Err(e);
    }
    Ok(())
}
