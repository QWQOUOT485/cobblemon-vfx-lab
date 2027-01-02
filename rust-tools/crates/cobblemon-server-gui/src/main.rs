#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[path = "../../orbit.rs"]
mod orbit;
mod theme;

use anyhow::{bail, Result};
use chrono::Local;
use cobblemon_core::hash::compute_sha256;
use cobblemon_core::net::{fetch_manifest_json, head_check};
use cobblemon_core::path_safety::format_bytes;
use cobblemon_core::protection::server as srv_prot;
use cobblemon_core::schema::{
    DiffPatchMeta, DiffSummary, Manifest, SelfUpdateCheckResult, ServerActions, ServerUserSettings,
    SyncActionItem, UpdaterExeInfo,
};
use cobblemon_core::self_update::{
    check_self_update, cleanup_stale_artifacts, compare_semver, download_and_verify_self_update,
    get_log_file_path, get_updates_root_dir, is_directory_writable, reset_log,
    spawn_and_verify_helper, validate_executable_file, SelfUpdateScriptOptions,
};
use cobblemon_core::sync_server::{
    apply_sync_plan, apply_sync_plan_with_local_zips, build_mod_lock_rows, build_sync_plan,
    build_sync_plan_from_diffs, default_server_settings_path, is_server_running,
    load_server_settings, load_server_sync_state, resolve_server_dir, rollback_from_backup,
    save_server_settings, save_server_sync_state, ModLockKind, ModLockRow, SyncPlan,
};
use cobblemon_core::zip_util::build_patch_zip;
use eframe::egui::{self, Align, Color32, CornerRadius, Frame, Layout, Margin, RichText, Stroke, Vec2};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const USER_AGENT: &str = concat!("CobblemonServerUpdater/", env!("CARGO_PKG_VERSION"));
const LOG_FILE_NAME: &str = "cobblemon-server-self-update.log";
const COVER_JPG: &[u8] = include_bytes!("../../../assets/rayquaza_server_cover.jpg");
const ICON_ICO: &[u8] = include_bytes!("../../../assets/rayquaza_server_icon.ico");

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
    Status(String, String, Option<u32>),
    Checked {
        manifest: Manifest,
        self_update: SelfUpdateCheckResult,
        plan: Option<SyncPlan>,
        plan_err: Option<String>,
        server_running: bool,
        is_manual: bool,
    },
    CheckFailed(String),
    SyncDone {
        tag: String,
        applied: usize,
        deleted: usize,
        backup_dir: PathBuf,
    },
    SyncFailed(String),
    RollbackDone {
        restored: usize,
        removed: usize,
    },
    SelfUpdateReadyToExit(String),
    SelfUpdateFailed(String),
}

#[derive(Clone)]
struct TripleUnlockState {
    rel_path: String,
    step: u8, // 1, 2, or 3
}

struct ServerUpdaterApp {
    orbit: orbit::Orbit,
    cover: Option<egui::TextureHandle>,
    settings_path: PathBuf,
    settings: ServerUserSettings,
    server_dir: Option<PathBuf>,
    latest_manifest: Option<Manifest>,
    latest_self_update: Option<SelfUpdateCheckResult>,
    current_plan: Option<SyncPlan>,
    server_running: bool,
    is_busy: bool,
    status_text: String,
    speed_text: String,
    progress_permille: u32,
    hero_badge: String,
    local_ver_text: String,
    local_dot: Color32,
    remote_ver_text: String,
    remote_dot: Color32,
    pill_text: String,
    pill_bg: Color32,
    pill_border: Color32,
    pill_fg: Color32,
    logs: Vec<LogLine>,
    // Mod lock modal state
    show_mod_lock: bool,
    mod_lock_rows: Vec<ModLockRow>,
    mod_lock_keep: HashSet<String>,
    mod_lock_search: String,
    mod_lock_filter: usize, // 0=all, 1=locked, 2=unlocked, 3=custom
    mod_lock_selected: Option<String>,
    mod_lock_dirty: bool,
    triple_unlock: Option<TripleUnlockState>,
    // Other modals
    show_self_update_modal: bool,
    show_rollback_confirm: bool,
    show_relock_all_confirm: bool,
    allow_real_exit: bool,
    error_popup: Option<String>,
    info_popup: Option<(String, String)>,
    // Async channel
    tx: Sender<WorkerMsg>,
    rx: Receiver<WorkerMsg>,
    // Preview capture
    preview_out: Option<PathBuf>,
    frame_count: u32,
    screenshot_requested: bool,
}

impl ServerUpdaterApp {
    fn new(cc: &eframe::CreationContext<'_>, updated_from: Option<String>, preview_out: Option<PathBuf>) -> Self {
        theme::install_cjk_fonts(&cc.egui_ctx);
        theme::apply_theme(&cc.egui_ctx);
        let cover = theme::load_cover_texture(&cc.egui_ctx, COVER_JPG);
        let (tx, rx) = mpsc::channel();
        let settings_path = default_server_settings_path();
        let is_preview = preview_out.is_some();
        let orbit = orbit::Orbit::new(cc, true, is_preview);

        let settings = if is_preview {
            ServerUserSettings::default()
        } else {
            load_server_settings(&settings_path)
        };

        let mut server_dir = None;
        if !is_preview {
            if let Ok(exe) = std::env::current_exe() {
                cleanup_stale_artifacts(&exe, "CobblemonServerUpdater");
                if let Some(dir) = exe.parent() {
                    server_dir = resolve_server_dir(dir);
                }
            }
            if server_dir.is_none() && !settings.server_dir.is_empty() {
                server_dir = resolve_server_dir(&PathBuf::from(&settings.server_dir));
            }
        }

        let mut app = Self {
            orbit,
            cover,
            settings_path,
            settings,
            server_dir,
            latest_manifest: None,
            latest_self_update: None,
            current_plan: None,
            server_running: false,
            is_busy: false,
            status_text: "正在檢查伺服器與遠端差異（不會自動下載、不會自動開服）...".to_string(),
            speed_text: String::new(),
            progress_permille: 0,
            hero_badge: "檢查中...".to_string(),
            local_ver_text: "伺服器版本：未選目錄".to_string(),
            local_dot: theme::TEXT_MUTED,
            remote_ver_text: "最新版本：檢查中...".to_string(),
            remote_dot: theme::ACCENT_CYAN,
            pill_text: "檢查中".to_string(),
            pill_bg: Color32::from_rgba_unmultiplied(255, 255, 255, 14),
            pill_border: Color32::from_rgba_unmultiplied(255, 255, 255, 36),
            pill_fg: theme::TEXT_SECONDARY,
            logs: Vec::new(),
            show_mod_lock: false,
            mod_lock_rows: Vec::new(),
            mod_lock_keep: HashSet::new(),
            mod_lock_search: String::new(),
            mod_lock_filter: 0,
            mod_lock_selected: None,
            mod_lock_dirty: false,
            triple_unlock: None,
            show_self_update_modal: false,
            show_rollback_confirm: false,
            show_relock_all_confirm: false,
            allow_real_exit: false,
            error_popup: None,
            info_popup: None,
            tx,
            rx,
            preview_out,
            frame_count: 0,
            screenshot_requested: false,
        };

        if is_preview {
            app.populate_preview();
        } else {
            app.refresh_labels();
            if let Some(from) = updated_from {
                app.push_log(
                    format!("伺服器更新器已成功自更新：v{from} -> v{APP_VERSION}！"),
                    theme::ACCENT_EMERALD_SOFT,
                    true,
                );
            }
            app.spawn_check(cc.egui_ctx.clone(), false);
        }

        app
    }

    fn populate_preview(&mut self) {
        self.hero_badge = "v6.1FIX.6".to_string();
        self.server_dir = Some(PathBuf::from(r"D:\Cobblemon\Server"));
        self.local_ver_text = "伺服器版本：v6.1FIX.5".to_string();
        self.local_dot = theme::ACCENT_AMBER;
        self.remote_ver_text = "最新版本：v6.1FIX.6".to_string();
        self.remote_dot = theme::ACCENT_EMERALD_SOFT;
        self.pill_text = "待同步".to_string();
        self.pill_bg = Color32::from_rgba_unmultiplied(245, 158, 11, 34);
        self.pill_border = Color32::from_rgba_unmultiplied(251, 191, 36, 120);
        self.pill_fg = Color32::from_rgb(253, 224, 71);
        self.status_text = "預覽完成：待套用 1 檔、待刪除 0 檔（純伺服端補丁）".to_string();
        self.speed_text = "預估 457 KB".to_string();
        self.push_log(
            format!("伺服器更新器 v{APP_VERSION} 已完成差異比對"),
            theme::ACCENT_EMERALD_SOFT,
            true,
        );
        self.push_log(
            "  + [套用] mods/ironfurnacesfabric-1.21.1-1.1.0.jar".to_string(),
            theme::ACCENT_EMERALD_SOFT,
            false,
        );
        self.push_log(
            "  * [保護略過] server.properties / world/ / showdown/ / 既有 config/".to_string(),
            theme::ACCENT_CYAN,
            false,
        );
        self.push_log(
            "  • 同步完成後不會自動開服，請至 GSM 面板手動啟動伺服器。".to_string(),
            theme::TEXT_SECONDARY,
            false,
        );
    }

    fn open_folder_in_explorer(dir: &std::path::Path) {
        #[cfg(windows)]
        {
            let _ = std::process::Command::new("explorer.exe").arg(dir).spawn();
        }
        #[cfg(not(windows))]
        {
            let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
        }
    }

    fn select_server_dir(&mut self, folder: &std::path::Path, ctx: egui::Context) {
        match resolve_server_dir(folder) {
            Some(sd) => {
                self.server_dir = Some(sd.clone());
                self.settings.server_dir = sd.to_string_lossy().to_string();
                let _ = save_server_settings(&self.settings_path, &self.settings);
                self.push_log(format!("已選擇伺服器目錄：{}", sd.display()), theme::ACCENT_CYAN, false);
                self.spawn_check(ctx, true);
            }
            None => {
                self.error_popup = Some("此資料夾找不到 server.properties，請選擇正確的伺服器根目錄。".to_string());
            }
        }
    }

    fn push_log(&mut self, text: String, color: Color32, bold: bool) {
        let time = Local::now().format("%H:%M:%S").to_string();
        self.logs.push(LogLine { time, text, color, bold });
        if self.logs.len() > 600 {
            let drain = self.logs.len() - 600;
            self.logs.drain(0..drain);
        }
    }

    fn refresh_labels(&mut self) {
        if let Some(ref sd) = self.server_dir {
            let st = load_server_sync_state(sd);
            if st.tag.is_empty() {
                self.local_ver_text = "伺服器版本：未記錄".to_string();
                self.local_dot = theme::ACCENT_AMBER;
            } else if let (Some(ref m), Some(ref pl)) = (&self.latest_manifest, &self.current_plan) {
                if !st.tag.eq_ignore_ascii_case(&m.tag)
                    && pl.needed_apply.is_empty()
                    && pl.needed_delete.is_empty()
                    && pl.client_only_skipped_count > 0
                {
                    self.local_ver_text = format!("伺服器版本：{}（與 {} 伺服端一致）", st.tag, m.tag);
                    self.local_dot = theme::ACCENT_EMERALD_SOFT;
                } else {
                    self.local_ver_text = format!("伺服器版本：{}", st.tag);
                    self.local_dot = theme::ACCENT_EMERALD_SOFT;
                }
            } else {
                self.local_ver_text = format!("伺服器版本：{}", st.tag);
                self.local_dot = theme::ACCENT_EMERALD_SOFT;
            }
        } else {
            self.local_ver_text = "伺服器版本：請先選目錄".to_string();
            self.local_dot = theme::TEXT_MUTED;
        }

        if let Some(ref m) = self.latest_manifest {
            self.hero_badge = m.tag.clone();
            self.remote_ver_text = format!("最新版本：{}", m.tag);
            self.remote_dot = theme::ACCENT_CYAN;
        }
    }

    fn spawn_check(&mut self, ctx: egui::Context, is_manual: bool) {
        if self.is_busy {
            return;
        }
        self.is_busy = true;
        let server_dir = self.server_dir.clone();
        let protect_cfg = self.settings.protect_existing_configs;
        let tx = self.tx.clone();
        self.status_text = "正在讀取最新 metadata.zip 並比對差異...".to_string();
        self.push_log(
            if is_manual {
                "正在手動重新檢查遠端與伺服器差異..."
            } else {
                "正在連線檢查版本與差異（不會自動下載、不會自動開服）..."
            }
            .to_string(),
            theme::TEXT_SECONDARY,
            false,
        );

        thread::spawn(move || {
            #[allow(clippy::type_complexity)]
            let res = (|| -> Result<(Manifest, SelfUpdateCheckResult, Option<SyncPlan>, Option<String>, bool)> {
                let raw = fetch_manifest_json(USER_AGENT, 25)?;
                let manifest: Manifest = serde_json::from_str(&raw)?;
                if manifest.tag.is_empty() {
                    bail!("遠端 manifest.json 格式異常。");
                }
                let exe = std::env::current_exe().unwrap_or_default();
                let self_upd = check_self_update(manifest.server_updater_exe.as_ref(), &exe, APP_VERSION);
                let srv_running = server_dir
                    .as_ref()
                    .map(|sd| is_server_running(sd))
                    .unwrap_or(false);
                let (plan, plan_err) = if let Some(ref sd) = server_dir {
                    let st = load_server_sync_state(sd);
                    match build_sync_plan(&manifest, sd, &st.tag, protect_cfg, USER_AGENT) {
                        Ok(p) => (Some(p), None),
                        Err(e) => (None, Some(e.to_string())),
                    }
                } else {
                    (None, None)
                };
                Ok((manifest, self_upd, plan, plan_err, srv_running))
            })();
            match res {
                Ok((manifest, self_update, plan, plan_err, server_running)) => {
                    let _ = tx.send(WorkerMsg::Checked {
                        manifest,
                        self_update,
                        plan,
                        plan_err,
                        server_running,
                        is_manual,
                    });
                }
                Err(e) => {
                    let _ = tx.send(WorkerMsg::CheckFailed(e.to_string()));
                }
            }
            ctx.request_repaint();
        });
    }

    fn spawn_sync(&mut self, ctx: egui::Context) {
        let Some(sd) = self.server_dir.clone() else {
            self.info_popup = Some(("提醒".to_string(), "請先選擇伺服器資料夾！".to_string()));
            return;
        };
        let Some(plan) = self.current_plan.clone() else {
            self.info_popup = Some(("提醒".to_string(), "尚未完成差異預覽，請先按「重新檢查」。".to_string()));
            return;
        };
        if plan.needed_apply.is_empty() && plan.needed_delete.is_empty() {
            self.info_popup = Some(("已是最新".to_string(), "所有官方伺服端項目皆已同步，無須套用任何變更！".to_string()));
            return;
        }
        if self.is_busy {
            return;
        }
        self.is_busy = true;
        let tx = self.tx.clone();
        let applied_cnt = plan.needed_apply.len();
        let deleted_cnt = plan.needed_delete.len();
        let to_tag = plan.to_tag.clone();

        thread::spawn(move || {
            let tx_s = tx.clone();
            let ctx_s = ctx.clone();
            let tx_l = tx.clone();
            let ctx_l = ctx.clone();
            let res = apply_sync_plan(
                &plan,
                &sd,
                USER_AGENT,
                |msg, spd, pct| {
                    let _ = tx_s.send(WorkerMsg::Status(msg, spd, Some(pct)));
                    ctx_s.request_repaint();
                },
                |lg| {
                    let _ = tx_l.send(WorkerMsg::Log(lg, theme::TEXT_PRIMARY, false));
                    ctx_l.request_repaint();
                },
                false,
            );
            match res {
                Ok(backup_dir) => {
                    let _ = tx.send(WorkerMsg::SyncDone {
                        tag: to_tag,
                        applied: applied_cnt,
                        deleted: deleted_cnt,
                        backup_dir,
                    });
                }
                Err(e) => {
                    let _ = tx.send(WorkerMsg::SyncFailed(e.to_string()));
                }
            }
            ctx.request_repaint();
        });
    }

    fn spawn_rollback(&mut self, ctx: egui::Context) {
        if self.is_busy {
            return;
        }
        let Some(sd) = self.server_dir.clone() else {
            return;
        };
        let st = load_server_sync_state(&sd);
        if st.last_backup_dir.is_empty() {
            self.info_popup = Some(("無備份紀錄".to_string(), "尚未找到可供還原的上次備份紀錄。".to_string()));
            return;
        }
        let bk = PathBuf::from(st.last_backup_dir);
        self.is_busy = true;
        let tx = self.tx.clone();
        thread::spawn(move || {
            match rollback_from_backup(&sd, &bk) {
                Ok((restored, removed)) => {
                    let _ = tx.send(WorkerMsg::RollbackDone { restored, removed });
                }
                Err(e) => {
                    let _ = tx.send(WorkerMsg::SyncFailed(format!("還原失敗：{e}")));
                }
            }
            ctx.request_repaint();
        });
    }

    fn spawn_self_update(&mut self, ctx: egui::Context) {
        if self.is_busy {
            return;
        }
        let Ok(self_exe) = std::env::current_exe() else {
            self.error_popup = Some("無法取得目前執行檔路徑。".to_string());
            return;
        };
        let exe_dir = self_exe.parent().unwrap_or_else(|| std::path::Path::new("."));
        if !is_directory_writable(exe_dir) {
            self.error_popup = Some(format!(
                "無法寫入更新器所在資料夾：\n{}",
                exe_dir.display()
            ));
            return;
        }
        self.is_busy = true;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let ts = Local::now().format("%Y%m%d%H%M%S").to_string();
            let work_dir = get_updates_root_dir("CobblemonServerUpdater")
                .join(format!("upd-{ts}-{}", std::process::id()));
            let res = (|| -> Result<String> {
                reset_log(&format!("CobblemonServerUpdater self-update v{APP_VERSION}"), LOG_FILE_NAME);
                let raw = fetch_manifest_json(USER_AGENT, 25)?;
                let manifest: Manifest = serde_json::from_str(&raw)?;
                let fresh = check_self_update(manifest.server_updater_exe.as_ref(), &self_exe, APP_VERSION);
                if !fresh.has_update {
                    bail!("更新器目前已是最新版本 (v{APP_VERSION})。");
                }
                let tx_p = tx.clone();
                let ctx_p = ctx.clone();
                let staged = download_and_verify_self_update(
                    &fresh,
                    &work_dir,
                    "CobblemonServerUpdater-new.exe",
                    USER_AGENT,
                    |done, total, mbps| {
                        let pct = done
                            .saturating_mul(850)
                            .checked_div(total)
                            .unwrap_or(200) as u32;
                        let show = done
                            .saturating_mul(100)
                            .checked_div(total)
                            .unwrap_or(0)
                            .min(100);
                        let _ = tx_p.send(WorkerMsg::Status(
                            format!("下載新版伺服器更新器：{} / {}", format_bytes(done), format_bytes(total)),
                            format!("{show}%  ·  {mbps:.1} MB/s"),
                            Some(pct.clamp(50, 900)),
                        ));
                        ctx_p.request_repaint();
                    },
                )?;
                let opts = SelfUpdateScriptOptions {
                    pid: std::process::id(),
                    target_exe: self_exe.clone(),
                    downloaded_exe: staged,
                    expected_sha256: fresh.expected_sha256,
                    relaunch_exe: self_exe,
                    relaunch_args: format!("--updated-from {APP_VERSION}"),
                    work_dir: work_dir.clone(),
                    log_file_name: LOG_FILE_NAME.to_string(),
                    mutex_prefix: "CobblemonServerUpdater".to_string(),
                    max_wait_iterations: 90,
                    max_backup_retries: 20,
                    max_copy_retries: 30,
                    skip_alive_check: false,
                    skip_relaunch_on_failure: false,
                    keep_work_dir_on_exit: false,
                };
                spawn_and_verify_helper(&opts, 3500)
            })();
            match res {
                Ok(via) => {
                    let _ = tx.send(WorkerMsg::SelfUpdateReadyToExit(via));
                }
                Err(e) => {
                    let _ = std::fs::remove_dir_all(&work_dir);
                    let _ = tx.send(WorkerMsg::SelfUpdateFailed(e.to_string()));
                }
            }
            ctx.request_repaint();
        });
    }

    fn open_mod_lock_modal(&mut self) {
        let Some(ref sd) = self.server_dir else {
            self.info_popup = Some(("提醒".to_string(), "請先選擇伺服器資料夾！".to_string()));
            return;
        };
        self.mod_lock_keep = srv_prot::load_custom_keep_list(sd);
        self.mod_lock_search.clear();
        self.mod_lock_filter = 0;
        self.mod_lock_selected = None;
        self.mod_lock_dirty = false;
        self.triple_unlock = None;
        self.reload_mod_lock_rows();
        self.show_mod_lock = true;
    }

    fn reload_mod_lock_rows(&mut self) {
        if let Some(ref sd) = self.server_dir {
            self.mod_lock_rows = build_mod_lock_rows(
                sd,
                self.latest_manifest.as_ref(),
                self.current_plan.as_ref(),
                &self.mod_lock_keep,
            );
        }
    }

    fn process_messages(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                WorkerMsg::Log(t, c, b) => self.push_log(t, c, b),
                WorkerMsg::Status(s, spd, pct) => {
                    self.status_text = s;
                    self.speed_text = spd;
                    if let Some(p) = pct {
                        self.progress_permille = p.min(1000);
                    }
                }
                WorkerMsg::Checked {
                    manifest,
                    self_update,
                    plan,
                    plan_err,
                    server_running,
                    is_manual,
                } => {
                    self.is_busy = false;
                    let srv_cnt = manifest.server_managed_mods.len();
                    let has_upd = self_update.has_update;
                    let latest_v = self_update.latest_version.clone();
                    self.latest_manifest = Some(manifest.clone());
                    self.latest_self_update = Some(self_update);
                    self.current_plan = plan.clone();
                    self.server_running = server_running;
                    self.refresh_labels();

                    if server_running {
                        self.push_log(
                            "⚠ 偵測到伺服器正在執行中 — 同步前請先至 GSM 面板安全存檔並關服！".to_string(),
                            theme::ACCENT_AMBER,
                            true,
                        );
                    }

                    if has_upd {
                        self.push_log(
                            format!("偵測到伺服器更新器新版：v{}，請點上方綠色按鈕安全更新。", latest_v),
                            theme::ACCENT_EMERALD_SOFT,
                            true,
                        );
                    } else if is_manual {
                        self.push_log(format!("更新器已是最新版本 (v{APP_VERSION})。"), theme::TEXT_SECONDARY, false);
                    }

                    if let Some(pe) = plan_err {
                        self.status_text = format!("差異比對失敗：{pe}");
                        self.push_log(format!("差異比對失敗：{pe}"), theme::ACCENT_RED, true);
                    } else if let Some(pl) = plan {
                        if pl.needed_apply.is_empty() && pl.needed_delete.is_empty() {
                            self.pill_text = "已是最新".to_string();
                            self.pill_bg = Color32::from_rgba_unmultiplied(16, 185, 129, 34);
                            self.pill_border = Color32::from_rgba_unmultiplied(52, 211, 153, 120);
                            self.pill_fg = theme::ACCENT_EMERALD_SOFT;
                            self.progress_permille = 1000;
                            self.speed_text = "100%".to_string();
                            let mut st = self
                                .server_dir
                                .as_ref()
                                .map(|sd| load_server_sync_state(sd))
                                .unwrap_or_default();
                            let local_tag = st.tag.clone();
                            let has_protected_config_skips = pl
                                .protected_skipped
                                .iter()
                                .any(|it| srv_prot::is_config_path(&it.path));
                            if !local_tag.eq_ignore_ascii_case(&manifest.tag) && pl.client_only_skipped_count > 0 {
                                if !has_protected_config_skips {
                                    if let Some(ref sd) = self.server_dir {
                                        st.tag = manifest.tag.clone();
                                        st.version_name = manifest.version_name.clone();
                                        let _ = save_server_sync_state(sd, &mut st);
                                        self.refresh_labels();
                                    }
                                }
                                self.status_text = format!(
                                    "伺服器已是最新狀態（{} 僅含客戶端變更，免停服同步）",
                                    manifest.tag
                                );
                            } else {
                                if !local_tag.eq_ignore_ascii_case(&manifest.tag) && !has_protected_config_skips {
                                    if let Some(ref sd) = self.server_dir {
                                        st.tag = manifest.tag.clone();
                                        st.version_name = manifest.version_name.clone();
                                        let _ = save_server_sync_state(sd, &mut st);
                                        self.refresh_labels();
                                    }
                                }
                                self.status_text = format!(
                                    "伺服器已是最新狀態 ({})，已保護 {} 檔。",
                                    manifest.tag,
                                    pl.protected_skipped.len()
                                );
                            }
                            self.push_log(
                                format!("伺服器已是最新 ({})！權威伺服端模組清單：{srv_cnt} 個。", manifest.tag),
                                theme::ACCENT_EMERALD_SOFT,
                                true,
                            );
                        } else {
                            self.pill_text = "待同步".to_string();
                            self.pill_bg = Color32::from_rgba_unmultiplied(245, 158, 11, 34);
                            self.pill_border = Color32::from_rgba_unmultiplied(251, 191, 36, 120);
                            self.pill_fg = Color32::from_rgb(253, 224, 71);
                            self.progress_permille = 0;
                            self.speed_text = format!("預估 {}", format_bytes(pl.total_download_bytes));
                            if self.server_running {
                                self.pill_text = "運行中·待同步".to_string();
                                self.pill_bg = Color32::from_rgba_unmultiplied(239, 68, 68, 36);
                                self.pill_border = Color32::from_rgba_unmultiplied(248, 113, 113, 140);
                                self.pill_fg = theme::ACCENT_RED;
                                self.status_text = format!(
                                    "⚠ 伺服器執行中！請先關服再同步（待套用 {} 檔、刪除 {} 檔）",
                                    pl.needed_apply.len(),
                                    pl.needed_delete.len()
                                );
                            } else {
                                self.status_text = format!(
                                    "待套用 {} 檔、待刪除 {} 檔、已保護略過 {} 檔（點擊「開始同步伺服器」執行）",
                                    pl.needed_apply.len(),
                                    pl.needed_delete.len(),
                                    pl.protected_skipped.len()
                                );
                            }
                            for it in &pl.needed_apply {
                                self.push_log(format!("  + [套用] {}", it.path), theme::ACCENT_EMERALD_SOFT, false);
                            }
                            for it in &pl.needed_delete {
                                self.push_log(format!("  - [刪除] {}", it.path), theme::ACCENT_AMBER, false);
                            }
                            for it in &pl.protected_skipped {
                                self.push_log(format!("  * [保護略過] {}（{}）", it.path, it.reason), theme::ACCENT_CYAN, false);
                            }
                        }
                    } else {
                        self.pill_text = "未選目錄".to_string();
                        self.status_text = "請先選擇伺服器根目錄（含 server.properties）。".to_string();
                    }
                }
                WorkerMsg::CheckFailed(err) => {
                    self.is_busy = false;
                    self.status_text = format!("檢查失敗：{err}");
                    self.push_log(format!("錯誤：{err}"), theme::ACCENT_RED, true);
                }
                WorkerMsg::SyncDone {
                    tag,
                    applied,
                    deleted,
                    backup_dir,
                } => {
                    self.is_busy = false;
                    self.progress_permille = 1000;
                    self.speed_text = "100%".to_string();
                    self.status_text = format!("同步完成！套用 {applied} 檔、刪除 {deleted} 檔（請至 GSM 面板開服）");
                    self.push_log(
                        format!("同步至 {tag} 成功！備份：{}", backup_dir.display()),
                        theme::ACCENT_EMERALD_SOFT,
                        true,
                    );
                    self.info_popup = Some((
                        "同步完成".to_string(),
                        format!("已順利同步至 {tag}！\n套用：{applied} 檔｜刪除：{deleted} 檔\n\n基於安全原則不會自動開服，請至 GSM 面板手動啟動伺服器。"),
                    ));
                    self.spawn_check(ctx.clone(), false);
                }
                WorkerMsg::SyncFailed(err) => {
                    self.is_busy = false;
                    self.status_text = format!("同步失敗：{err}");
                    self.push_log(format!("錯誤：{err}"), theme::ACCENT_RED, true);
                    self.error_popup = Some(err);
                }
                WorkerMsg::RollbackDone { restored, removed } => {
                    self.is_busy = false;
                    self.push_log(
                        format!("已還原備份：恢復 {restored} 個舊檔、移除 {removed} 個新增檔。"),
                        theme::ACCENT_EMERALD_SOFT,
                        true,
                    );
                    self.info_popup = Some((
                        "還原完成".to_string(),
                        format!("已從上次備份還原：恢復 {restored} 個舊檔、移除 {removed} 個新增檔。"),
                    ));
                    self.spawn_check(ctx.clone(), false);
                }
                WorkerMsg::SelfUpdateReadyToExit(via) => {
                    self.allow_real_exit = true;
                    self.push_log(format!("背景替換程序已啟動 ({via})，即將重啟..."), theme::ACCENT_EMERALD_SOFT, true);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                WorkerMsg::SelfUpdateFailed(err) => {
                    self.is_busy = false;
                    let lp = get_log_file_path(LOG_FILE_NAME);
                    self.push_log(format!("自更新失敗：{err}"), theme::ACCENT_RED, true);
                    self.error_popup = Some(format!("{err}\n\n診斷日誌：\n{}", lp.display()));
                }
            }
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

    fn draw_mod_lock_modal(&mut self, ctx: &egui::Context) {
        if !self.show_mod_lock {
            return;
        }
        let mut open = true;
        let mut close_clicked = false;
        let mut start_unlock: Option<String> = None;

        egui::Window::new("官方模組鎖定與自訂保留清單")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .default_width(720.0)
            .show(ctx, |ui| {
                ui.set_min_width(700.0);
                Frame::NONE
                    .fill(theme::BG_INSET)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("[鎖定] 官方補丁項目預設強制鎖定（防止誤刪或漏更導致版本不合）")
                                .size(13.0)
                                .strong()
                                .color(theme::ACCENT_EMERALD_SOFT),
                        );
                        ui.add_space(3.0);
                        ui.label(
                            RichText::new("• 已解鎖的項目永遠置頂顯示；要解除鎖定必須通過連續 3 次警告確認寫入 server_updater_keep.txt。\n• 管理員自行加入的非官方模組自動標記為「自訂模組」，同步時絕不覆蓋或刪除。")
                                .size(12.0)
                                .color(theme::TEXT_SECONDARY),
                        );
                    });

                ui.add_space(10.0);
                let cnt_locked = self.mod_lock_rows.iter().filter(|r| r.kind == ModLockKind::OfficialLocked).count();
                let cnt_unlocked = self.mod_lock_rows.iter().filter(|r| r.kind == ModLockKind::OfficialUnlocked || r.kind == ModLockKind::CustomKeepEntry).count();
                let cnt_custom = self.mod_lock_rows.iter().filter(|r| r.kind == ModLockKind::CustomMod).count();

                ui.horizontal(|ui| {
                    ui.label(RichText::new("搜尋：").size(12.5).color(theme::TEXT_SECONDARY));
                    ui.add(egui::TextEdit::singleline(&mut self.mod_lock_search).desired_width(185.0));
                    if ui
                        .add_enabled(!self.mod_lock_search.is_empty(), egui::Button::new("×").min_size(Vec2::new(26.0, 24.0)))
                        .on_hover_text("清除搜尋")
                        .clicked()
                    {
                        self.mod_lock_search.clear();
                    }
                    egui::ComboBox::from_id_salt("mod_lock_filter")
                        .selected_text(match self.mod_lock_filter {
                            1 => "官方鎖定",
                            2 => "已解鎖略過",
                            3 => "自訂模組",
                            _ => "全部項目",
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.mod_lock_filter, 0, "全部項目");
                            ui.selectable_value(&mut self.mod_lock_filter, 1, "官方鎖定");
                            ui.selectable_value(&mut self.mod_lock_filter, 2, "已解鎖略過");
                            ui.selectable_value(&mut self.mod_lock_filter, 3, "自訂模組");
                        });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("鎖定：{cnt_locked} ｜ 已解鎖：{cnt_unlocked} ｜ 自訂：{cnt_custom}"))
                                .size(12.0)
                                .color(theme::TEXT_SECONDARY),
                        );
                    });
                });

                ui.add_space(8.0);
                let q = self.mod_lock_search.trim().to_lowercase();
                let col_status_w = 114.0;
                let col_desc_w = 166.0;
                Frame::NONE
                    .fill(theme::BG_INSET)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_CARD))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        let inner_w = ui.available_width();
                        let col_path_w = (inner_w - col_status_w - col_desc_w - 28.0).max(200.0);
                        // Header row
                        ui.horizontal(|ui| {
                            ui.add_sized([col_status_w, 22.0], egui::Label::new(RichText::new("狀態").size(12.0).strong().color(theme::TEXT_MUTED)));
                            ui.add_sized([col_path_w, 22.0], egui::Label::new(RichText::new("檔案路徑").size(12.0).strong().color(theme::TEXT_MUTED)));
                            ui.add_sized([col_desc_w, 22.0], egui::Label::new(RichText::new("說明").size(12.0).strong().color(theme::TEXT_MUTED)));
                        });
                        ui.separator();
                        egui::ScrollArea::vertical()
                            .id_salt("mod_lock_scroll")
                            .auto_shrink([false, false])
                            .max_height(265.0)
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                let mut visible_idx = 0usize;
                                for row in &self.mod_lock_rows {
                                    if self.mod_lock_filter == 1 && row.kind != ModLockKind::OfficialLocked { continue; }
                                    if self.mod_lock_filter == 2 && row.kind != ModLockKind::OfficialUnlocked && row.kind != ModLockKind::CustomKeepEntry { continue; }
                                    if self.mod_lock_filter == 3 && row.kind != ModLockKind::CustomMod { continue; }
                                    if !q.is_empty()
                                        && !row.rel_path.to_lowercase().contains(&q)
                                        && !row.desc.to_lowercase().contains(&q)
                                    {
                                        continue;
                                    }
                                    let (badge, fg) = match row.kind {
                                        ModLockKind::OfficialLocked => ("官方鎖定", theme::ACCENT_EMERALD_SOFT),
                                        ModLockKind::OfficialUnlocked => ("已解鎖略過", theme::ACCENT_AMBER),
                                        ModLockKind::CustomKeepEntry => ("自訂略過", theme::ACCENT_AMBER),
                                        ModLockKind::CustomMod => ("自訂模組", theme::ACCENT_CYAN),
                                    };
                                    let selected = self.mod_lock_selected.as_deref() == Some(row.rel_path.as_str());
                                    let row_bg = if selected {
                                        Color32::from_rgba_unmultiplied(16, 185, 129, 46)
                                    } else if visible_idx % 2 == 1 {
                                        Color32::from_rgba_unmultiplied(255, 255, 255, 7)
                                    } else {
                                        Color32::TRANSPARENT
                                    };
                                    visible_idx += 1;

                                    let row_h = 26.0;
                                    let (rect, resp) = ui.allocate_exact_size(
                                        Vec2::new(ui.available_width(), row_h),
                                        egui::Sense::click(),
                                    );
                                    if resp.hovered() && !selected {
                                        ui.painter().rect_filled(rect, CornerRadius::same(5), Color32::from_rgba_unmultiplied(255, 255, 255, 14));
                                    } else if row_bg != Color32::TRANSPARENT {
                                        ui.painter().rect_filled(rect, CornerRadius::same(5), row_bg);
                                    }
                                    let row_ui_rect = rect.shrink2(Vec2::new(6.0, 2.0));
                                    ui.scope_builder(egui::UiBuilder::new().max_rect(row_ui_rect), |ui| {
                                        ui.horizontal(|ui| {
                                            ui.add_sized(
                                                [col_status_w, row_h - 4.0],
                                                egui::Label::new(RichText::new(badge).size(12.0).strong().color(fg)).selectable(false),
                                            );
                                            ui.add_sized(
                                                [col_path_w, row_h - 4.0],
                                                egui::Label::new(RichText::new(&row.rel_path).size(12.0).color(theme::TEXT_PRIMARY)).truncate().selectable(false),
                                            );
                                            ui.add_sized(
                                                [col_desc_w, row_h - 4.0],
                                                egui::Label::new(RichText::new(&row.desc).size(12.0).color(theme::TEXT_SECONDARY)).truncate().selectable(false),
                                            );
                                        });
                                    });
                                    let resp = resp.on_hover_text(format!("{}\n{}", row.rel_path, row.desc));
                                    if resp.clicked() {
                                        self.mod_lock_selected = Some(row.rel_path.clone());
                                    }
                                }
                            });
                    });

                ui.add_space(12.0);
                let sel_row = self
                    .mod_lock_selected
                    .as_deref()
                    .and_then(|s| self.mod_lock_rows.iter().find(|r| r.rel_path == s))
                    .cloned();
                let can_unlock = sel_row.as_ref().map(|r| r.kind == ModLockKind::OfficialLocked).unwrap_or(false);
                let can_relock = sel_row
                    .as_ref()
                    .map(|r| r.kind == ModLockKind::OfficialUnlocked || r.kind == ModLockKind::CustomKeepEntry)
                    .unwrap_or(false);

                ui.horizontal(|ui| {
                    let unlock_btn = egui::Button::new(RichText::new("解除官方鎖定（3次確認）").size(12.5).color(theme::ACCENT_AMBER).strong())
                        .fill(Color32::from_rgba_unmultiplied(245, 158, 11, 28))
                        .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(251, 191, 36, 120)))
                        .min_size(Vec2::new(0.0, 32.0));
                    if ui.add_enabled(can_unlock, unlock_btn).clicked() {
                        if let Some(r) = &sel_row {
                            start_unlock = Some(r.rel_path.clone());
                        }
                    }

                    let lock_btn = egui::Button::new(RichText::new("恢復官方鎖定").size(12.5).color(theme::ACCENT_EMERALD_SOFT).strong())
                        .fill(Color32::from_rgba_unmultiplied(16, 185, 129, 32))
                        .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(52, 211, 153, 120)))
                        .min_size(Vec2::new(0.0, 32.0));
                    if ui.add_enabled(can_relock, lock_btn).clicked() {
                        if let Some(r) = &sel_row {
                            let target_lower = r.rel_path.to_lowercase();
                            let leaf_lower = r.rel_path.rsplit('/').next().unwrap_or("").to_lowercase();
                            self.mod_lock_keep.retain(|k| {
                                let kl = k.to_lowercase();
                                kl != target_lower && kl != leaf_lower
                            });
                            if let Some(sd) = self.server_dir.clone() {
                                if let Err(e) = srv_prot::save_custom_keep_list(&sd, &self.mod_lock_keep) {
                                    let msg = format!("寫入 server_updater_keep.txt 失敗：{e}");
                                    self.push_log(msg.clone(), theme::ACCENT_RED, true);
                                    self.error_popup = Some(msg);
                                    self.mod_lock_keep = srv_prot::load_custom_keep_list(&sd);
                                } else {
                                    self.mod_lock_dirty = true;
                                }
                            }
                            self.reload_mod_lock_rows();
                        }
                    }

                    if theme::secondary_button(ui, !self.mod_lock_keep.is_empty(), "全部恢復官方鎖定", 12.5, Vec2::new(0.0, 32.0)).clicked() {
                        self.show_relock_all_confirm = true;
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if theme::secondary_button(ui, true, "關閉", 12.5, Vec2::new(72.0, 32.0)).clicked() {
                            close_clicked = true;
                        }
                    });
                });
            });

        if let Some(rel) = start_unlock {
            self.triple_unlock = Some(TripleUnlockState { rel_path: rel, step: 1 });
        }

        if !open || close_clicked {
            self.show_mod_lock = false;
            self.triple_unlock = None;
            if self.mod_lock_dirty {
                self.mod_lock_dirty = false;
                self.spawn_check(ctx.clone(), false);
            }
        }
    }

    fn draw_triple_unlock_modal(&mut self, ctx: &egui::Context) {
        let Some(state) = self.triple_unlock.clone() else {
            return;
        };
        let (title, body) = match state.step {
            1 => (
                "警告 (1/3)：解除官方模組鎖定",
                format!(
                    "【第 1 / 3 次警告】確定要解除此官方項目的鎖定嗎？\n\n目標：{}\n\n這是官方整合包使用的檔案。\n若取消同步或自行刪除，可能導致伺服器無法啟動、缺依賴崩潰或玩家連線版本不符！",
                    state.rel_path
                ),
            ),
            2 => (
                "警告 (2/3)：將寫入排除清單",
                format!(
                    "【第 2 / 3 次警告】請再次確認是否真的要略過此官方項目？\n\n目標：{}\n\n解鎖後會寫入 server_updater_keep.txt。\n未來執行更新器同步時，它將「不會覆蓋」、「不會更新」、也「不會補回」此檔案。",
                    state.rel_path
                ),
            ),
            _ => (
                "最終確認 (3/3)：確定解除鎖定？",
                format!(
                    "【第 3 / 3 次最終確認】最後一次確認！\n\n目標：{}\n\n若因此造成模組衝突、技能異常或玩家斷線，需自行透過本視窗「恢復官方鎖定」修復。\n確定立即解除鎖定嗎？",
                    state.rel_path
                ),
            ),
        };

        let mut action = 0u8; // 0=stay, 1=cancel, 2=proceed
        egui::Window::new(title)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_max_width(450.0);
                ui.label(RichText::new(body).size(13.0).color(theme::ACCENT_AMBER));
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    // Safe default button highlighted first!
                    if theme::primary_button(
                        ui,
                        true,
                        "取消（建議）",
                        12.5,
                        Vec2::new(112.0, 34.0),
                    )
                    .clicked()
                    {
                        action = 1;
                    }
                    ui.add_space(10.0);
                    let next_label = if state.step < 3 {
                        format!("繼續警告 ({}/3)", state.step + 1)
                    } else {
                        "確定解除鎖定".to_string()
                    };
                    let danger = egui::Button::new(
                        RichText::new(next_label)
                            .size(12.5)
                            .color(theme::ACCENT_RED),
                    )
                    .fill(Color32::from_rgba_unmultiplied(239, 68, 68, 28))
                    .stroke(Stroke::new(
                        1.0_f32,
                        Color32::from_rgba_unmultiplied(248, 113, 113, 120),
                    ))
                    .min_size(Vec2::new(118.0, 34.0));
                    if ui.add(danger).clicked() {
                        action = 2;
                    }
                });
            });

        match action {
            1 => self.triple_unlock = None,
            2 => {
                if state.step < 3 {
                    self.triple_unlock = Some(TripleUnlockState {
                        rel_path: state.rel_path,
                        step: state.step + 1,
                    });
                } else {
                    self.mod_lock_keep.insert(state.rel_path.clone());
                    if let Some(sd) = self.server_dir.clone() {
                        if let Err(e) = srv_prot::save_custom_keep_list(&sd, &self.mod_lock_keep) {
                            let msg = format!("寫入 server_updater_keep.txt 失敗：{e}");
                            self.push_log(msg.clone(), theme::ACCENT_RED, true);
                            self.error_popup = Some(msg);
                            self.mod_lock_keep = srv_prot::load_custom_keep_list(&sd);
                        } else {
                            self.mod_lock_dirty = true;
                        }
                    }
                    self.triple_unlock = None;
                    self.reload_mod_lock_rows();
                }
            }
            _ => {}
        }
    }
}

impl eframe::App for ServerUpdaterApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.process_messages(ctx);
        self.orbit.handle_keys(ctx);

        if ctx.input(|i| i.viewport().close_requested()) && self.is_busy && !self.allow_real_exit {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.info_popup = Some((
                "正在執行中".to_string(),
                "目前正在同步伺服器、還原備份或檢查更新，請等待完成後再關閉視窗。".to_string(),
            ));
        }

        // Close topmost modal on Escape
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.error_popup.is_some() {
                self.error_popup = None;
            } else if self.info_popup.is_some() {
                self.info_popup = None;
            } else if self.triple_unlock.is_some() {
                self.triple_unlock = None;
            } else if self.show_relock_all_confirm {
                self.show_relock_all_confirm = false;
            } else if self.show_rollback_confirm {
                self.show_rollback_confirm = false;
            } else if self.show_self_update_modal {
                self.show_self_update_modal = false;
            } else if self.show_mod_lock {
                self.show_mod_lock = false;
                if self.mod_lock_dirty {
                    self.mod_lock_dirty = false;
                    self.spawn_check(ctx.clone(), false);
                }
            }
        }

        // Drag-and-drop server folder selection
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if !self.is_busy && !self.show_mod_lock {
            if let Some(first_path) = dropped.first() {
                let target = if first_path.is_dir() {
                    first_path.as_path()
                } else {
                    first_path.parent().unwrap_or(first_path.as_path())
                };
                self.select_server_dir(target, ctx.clone());
            }
        }
        let is_hovering_file = ctx.input(|i| !i.raw.hovered_files.is_empty());

        // Hero Banner (exact native cover height 176px, zero distortion)
        egui::TopBottomPanel::top("hero")
            .frame(Frame::NONE.fill(theme::BG_MAIN))
            .show_separator_line(false)
            .exact_height((ctx.viewport_rect().height() - 500.0).clamp(150.0, 176.0))
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                ui.painter().rect_filled(rect, 0.0, theme::BG_MAIN);
                let (art_left, art_w) = if let Some(ref tex) = self.cover {
                    let tex_size = tex.size_vec2();
                    let tex_aspect = if tex_size.y > 0.0 {
                        tex_size.x / tex_size.y
                    } else {
                        760.0 / 176.0
                    };
                    let img_w = rect.height() * tex_aspect;
                    let (draw_rect, uv_rect) = if img_w <= rect.width() {
                        (
                            egui::Rect::from_min_max(
                                egui::pos2(rect.right() - img_w, rect.top()),
                                rect.max,
                            ),
                            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        )
                    } else {
                        let visible_u = (rect.width() / img_w).clamp(0.0, 1.0);
                        (
                            rect,
                            egui::Rect::from_min_max(
                                egui::pos2(1.0 - visible_u, 0.0),
                                egui::pos2(1.0, 1.0),
                            ),
                        )
                    };
                    ui.painter().image(tex.id(), draw_rect, uv_rect, Color32::WHITE);
                    (draw_rect.left(), img_w)
                } else {
                    (rect.left(), rect.width())
                };

                // Smooth mesh gradient over left side of hero + edge vignettes + hairline.
                theme::paint_hero_gradient(ui.painter(), rect, art_left, art_w);

                let content_rect = egui::Rect::from_min_max(
                    egui::pos2(rect.left() + 26.0, rect.top() + (rect.height() - 132.0) * 0.5),
                    egui::pos2((rect.right() - 56.0).max(rect.left() + 180.0), rect.bottom() - 6.0),
                );
                ui.scope_builder(egui::UiBuilder::new().max_rect(content_rect), |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.horizontal(|ui| {
                        Frame::NONE
                            .fill(Color32::from_rgba_unmultiplied(16, 185, 129, 52))
                            .stroke(Stroke::new(
                                1.0_f32,
                                Color32::from_rgba_unmultiplied(110, 231, 183, 95),
                            ))
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::symmetric(10, 4))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new("COBBLEMON · SERVER")
                                        .size(10.5)
                                        .strong()
                                        .color(Color32::from_rgb(209, 250, 229)),
                                );
                            });
                    });
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new("方可夢伺服器更新器")
                            .size(30.0)
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                    );
                    ui.add_space(5.0);
                    ui.label(
                        RichText::new("同步伺服器檔案，保留世界、權限名單與自加模組")
                            .size(13.5)
                            .color(Color32::from_rgb(202, 226, 220)),
                    );
                    ui.add_space(16.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        Frame::NONE
                            .fill(Color32::from_rgba_unmultiplied(11, 14, 17, 178))
                            .stroke(Stroke::new(
                                1.0_f32,
                                Color32::from_rgba_unmultiplied(52, 211, 153, 128),
                            ))
                            .corner_radius(CornerRadius::same(12))
                            .inner_margin(Margin::symmetric(11, 5))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    theme::paint_status_dot(ui, theme::ACCENT_EMERALD);
                                    ui.label(
                                        RichText::new(format!("最新 {}", self.hero_badge))
                                            .size(12.0)
                                            .strong()
                                            .color(theme::ACCENT_EMERALD_SOFT),
                                    );
                                });
                            });
                        let has_upd = self
                            .latest_self_update
                            .as_ref()
                            .map(|u| u.has_update)
                            .unwrap_or(false);
                        let (bg, border, txt, fg) = if has_upd {
                            (
                                Color32::from_rgba_unmultiplied(16, 185, 129, 68),
                                theme::ACCENT_EMERALD_SOFT,
                                "更新器有新版 · 點此更新".to_string(),
                                Color32::from_rgb(209, 250, 229),
                            )
                        } else {
                            (
                                Color32::from_rgba_unmultiplied(255, 255, 255, 16),
                                Color32::from_rgba_unmultiplied(255, 255, 255, 42),
                                format!("更新器 v{APP_VERSION} · 檢查"),
                                theme::TEXT_PRIMARY,
                            )
                        };
                        let btn = egui::Button::new(RichText::new(txt).size(12.0).color(fg))
                            .fill(bg)
                            .stroke(Stroke::new(1.0_f32, border))
                            .corner_radius(CornerRadius::same(12))
                            .min_size(Vec2::new(0.0, 26.0));
                        if ui.add_enabled(!self.is_busy, btn).clicked() {
                            if has_upd {
                                self.show_self_update_modal = true;
                            } else {
                                self.spawn_check(ctx.clone(), true);
                            }
                        }
                    });
                });

                // Orbit replay icon button rendered last so it stays crisp and clickable on top right.
                self.orbit.replay_button(ui, rect, !self.is_busy);
            });

        // Footer (auto-height & wrapping so protection notice never clips at min width)
        egui::TopBottomPanel::bottom("footer")
            .frame(Frame::NONE.fill(theme::BG_MAIN).inner_margin(Margin::symmetric(22, 8)))
            .show_separator_line(false)
            .show(ctx, |ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(
                            "硬性保護：server.properties · world/ · 權限名單 · FTB 設定 · 既有 config/ · showdown/ · 自加模組（不自動開服）",
                        )
                        .size(11.5)
                        .color(theme::TEXT_MUTED),
                    )
                    .wrap(),
                );
            });

        // Action Bar (pinned above footer so primary actions never clip at any window height)
        egui::TopBottomPanel::bottom("actions")
            .frame(
                Frame::NONE
                    .fill(theme::BG_MAIN)
                    .inner_margin(Margin::symmetric(22, 12)),
            )
            .show_separator_line(false)
            .show(ctx, |ui| {
                let top_rect = ui.max_rect();
                ui.painter().line_segment(
                    [
                        egui::pos2(top_rect.left() - 22.0, top_rect.top() - 11.5),
                        egui::pos2(top_rect.right() + 22.0, top_rect.top() - 11.5),
                    ],
                    Stroke::new(1.0_f32, theme::BORDER_SUBTLE),
                );
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), 40.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let can_sync = !self.is_busy
                            && (self.current_plan.is_some() || self.preview_out.is_some());
                        if theme::primary_button(
                            ui,
                            can_sync,
                            "開始同步伺服器",
                            13.5,
                            Vec2::new(146.0, 40.0),
                        )
                        .clicked()
                        {
                            self.spawn_sync(ctx.clone());
                        }

                        if theme::secondary_button(
                            ui,
                            !self.is_busy && self.server_dir.is_some(),
                            "模組鎖定管理",
                            12.5,
                            Vec2::new(110.0, 40.0),
                        )
                        .clicked()
                        {
                            self.open_mod_lock_modal();
                        }

                        if theme::secondary_button(
                            ui,
                            !self.is_busy && self.server_dir.is_some(),
                            "還原上次備份",
                            12.5,
                            Vec2::new(110.0, 40.0),
                        )
                        .clicked()
                        {
                            self.show_rollback_confirm = true;
                        }

                        if theme::secondary_button(
                            ui,
                            self.server_dir.is_some(),
                            "檢視開服日誌",
                            12.5,
                            Vec2::new(110.0, 40.0),
                        )
                        .clicked()
                        {
                            if let Some(ref sd) = self.server_dir {
                                let log_p = sd.join("logs").join("latest.log");
                                if log_p.is_file() {
                                    #[cfg(windows)]
                                    let _ = std::process::Command::new("notepad.exe")
                                        .arg(&log_p)
                                        .spawn();
                                    #[cfg(not(windows))]
                                    let _ = std::process::Command::new("xdg-open")
                                        .arg(&log_p)
                                        .spawn();
                                } else {
                                    self.info_popup = Some((
                                        "找不到日誌".to_string(),
                                        format!("找不到 {}", log_p.display()),
                                    ));
                                }
                            }
                        }

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add_enabled(
                                    !self.is_busy,
                                    egui::Checkbox::new(
                                        &mut self.settings.protect_existing_configs,
                                        RichText::new("保護既有設定 (config/)")
                                            .size(12.5)
                                            .color(theme::TEXT_SECONDARY),
                                    ),
                                )
                                .changed()
                            {
                                let _ = save_server_settings(&self.settings_path, &self.settings);
                                self.spawn_check(ctx.clone(), false);
                            }
                        });
                    },
                );
            });

        // Main Content (scrolls gracefully if window is shrunk below comfortable height)
        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(theme::BG_MAIN).inner_margin(Margin::symmetric(22, 16)))
            .show(ctx, |ui| {
                let viewport_w = ui.available_width();
                egui::ScrollArea::vertical()
                    .id_salt("server_central_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_width(viewport_w);
                        ui.spacing_mut().item_spacing.y = 0.0;

                        // Version & directory card
                        theme::card_frame().show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = 0.0;

                            ui.horizontal(|ui| {
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    Frame::NONE
                                        .fill(self.pill_bg)
                                        .stroke(Stroke::new(1.0_f32, self.pill_border))
                                        .corner_radius(CornerRadius::same(12))
                                        .inner_margin(Margin::symmetric(12, 4))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new(&self.pill_text)
                                                    .size(12.0)
                                                    .strong()
                                                    .color(self.pill_fg),
                                            );
                                        });
                                    let left_w = (ui.available_width() - 12.0).max(120.0);
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(left_w, 26.0),
                                        Layout::left_to_right(Align::Center).with_main_wrap(true),
                                        |ui| {
                                            ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                                            theme::paint_status_dot(ui, self.local_dot);
                                            ui.label(
                                                RichText::new(&self.local_ver_text)
                                                    .size(13.5)
                                                    .strong()
                                                    .color(theme::TEXT_PRIMARY),
                                            );
                                            ui.add_space(14.0);
                                            theme::paint_status_dot(ui, self.remote_dot);
                                            ui.label(
                                                RichText::new(&self.remote_ver_text)
                                                    .size(13.5)
                                                    .strong()
                                                    .color(theme::TEXT_PRIMARY),
                                            );
                                        },
                                    );
                                });
                            });

                            ui.add_space(12.0);

                            let full_path = self
                                .server_dir
                                .as_ref()
                                .map(|d| d.to_string_lossy().to_string());
                            ui.allocate_ui_with_layout(
                                Vec2::new(ui.available_width(), 34.0),
                                Layout::right_to_left(Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    if theme::secondary_button(
                                        ui,
                                        !self.is_busy,
                                        "重新檢查",
                                        12.5,
                                        Vec2::new(84.0, 34.0),
                                    )
                                    .clicked()
                                    {
                                        self.spawn_check(ctx.clone(), true);
                                    }
                                    if theme::secondary_button(
                                        ui,
                                        self.server_dir.is_some(),
                                        "開啟資料夾",
                                        12.5,
                                        Vec2::new(96.0, 34.0),
                                    )
                                    .clicked()
                                    {
                                        if let Some(ref sd) = self.server_dir {
                                            Self::open_folder_in_explorer(sd);
                                        }
                                    }
                                    if theme::secondary_button(
                                        ui,
                                        !self.is_busy,
                                        "選擇伺服器資料夾",
                                        12.5,
                                        Vec2::new(130.0, 34.0),
                                    )
                                    .clicked()
                                    {
                                        if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                                            self.select_server_dir(&folder, ctx.clone());
                                        }
                                    }
                                    let path_w = ui.available_width().max(120.0);
                                    let dir_str = full_path.clone().unwrap_or_else(|| {
                                        "尚未選擇伺服器根目錄（可拖曳至此或點右側選擇）".to_string()
                                    });
                                    let dir_color = if full_path.is_some() {
                                        theme::TEXT_SECONDARY
                                    } else {
                                        theme::TEXT_MUTED
                                    };
                                    let frame_resp = Frame::NONE
                                        .fill(theme::BG_INSET)
                                        .stroke(Stroke::new(1.0_f32, theme::BORDER_CONTROL))
                                        .corner_radius(CornerRadius::same(8))
                                        .inner_margin(Margin::symmetric(12, 0))
                                        .show(ui, |ui| {
                                            ui.allocate_ui_with_layout(
                                                Vec2::new((path_w - 26.0).max(80.0), 34.0),
                                                Layout::left_to_right(Align::Center),
                                                |ui| {
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(&dir_str)
                                                                .size(12.5)
                                                                .color(dir_color),
                                                        )
                                                        .truncate()
                                                        .selectable(false),
                                                    );
                                                },
                                            );
                                        });
                                    if let Some(fp) = full_path {
                                        ui.interact(
                                            frame_resp.response.rect,
                                            ui.make_persistent_id("server_dir_path_hover"),
                                            egui::Sense::hover(),
                                        )
                                        .on_hover_text(fp);
                                    }
                                },
                            );
                        });

                        ui.add_space(16.0);

                        // Progress / live warning section
                        let warn_running = self.server_running;
                        let status_color = if warn_running {
                            theme::ACCENT_RED
                        } else {
                            theme::TEXT_PRIMARY
                        };
                        ui.horizontal(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                                if !self.speed_text.is_empty() {
                                    ui.label(
                                        RichText::new(&self.speed_text)
                                            .size(13.0)
                                            .strong()
                                            .color(theme::ACCENT_EMERALD_SOFT),
                                    );
                                    ui.add_space(12.0);
                                }
                                let status_w = ui.available_width().max(120.0);
                                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                                    ui.set_width(status_w);
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&self.status_text)
                                                .size(13.0)
                                                .color(status_color),
                                        )
                                        .wrap(),
                                    );
                                });
                            });
                        });
                        ui.add_space(8.0);
                        let frac = self.progress_permille as f32 / 1000.0;
                        let (bar_rect, _) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 8.0),
                            egui::Sense::hover(),
                        );
                        theme::paint_progress_bar(ui.painter(), bar_rect, frac, warn_running, self.is_busy);

                        ui.add_space(16.0);

                        // Log & diff card grows seamlessly with window height (no empty slab).
                        let log_card_h = (ui.available_height() - 2.0).max(168.0);
                        let log_header_h = 26.0;
                        let log_card_pad = 14.0;
                        let log_inner_pad = 10.0;
                        let scroll_h = (log_card_h
                            - log_card_pad * 2.0
                            - log_header_h
                            - 8.0
                            - log_inner_pad * 2.0)
                            .max(72.0);

                        Frame::NONE
                            .fill(theme::BG_CARD)
                            .stroke(Stroke::new(1.0_f32, theme::BORDER_CARD))
                            .corner_radius(CornerRadius::same(12))
                            .inner_margin(Margin::same(14))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.spacing_mut().item_spacing.y = 0.0;

                                ui.allocate_ui_with_layout(
                                    Vec2::new(ui.available_width(), log_header_h),
                                    Layout::left_to_right(Align::Center),
                                    |ui| {
                                        ui.label(
                                            RichText::new("伺服器差異清單與同步紀錄")
                                                .size(13.5)
                                                .strong()
                                                .color(theme::TEXT_PRIMARY),
                                        );
                                        ui.add_space(8.0);
                                        ui.label(
                                            RichText::new("同步完請至 GSM 面板開服")
                                                .size(12.0)
                                                .color(theme::TEXT_MUTED),
                                        );
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            ui.label(
                                                RichText::new(format!("{} 筆紀錄", self.logs.len()))
                                                    .size(11.5)
                                                    .color(theme::TEXT_MUTED),
                                            );
                                        });
                                    },
                                );

                                ui.add_space(8.0);

                                theme::inset_frame().show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    egui::ScrollArea::vertical()
                                        .id_salt("server_log_scroll")
                                        .auto_shrink([false, false])
                                        .stick_to_bottom(true)
                                        .min_scrolled_height(scroll_h)
                                        .max_height(scroll_h)
                                        .show(ui, |ui| {
                                            ui.set_min_width(ui.available_width());
                                            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                                            for entry in &self.logs {
                                                ui.horizontal_wrapped(|ui| {
                                                    ui.label(
                                                        RichText::new(format!("[{}]", entry.time))
                                                            .size(12.0)
                                                            .color(theme::TEXT_MUTED),
                                                    );
                                                    let mut rt = RichText::new(&entry.text)
                                                        .size(13.0)
                                                        .color(entry.color);
                                                    if entry.bold {
                                                        rt = rt.strong();
                                                    }
                                                    ui.label(rt);
                                                });
                                            }
                                        });
                                });
                            });
                    });
            });

        self.draw_mod_lock_modal(ctx);
        self.draw_triple_unlock_modal(ctx);

        if self.show_self_update_modal {
            let latest_ver = self.latest_self_update.as_ref().map(|u| u.latest_version.clone()).unwrap_or_default();
            let sz_txt = self.latest_self_update.as_ref().map(|u| format_bytes(u.expected_size)).unwrap_or_default();
            egui::Window::new("更新方可夢伺服器更新器")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_min_width(380.0);
                    ui.label(RichText::new(format!("目前版本：v{APP_VERSION}  ->  新版：v{latest_ver}（{sz_txt}）")).size(13.0));
                    ui.add_space(6.0);
                    ui.label(RichText::new("先驗證 PE 標頭與 SHA-256，備份後安全替換並重啟。").size(12.5).color(theme::TEXT_SECONDARY));
                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        if theme::primary_button(ui, true, "立即更新", 13.0, Vec2::new(104.0, 34.0)).clicked() {
                            self.show_self_update_modal = false;
                            self.spawn_self_update(ctx.clone());
                        }
                        if theme::secondary_button(ui, true, "取消", 12.5, Vec2::new(72.0, 34.0)).clicked() {
                            self.show_self_update_modal = false;
                        }
                    });
                });
        }

        if self.show_rollback_confirm {
            egui::Window::new("確認還原備份")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_max_width(420.0);
                    ui.label(RichText::new("確定要將伺服器還原回上次同步前的備份狀態嗎？").size(13.5));
                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        if theme::secondary_button(ui, true, "取消", 12.5, Vec2::new(82.0, 34.0)).clicked() {
                            self.show_rollback_confirm = false;
                        }
                        let confirm = egui::Button::new(
                            RichText::new("確定還原")
                                .size(12.5)
                                .strong()
                                .color(theme::ACCENT_AMBER),
                        )
                        .fill(Color32::from_rgba_unmultiplied(245, 158, 11, 34))
                        .stroke(Stroke::new(
                            1.0_f32,
                            Color32::from_rgba_unmultiplied(251, 191, 36, 130),
                        ))
                        .min_size(Vec2::new(96.0, 34.0));
                        if ui.add(confirm).clicked() {
                            self.show_rollback_confirm = false;
                            self.spawn_rollback(ctx.clone());
                        }
                    });
                });
        }

        if let Some(err) = self.error_popup.clone() {
            egui::Window::new("錯誤")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_max_width(440.0);
                    ui.label(RichText::new(&err).size(13.0).color(theme::ACCENT_RED));
                    ui.add_space(12.0);
                    if theme::secondary_button(ui, true, "確定", 12.5, Vec2::new(80.0, 32.0)).clicked() {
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
                    ui.set_max_width(440.0);
                    ui.label(RichText::new(&body).size(13.0));
                    ui.add_space(12.0);
                    if theme::primary_button(ui, true, "確定", 12.5, Vec2::new(80.0, 32.0)).clicked() {
                        self.info_popup = None;
                    }
                });
        }

        if self.show_relock_all_confirm {
            let cnt = self.mod_lock_keep.len();
            egui::Window::new("確認全部恢復官方鎖定")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_max_width(430.0);
                    ui.label(
                        RichText::new(format!(
                            "確定要清空 server_updater_keep.txt 內的 {cnt} 筆自訂保留／解鎖項目，並將所有官方項目恢復鎖定嗎？"
                        ))
                        .size(13.0),
                    );
                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        if theme::primary_button(ui, true, "取消", 12.5, Vec2::new(82.0, 34.0)).clicked() {
                            self.show_relock_all_confirm = false;
                        }
                        let confirm = egui::Button::new(
                            RichText::new("確定全部恢復鎖定")
                                .size(12.5)
                                .strong()
                                .color(theme::ACCENT_AMBER),
                        )
                        .fill(Color32::from_rgba_unmultiplied(245, 158, 11, 34))
                        .stroke(Stroke::new(
                            1.0_f32,
                            Color32::from_rgba_unmultiplied(251, 191, 36, 130),
                        ))
                        .min_size(Vec2::new(136.0, 34.0));
                        if ui.add(confirm).clicked() {
                            self.show_relock_all_confirm = false;
                            self.mod_lock_keep.clear();
                            if let Some(sd) = self.server_dir.clone() {
                                if let Err(e) = srv_prot::save_custom_keep_list(&sd, &self.mod_lock_keep) {
                                    let msg = format!("寫入 server_updater_keep.txt 失敗：{e}");
                                    self.push_log(msg.clone(), theme::ACCENT_RED, true);
                                    self.error_popup = Some(msg);
                                    self.mod_lock_keep = srv_prot::load_custom_keep_list(&sd);
                                } else {
                                    self.mod_lock_dirty = true;
                                }
                            }
                            self.reload_mod_lock_rows();
                        }
                    });
                });
        }

        if is_hovering_file && !self.is_busy && !self.show_mod_lock {
            let screen = ctx.content_rect();
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("srv_drop_overlay"),
            ));
            painter.rect_filled(
                screen,
                0.0,
                Color32::from_rgba_unmultiplied(10, 36, 32, 210),
            );
            painter.rect_stroke(
                screen.shrink(16.0),
                CornerRadius::same(14),
                Stroke::new(2.0_f32, theme::ACCENT_EMERALD_SOFT),
                egui::StrokeKind::Inside,
            );
            painter.text(
                screen.center(),
                egui::Align2::CENTER_CENTER,
                "放開即可指定伺服器資料夾",
                egui::FontId::proportional(24.0),
                Color32::WHITE,
            );
        }

        // Startup version checks set is_busy before the first paint.
        // Keep them running and yield immediately to dialogs or drops.
        let cancel_orbit = self.show_mod_lock
            || self.triple_unlock.is_some()
            || self.show_self_update_modal
            || self.show_rollback_confirm
            || self.show_relock_all_confirm
            || self.error_popup.is_some()
            || self.info_popup.is_some()
            || !dropped.is_empty()
            || is_hovering_file;
        self.orbit.paint(ctx, cancel_orbit);

        self.handle_screenshot(ctx);
    }
}

fn run_self_test_manifest() -> Result<()> {
    let raw = fetch_manifest_json(USER_AGENT, 25)?;
    let manifest: Manifest = serde_json::from_str(&raw)?;
    println!(
        "Manifest tag={} base={} serverManagedMods={}",
        manifest.tag,
        manifest.base_tag,
        manifest.server_managed_mods.len()
    );
    if let Some(ref su) = manifest.server_updater_exe {
        let (ok, info) = head_check(&su.url, USER_AGENT);
        println!("serverUpdaterExe v{}: {info}", su.version);
        if !ok {
            bail!("serverUpdaterExe HEAD check failed: {info}");
        }
    }
    println!("SELF_TEST_MANIFEST PASS");
    Ok(())
}

fn run_self_test_selfupdate() -> Result<()> {
    let mut pass = 0usize;
    assert_eq!(compare_semver("2.0.0", "1.3.0"), std::cmp::Ordering::Greater);
    pass += 1;
    let tmp = std::env::temp_dir().join(format!("cobblemon_srv_selftest_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp)?;
    let self_exe = std::env::current_exe()?;
    let target = tmp.join("srv_target.exe");
    std::fs::copy(&self_exe, &target)?;
    let sha = compute_sha256(&target)?;
    let sz = std::fs::metadata(&target)?.len();
    validate_executable_file(&target, sz, &sha)?;
    pass += 1;
    let info = UpdaterExeInfo {
        version: "9.9.9".into(),
        url: "https://example.com/srv.exe".into(),
        sha256: sha.clone(),
        size: sz,
    };
    assert!(check_self_update(Some(&info), &target, APP_VERSION).has_update);
    pass += 1;

    let marker = tmp.join("srv_marker.txt");
    let log_name = format!("cobblemon-srv-selftest-{}.log", std::process::id());
    let opts = SelfUpdateScriptOptions {
        pid: 0,
        target_exe: target.clone(),
        downloaded_exe: self_exe,
        expected_sha256: sha,
        relaunch_exe: target.clone(),
        relaunch_args: format!("--self-update-verify-marker \"{}\"", marker.display()),
        work_dir: tmp.join("work"),
        log_file_name: log_name.clone(),
        mutex_prefix: "CobblemonSrvSelfTest".to_string(),
        max_wait_iterations: 4,
        max_backup_retries: 5,
        max_copy_retries: 5,
        skip_alive_check: true,
        skip_relaunch_on_failure: true,
        keep_work_dir_on_exit: false,
    };
    let via = spawn_and_verify_helper(&opts, 5000)?;
    pass += 1;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(12);
    while std::time::Instant::now() < deadline && !marker.exists() {
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    let body = std::fs::read_to_string(&marker)?;
    if !body.contains(&format!("RELAUNCH_OK:{APP_VERSION}")) {
        bail!("marker mismatch: {body}");
    }
    pass += 1;
    std::thread::sleep(std::time::Duration::from_millis(500));
    let _ = std::fs::remove_file(get_log_file_path(&log_name));
    for _ in 0..5 {
        if !tmp.exists() || std::fs::remove_dir_all(&tmp).is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    println!("SELF_TEST_SELFUPDATE PASS ({pass}/{pass}, via={via})");
    Ok(())
}

fn run_self_test_server_sync() -> Result<()> {
    let mut pass = 0usize;
    let tmp = std::env::temp_dir().join(format!("cobblemon_srv_sync_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let srv = tmp.join("srv");
    let src = tmp.join("src");
    std::fs::create_dir_all(srv.join("mods"))?;
    std::fs::create_dir_all(srv.join("config"))?;
    std::fs::create_dir_all(src.join("mods"))?;
    std::fs::write(srv.join("server.properties"), "level-name=custom_world\n")?;
    assert_eq!(srv_prot::get_world_dir_name(&srv), "custom_world");
    pass += 1;
    assert!(srv_prot::is_hard_protected("custom_world/level.dat", "custom_world"));
    pass += 1;
    assert!(srv_prot::is_runtime_auto_managed("showdown/moves.js"));
    pass += 1;

    std::fs::write(srv.join("mods/a.jar"), b"OLD")?;
    std::fs::write(srv.join("mods/unlocked.jar"), b"KEEP_OLD")?;
    std::fs::write(srv.join("mods/custom.jar"), b"ADMIN")?;
    std::fs::write(src.join("mods/a.jar"), b"NEW")?;
    std::fs::write(src.join("mods/unlocked.jar"), b"PATCH_NEW")?;

    let mut keep = HashSet::new();
    keep.insert("mods/unlocked.jar".to_string());
    srv_prot::save_custom_keep_list(&srv, &keep)?;
    let loaded_keep = srv_prot::load_custom_keep_list(&srv);
    assert!(srv_prot::is_custom_kept("mods/unlocked.jar", &loaded_keep));
    pass += 1;

    let m = Manifest {
        server_managed_mods: vec!["a.jar".into(), "unlocked.jar".into()],
        managed_mods: vec!["a.jar".into(), "unlocked.jar".into(), "absent_client.jar".into()],
        ..Default::default()
    };
    let rows = build_mod_lock_rows(&srv, Some(&m), None, &loaded_keep);
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].kind, ModLockKind::OfficialUnlocked);
    assert_eq!(rows[1].kind, ModLockKind::OfficialLocked);
    assert_eq!(rows[2].kind, ModLockKind::CustomMod);
    pass += 1;

    let patch_zip = tmp.join("p.zip");
    build_patch_zip(&src, &["mods/a.jar".into(), "mods/unlocked.jar".into()], &patch_zip)?;
    let diff = DiffSummary {
        patches: vec![DiffPatchMeta {
            file_name: "p.zip".into(),
            sha256: compute_sha256(&patch_zip)?,
            size: 100,
            ..Default::default()
        }],
        server_actions: ServerActions {
            apply_from_patch: vec![
                SyncActionItem { source_patch: "p.zip".into(), path: "mods/a.jar".into(), sha256: compute_sha256(&src.join("mods/a.jar"))?, ..Default::default() },
                SyncActionItem { source_patch: "p.zip".into(), path: "mods/unlocked.jar".into(), sha256: compute_sha256(&src.join("mods/unlocked.jar"))?, ..Default::default() },
            ],
            ..Default::default()
        },
        ..Default::default()
    };
    let plan = build_sync_plan_from_diffs("v1", "v2", "v2", &[diff], vec![], &srv, true)?;
    assert_eq!(plan.needed_apply.len(), 1);
    assert_eq!(plan.protected_skipped.len(), 1);
    pass += 1;

    let mut local_zips = HashMap::new();
    local_zips.insert("p.zip".to_string(), patch_zip);
    let bk = apply_sync_plan_with_local_zips(&plan, &srv, &local_zips, &mut |_, _, _| {}, &mut |_| {})?;
    assert_eq!(std::fs::read(srv.join("mods/a.jar"))?, b"NEW");
    assert_eq!(std::fs::read(srv.join("mods/unlocked.jar"))?, b"KEEP_OLD");
    pass += 1;

    let (restored, _) = rollback_from_backup(&srv, &bk)?;
    assert_eq!(restored, 1);
    assert_eq!(std::fs::read(srv.join("mods/a.jar"))?, b"OLD");
    pass += 1;

    let _ = std::fs::remove_dir_all(&tmp);
    println!("SELF_TEST_SERVER_SYNC PASS ({pass}/{pass})");
    Ok(())
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let mut updated_from: Option<String> = None;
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
            "--self-update-verify-marker" if i + 1 < args.len() => {
                let p = PathBuf::from(&args[i + 1]);
                if let Some(parent) = p.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let ok = std::fs::write(&p, format!("RELAUNCH_OK:{APP_VERSION}")).is_ok();
                std::process::exit(if ok { 0 } else { 1 });
            }
            "--self-test-manifest" => {
                if let Err(e) = run_self_test_manifest() {
                    eprintln!("FAIL: {e}");
                    std::process::exit(1);
                }
                return Ok(());
            }
            "--self-test-selfupdate" => {
                if let Err(e) = run_self_test_selfupdate() {
                    eprintln!("FAIL: {e}");
                    std::process::exit(1);
                }
                return Ok(());
            }
            "--self-test-server-sync" => {
                if let Err(e) = run_self_test_server_sync() {
                    eprintln!("FAIL: {e}");
                    std::process::exit(1);
                }
                return Ok(());
            }
            "--updated-from" if i + 1 < args.len() => {
                updated_from = Some(args[i + 1].clone());
                i += 1;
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
        .with_title("方可夢伺服器更新器")
        .with_inner_size([900.0, 730.0])
        .with_min_inner_size([800.0, 650.0])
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
        "方可夢伺服器更新器",
        options,
        Box::new(move |cc| Ok(Box::new(ServerUpdaterApp::new(cc, updated_from, preview_out)))),
    ) {
        let log_path = std::env::temp_dir().join("cobblemon-server-updater-startup-error.log");
        let msg = format!(
            "方可夢伺服器更新器 v{APP_VERSION} 啟動失敗：\n{e}\n\n提示：若為顯示卡驅動或遠端桌面相容問題，請改用指令列加上 --software 參數啟動。"
        );
        let _ = std::fs::write(&log_path, &msg);
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("方可夢伺服器更新器 — 啟動失敗")
            .set_description(format!("{msg}\n\n錯誤紀錄：{}\n", log_path.display()))
            .show();
        return Err(e);
    }
    Ok(())
}
