#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[path = "../../orbit.rs"]
mod orbit;
mod theme;
mod tray;

use anyhow::{bail, Result};
use chrono::Local;
use cobblemon_core::hash::compute_sha256;
use cobblemon_core::net::{fetch_manifest_json, head_check};
use cobblemon_core::patch_chain::{chain_has_client_changes, find_patch_chain_with_fallback};
use cobblemon_core::path_safety::format_bytes;
use cobblemon_core::protection::personal;
use cobblemon_core::schema::{ClientUserSettings, Manifest, SelfUpdateCheckResult, UpdaterExeInfo};
use cobblemon_core::self_update::{
    check_self_update, cleanup_stale_artifacts, compare_semver, download_and_verify_self_update,
    get_log_file_path, get_updates_root_dir, is_directory_writable, reset_log,
    spawn_and_verify_helper, validate_executable_file, SelfUpdateScriptOptions,
};
use cobblemon_core::sync_client::{
    apply_client_patch_chain, default_client_settings_path, find_pcl_exe, is_version_running,
    load_client_settings, load_updater_state, prune_previously_managed_obsolete_mods,
    resolve_version_dir, save_client_settings, save_updater_state,
};
use eframe::egui::{self, Align, Color32, CornerRadius, Frame, Layout, Margin, RichText, Stroke, Vec2};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tray::{TrayEvent, TrayHandle};

const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const USER_AGENT: &str = concat!("CobblemonPatchUpdater/", env!("CARGO_PKG_VERSION"));
const LOG_FILE_NAME: &str = "cobblemon-self-update.log";
const COVER_JPG: &[u8] = include_bytes!("../../../assets/mewtwo_cover.jpg");
const ICON_ICO: &[u8] = include_bytes!("../../../assets/mewtwo_icon.ico");

#[derive(Clone)]
struct LogLine {
    time: String,
    text: String,
    color: Color32,
    bold: bool,
}

struct BgMonitorState {
    enabled: AtomicBool,
    interval_mins: AtomicU32,
    busy: AtomicBool,
    stop: AtomicBool,
    check_now: Arc<AtomicBool>,
    startup_check_pending: AtomicBool,
    settings_path: PathBuf,
    version_dir: Mutex<Option<PathBuf>>,
    last_notified_tag: Mutex<String>,
}

fn summarize_release_notes_snippet(raw: &str, max_lines: usize) -> String {
    let mut lines: Vec<String> = Vec::new();
    for line in raw.lines() {
        let t = line.trim();
        if t.is_empty() || t == "---" {
            continue;
        }
        lines.push(t.to_string());
        if lines.len() >= max_lines {
            break;
        }
    }
    lines.join("\n")
}

/// Evaluates whether a manifest/self-update pair warrants notifying the player.
/// Pure server-only (0 MB) releases intentionally return `None`.
fn evaluate_player_update_notification(
    manifest: &Manifest,
    self_update: &SelfUpdateCheckResult,
    version_dir: Option<&std::path::Path>,
) -> Option<(String, String, String)> {
    if let Some(ver_dir) = version_dir {
        let local_tag = load_updater_state(ver_dir).installed_tag;
        if !local_tag.eq_ignore_ascii_case(&manifest.tag) {
            let from_tag = if local_tag.is_empty() {
                manifest.base_tag.as_str()
            } else {
                local_tag.as_str()
            };
            if let Some((chain, _)) = find_patch_chain_with_fallback(
                &manifest.patches,
                from_tag,
                &manifest.base_tag,
                &manifest.tag,
            ) {
                if chain_has_client_changes(&chain) {
                    let bytes: u64 = chain.iter().map(|p| p.size).sum();
                    let note = chain
                        .iter()
                        .rev()
                        .find(|p| !p.release_notes.trim().is_empty())
                        .map(|p| p.release_notes.as_str())
                        .unwrap_or(manifest.release_notes.as_str());
                    let snippet = summarize_release_notes_snippet(note, 2);
                    let title = format!("方可夢發現新補丁：{}", manifest.tag);
                    let body = if snippet.is_empty() {
                        format!("補丁大小約 {}，點擊此通知開啟更新器。", format_bytes(bytes))
                    } else {
                        format!("{snippet}\n（約 {}，點擊此通知開啟更新器）", format_bytes(bytes))
                    };
                    return Some((format!("patch:{}", manifest.tag), title, body));
                }
            }
        }
    }
    if self_update.has_update {
        let ver_txt = if self_update.latest_version.is_empty() {
            "新版".to_string()
        } else {
            format!("v{}", self_update.latest_version)
        };
        let title = format!("方可夢啟動更新器有新版 {ver_txt}");
        let body = format!(
            "檔案大小約 {}，點擊此通知安全更新。",
            format_bytes(self_update.expected_size)
        );
        return Some((format!("exe:{ver_txt}"), title, body));
    }
    None
}

enum WorkerMsg {
    Log(String, Color32, bool),
    Status(String, String, Option<u32>),
    VersionChecked {
        manifest: Manifest,
        self_update: SelfUpdateCheckResult,
        is_manual: bool,
    },
    BackgroundChecked {
        manifest: Manifest,
        self_update: SelfUpdateCheckResult,
        notified_key: Option<String>,
    },
    VersionCheckFailed(String),
    UpdateDone {
        manifest: Manifest,
        pcl_exe: Option<PathBuf>,
        auto_launch: bool,
        did_apply_patch: bool,
    },
    UpdateFailed(String),
    SelfUpdateReadyToExit(String),
    SelfUpdateFailed(String),
    ImportDone(usize),
}

struct UpdaterApp {
    orbit: orbit::Orbit,
    cover: Option<egui::TextureHandle>,
    settings_path: PathBuf,
    settings: ClientUserSettings,
    version_dir: Option<PathBuf>,
    latest_manifest: Option<Manifest>,
    latest_self_update: Option<SelfUpdateCheckResult>,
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
    primary_btn_text: String,
    is_up_to_date: bool,
    can_offline_launch: bool,
    logs: Vec<LogLine>,
    last_notes_key: String,
    show_self_update_modal: bool,
    show_self_update_before_action: bool,
    show_reapply_confirm: bool,
    show_notify_modal: bool,
    error_popup: Option<String>,
    info_popup: Option<(String, String)>,
    tray: Option<TrayHandle>,
    tray_rx: Receiver<TrayEvent>,
    bg_state: Arc<BgMonitorState>,
    start_in_tray: bool,
    is_hidden_in_tray: bool,
    allow_real_exit: Arc<AtomicBool>,
    hid_tip_shown_this_session: bool,
    tx: Sender<WorkerMsg>,
    rx: Receiver<WorkerMsg>,
    preview_out: Option<PathBuf>,
    frame_count: u32,
    screenshot_requested: bool,
}

impl UpdaterApp {
    fn new(
        cc: &eframe::CreationContext<'_>,
        updated_from: Option<String>,
        preview_out: Option<PathBuf>,
        preview_notify_modal: bool,
        start_in_tray: bool,
    ) -> Self {
        theme::install_cjk_fonts(&cc.egui_ctx);
        theme::apply_theme(&cc.egui_ctx);
        let cover = theme::load_cover_texture(&cc.egui_ctx, COVER_JPG);
        let (tx, rx) = mpsc::channel();
        let (tray_tx, tray_rx) = mpsc::channel();
        let settings_path = default_client_settings_path();
        let is_preview = preview_out.is_some();
        let orbit = orbit::Orbit::new(cc, false, is_preview || start_in_tray);

        let settings = if is_preview {
            ClientUserSettings::default()
        } else {
            load_client_settings(&settings_path)
        };

        let mut version_dir = None;
        if !is_preview {
            if let Ok(exe) = std::env::current_exe() {
                cleanup_stale_artifacts(&exe, "CobblemonUpdater");
                if let Some(dir) = exe.parent() {
                    version_dir = resolve_version_dir(dir);
                }
            }
            if version_dir.is_none() && !settings.game_dir.is_empty() {
                version_dir = resolve_version_dir(&PathBuf::from(&settings.game_dir));
            }
        }

        let allow_real_exit = Arc::new(AtomicBool::new(false));
        let check_now = Arc::new(AtomicBool::new(start_in_tray && !is_preview));

        let tray = if is_preview {
            None
        } else {
            tray::start_tray(
                tray_tx,
                cc.egui_ctx.clone(),
                allow_real_exit.clone(),
                check_now.clone(),
            )
        };

        let bg_state = Arc::new(BgMonitorState {
            enabled: AtomicBool::new(settings.bg_notify_enabled),
            interval_mins: AtomicU32::new(settings.check_interval_mins.max(5)),
            busy: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            check_now,
            startup_check_pending: AtomicBool::new(start_in_tray && !is_preview),
            settings_path: settings_path.clone(),
            version_dir: Mutex::new(version_dir.clone()),
            last_notified_tag: Mutex::new(settings.last_notified_tag.clone()),
        });

        let mut app = Self {
            orbit,
            cover,
            settings_path,
            settings,
            version_dir,
            latest_manifest: None,
            latest_self_update: None,
            is_busy: false,
            status_text: "正在初始化（不會自動下載）...".to_string(),
            speed_text: String::new(),
            progress_permille: 0,
            hero_badge: "檢查中...".to_string(),
            local_ver_text: "本地版本：尚未偵測".to_string(),
            local_dot: theme::TEXT_MUTED,
            remote_ver_text: "最新補丁：檢查中...".to_string(),
            remote_dot: theme::ACCENT_CYAN,
            pill_text: "檢查中".to_string(),
            pill_bg: Color32::from_rgba_unmultiplied(255, 255, 255, 14),
            pill_border: Color32::from_rgba_unmultiplied(255, 255, 255, 36),
            pill_fg: theme::TEXT_SECONDARY,
            primary_btn_text: "開始下載更新".to_string(),
            is_up_to_date: false,
            can_offline_launch: false,
            logs: Vec::new(),
            last_notes_key: String::new(),
            show_self_update_modal: false,
            show_self_update_before_action: false,
            show_reapply_confirm: false,
            show_notify_modal: preview_notify_modal,
            error_popup: None,
            info_popup: None,
            tray,
            tray_rx,
            bg_state,
            start_in_tray,
            is_hidden_in_tray: start_in_tray,
            allow_real_exit,
            hid_tip_shown_this_session: false,
            tx,
            rx,
            preview_out,
            frame_count: 0,
            screenshot_requested: false,
        };

        if is_preview {
            app.populate_preview();
        } else {
            app.refresh_version_labels();
            if let Some(from) = updated_from {
                app.push_log(
                    format!("更新器已成功自更新：v{from} -> v{APP_VERSION}！"),
                    theme::ACCENT_GREEN,
                    true,
                );
            }
            if !start_in_tray {
                app.spawn_check_version(cc.egui_ctx.clone(), false);
            } else {
                app.push_log(
                    "已於系統匣靜默啟動，將在背景立即檢查更新。".to_string(),
                    theme::TEXT_SECONDARY,
                    false,
                );
            }
            app.spawn_background_monitor(cc.egui_ctx.clone());
        }

        app
    }

    fn spawn_background_monitor(&self, ctx: egui::Context) {
        let state = self.bg_state.clone();
        let tx = self.tx.clone();
        let tray = self.tray.clone();
        thread::spawn(move || {
            let mut last_check = Instant::now();
            loop {
                thread::sleep(Duration::from_secs(1));
                if state.stop.load(Ordering::Relaxed) {
                    break;
                }
                if state.busy.load(Ordering::Relaxed) {
                    continue;
                }
                let forced = state.check_now.swap(false, Ordering::AcqRel);
                if !forced {
                    if !state.enabled.load(Ordering::Relaxed) {
                        continue;
                    }
                    let mins = state.interval_mins.load(Ordering::Relaxed).max(5) as u64;
                    if last_check.elapsed() < Duration::from_secs(mins * 60) {
                        continue;
                    }
                }
                let was_startup = state.startup_check_pending.swap(false, Ordering::AcqRel);
                last_check = Instant::now();

                let raw = match fetch_manifest_json(USER_AGENT, 20) {
                    Ok(r) => r,
                    Err(_) => continue,
                };
                let manifest: Manifest = match serde_json::from_str::<Manifest>(&raw) {
                    Ok(m) if !m.tag.is_empty() => m,
                    _ => continue,
                };
                let exe = std::env::current_exe().unwrap_or_default();
                let self_upd = check_self_update(manifest.updater_exe.as_ref(), &exe, APP_VERSION);
                let vdir = state.version_dir.lock().ok().and_then(|g| g.clone());
                let eval = evaluate_player_update_notification(&manifest, &self_upd, vdir.as_deref());

                let mut notified_key: Option<String> = None;
                if let Some((key, title, body)) = eval {
                    let prev_key = state
                        .last_notified_tag
                        .lock()
                        .map(|g| g.clone())
                        .unwrap_or_default();
                    if prev_key != key || (forced && !was_startup) {
                        if let Ok(mut g) = state.last_notified_tag.lock() {
                            *g = key.clone();
                        }
                        let mut disk = load_client_settings(&state.settings_path);
                        disk.last_notified_tag = key.clone();
                        let _ = save_client_settings(&state.settings_path, &disk);
                        if let Some(ref tr) = tray {
                            tr.notify(&title, &body);
                            tr.set_tooltip(&format!("方可夢啟動更新器 — 有新版本 {}", manifest.tag));
                        }
                        notified_key = Some(key);
                    }
                } else if let Some(ref tr) = tray {
                    tr.set_tooltip(&format!("方可夢啟動更新器 — 已是最新 ({})", manifest.tag));
                    if forced && !was_startup {
                        tr.notify(
                            "方可夢啟動更新器 — 已是最新版本",
                            &format!("目前版本已是最新 ({})，無須更新。", manifest.tag),
                        );
                    }
                }

                let _ = tx.send(WorkerMsg::BackgroundChecked {
                    manifest,
                    self_update: self_upd,
                    notified_key,
                });
                ctx.request_repaint();
            }
        });
    }

    fn sync_bg_state(&self) {
        self.bg_state
            .enabled
            .store(self.settings.bg_notify_enabled, Ordering::Relaxed);
        self.bg_state
            .interval_mins
            .store(self.settings.check_interval_mins.max(5), Ordering::Relaxed);
        self.bg_state.busy.store(self.is_busy, Ordering::Relaxed);
        if let Ok(mut g) = self.bg_state.version_dir.lock() {
            *g = self.version_dir.clone();
        }
        if let Ok(mut g) = self.bg_state.last_notified_tag.lock() {
            *g = self.settings.last_notified_tag.clone();
        }
    }

    fn hide_to_tray(&mut self, ctx: &egui::Context, show_first_time_tip: bool) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        self.is_hidden_in_tray = true;
        if show_first_time_tip && !self.hid_tip_shown_this_session {
            self.hid_tip_shown_this_session = true;
            if let Some(ref tr) = self.tray {
                tr.notify(
                    "方可夢啟動更新器已縮到系統匣",
                    &format!(
                        "將每 {} 分鐘背景檢查新補丁；右鍵系統匣圖示可完全結束。",
                        self.settings.check_interval_mins.max(5)
                    ),
                );
            }
        }
    }

    fn populate_preview(&mut self) {
        self.hero_badge = "v6.1FIX.6".to_string();
        self.local_ver_text = "本地版本：v6.1FIX.5".to_string();
        self.local_dot = theme::ACCENT_AMBER;
        self.remote_ver_text = "最新補丁：v6.1FIX.6".to_string();
        self.remote_dot = theme::ACCENT_CYAN;
        self.pill_text = "有可用更新".to_string();
        self.pill_bg = Color32::from_rgba_unmultiplied(245, 158, 11, 34);
        self.pill_border = Color32::from_rgba_unmultiplied(251, 191, 36, 120);
        self.pill_fg = Color32::from_rgb(253, 224, 71);
        self.version_dir = Some(PathBuf::from(
            r"D:\寶可夢工作\game\.minecraft\versions\Lets go cobblemon master [6.1FIX]",
        ));
        self.status_text = "已確認更新內容，按「開始下載更新」即可套用補丁。".to_string();
        self.speed_text = "457 KB".to_string();
        self.primary_btn_text = "開始下載更新".to_string();
        self.push_log(
            "最新補丁：方可夢 6.1FIX.6+科技（雙包自動分流） (v6.1FIX.6)".to_string(),
            theme::ACCENT_GREEN,
            false,
        );
        self.push_log("【v6.1FIX.6 更新內容】".to_string(), theme::ACCENT_CYAN, true);
        self.push_log(
            format!("  • 更新器 v{APP_VERSION} 新增開球動畫，可按右上角的球重播"),
            theme::TEXT_PRIMARY,
            false,
        );
        self.push_log("  • 玩家端與伺服端補丁已自動分流，只下載需要的檔案".to_string(), theme::TEXT_PRIMARY, false);
        self.push_log("  • 開啟時絕不自動下載，自動保留所有鍵位、光影、地圖與自加模組".to_string(), theme::TEXT_PRIMARY, false);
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

    fn select_version_dir(&mut self, folder: &std::path::Path) {
        match resolve_version_dir(folder) {
            Some(v) => {
                self.version_dir = Some(v.clone());
                self.settings.game_dir = v.to_string_lossy().to_string();
                let _ = save_client_settings(&self.settings_path, &self.settings);
                self.sync_bg_state();
                self.last_notes_key.clear();
                self.push_log(format!("已選擇整合包：{}", v.display()), theme::ACCENT_CYAN, false);
                if self.latest_manifest.is_none() {
                    self.can_offline_launch = true;
                }
                self.refresh_version_labels();
            }
            None => {
                self.error_popup = Some(
                    "此資料夾內找不到 mods/ 或 options.txt，請選擇整合包外層、.minecraft 或版本資料夾。".to_string(),
                );
            }
        }
    }

    fn launch_pcl_now(&mut self) {
        let Some(ver_dir) = self.version_dir.clone() else {
            self.info_popup = Some((
                "提醒".to_string(),
                "請先點擊「選擇資料夾」指定你原本的整合包位置！".to_string(),
            ));
            return;
        };
        if self.is_up_to_date {
            if let Some(m) = self.latest_manifest.clone() {
                let mut st = load_updater_state(&ver_dir);
                if !st.installed_tag.eq_ignore_ascii_case(&m.tag) {
                    st.installed_tag = m.tag;
                    st.installed_version_name = m.version_name;
                    let _ = save_updater_state(&ver_dir, &mut st);
                    self.refresh_version_labels();
                }
            }
        }
        match find_pcl_exe(&ver_dir) {
            Some(pcl) => {
                match std::process::Command::new(&pcl)
                    .current_dir(pcl.parent().unwrap_or_else(|| std::path::Path::new(".")))
                    .spawn()
                {
                    Ok(_) => {
                        self.status_text = "已啟動 Plain Craft Launcher 2。".to_string();
                        self.push_log("已啟動 Plain Craft Launcher 2。".to_string(), theme::ACCENT_CYAN, false);
                    }
                    Err(e) => {
                        self.error_popup = Some(format!("啟動 Plain Craft Launcher 2 失敗：{e}"));
                    }
                }
            }
            None => {
                self.push_log(
                    "找不到 Plain Craft Launcher 2.exe，請手動開啟啟動器。".to_string(),
                    theme::ACCENT_AMBER,
                    false,
                );
                self.info_popup = Some((
                    "找不到啟動器".to_string(),
                    "在整合包資料夾附近找不到 Plain Craft Launcher 2.exe。\n請手動開啟啟動器，或點「開啟資料夾」確認路徑。".to_string(),
                ));
            }
        }
    }

    fn run_primary_action(&mut self, ctx: egui::Context) {
        if self.is_up_to_date || (self.can_offline_launch && self.latest_manifest.is_none() && self.version_dir.is_some()) {
            self.launch_pcl_now();
        } else {
            self.spawn_update_pipeline(ctx, false);
        }
    }

    fn push_log(&mut self, text: String, color: Color32, bold: bool) {
        let time = Local::now().format("%H:%M:%S").to_string();
        self.logs.push(LogLine {
            time,
            text,
            color,
            bold,
        });
        if self.logs.len() > 500 {
            let drain = self.logs.len() - 500;
            self.logs.drain(0..drain);
        }
    }

    fn refresh_version_labels(&mut self) {
        let local_tag = self
            .version_dir
            .as_ref()
            .map(|d| load_updater_state(d).installed_tag)
            .unwrap_or_default();

        if self.version_dir.is_none() {
            self.local_ver_text = "本地版本：請先選擇資料夾".to_string();
            self.local_dot = theme::TEXT_MUTED;
        } else if local_tag.is_empty() {
            self.local_ver_text = "本地版本：基礎底包（尚未套補丁）".to_string();
            self.local_dot = theme::ACCENT_AMBER;
        } else {
            self.local_ver_text = format!("本地版本：{local_tag}");
            self.local_dot = theme::ACCENT_GREEN;
        }

        if let Some(m) = self.latest_manifest.clone() {
            self.hero_badge = m.tag.clone();
            self.remote_ver_text = format!("最新補丁：{}", m.tag);
            self.remote_dot = theme::ACCENT_CYAN;

            if self.version_dir.is_none() {
                self.is_up_to_date = false;
                self.primary_btn_text = "請先選資料夾".to_string();
                self.pill_text = "未選目錄".to_string();
                self.pill_bg = Color32::from_rgba_unmultiplied(255, 255, 255, 14);
                self.pill_border = Color32::from_rgba_unmultiplied(255, 255, 255, 36);
                self.pill_fg = theme::TEXT_SECONDARY;
                self.status_text = "請先點擊「選擇資料夾」或直接拖曳整合包資料夾到此視窗。".to_string();
                return;
            }

            if local_tag.eq_ignore_ascii_case(&m.tag) {
                self.is_up_to_date = true;
                self.primary_btn_text = "啟動遊戲".to_string();
                self.local_dot = theme::ACCENT_GREEN;
                self.pill_text = "已是最新".to_string();
                self.pill_bg = Color32::from_rgba_unmultiplied(16, 185, 129, 34);
                self.pill_border = Color32::from_rgba_unmultiplied(52, 211, 153, 115);
                self.pill_fg = Color32::from_rgb(110, 231, 183);
                self.status_text = "已是最新補丁版本！點擊「啟動遊戲」即可遊玩。".to_string();
                self.speed_text = "100%".to_string();
                self.progress_permille = 1000;
                self.log_notes_if_changed(&m, None, true);
            } else {
                let from_tag = if local_tag.is_empty() { &m.base_tag } else { &local_tag };
                self.is_up_to_date = false;
                self.primary_btn_text = "開始下載更新".to_string();
                self.local_dot = theme::ACCENT_AMBER;
                if let Some((chain, used_fb)) =
                    find_patch_chain_with_fallback(&m.patches, from_tag, &m.base_tag, &m.tag)
                {
                    if !chain_has_client_changes(&chain) {
                        self.is_up_to_date = true;
                        self.primary_btn_text = "啟動遊戲".to_string();
                        self.local_dot = theme::ACCENT_GREEN;
                        self.pill_text = "已是最新".to_string();
                        self.pill_bg = Color32::from_rgba_unmultiplied(16, 185, 129, 34);
                        self.pill_border = Color32::from_rgba_unmultiplied(52, 211, 153, 115);
                        self.pill_fg = Color32::from_rgb(110, 231, 183);
                        self.status_text = format!(
                            "已是最新客戶端版本（{} 僅含伺服端調整，免下載）",
                            m.tag
                        );
                        self.speed_text = "100%".to_string();
                        self.progress_permille = 1000;
                        let key = format!("srvonly:{}", m.tag);
                        if self.last_notes_key != key {
                            self.last_notes_key = key;
                            self.push_log(
                                format!(
                                    "最新版本 {} 僅含伺服端調整，玩家端無須下載任何檔案。",
                                    m.tag
                                ),
                                theme::ACCENT_GREEN,
                                false,
                            );
                        }
                        return;
                    }
                    let bytes: u64 = chain.iter().map(|p| p.size).sum();
                    let chain_owned: Vec<_> = chain.iter().map(|p| (*p).clone()).collect();
                    self.pill_text = "有可用更新".to_string();
                    self.pill_bg = Color32::from_rgba_unmultiplied(245, 158, 11, 34);
                    self.pill_border = Color32::from_rgba_unmultiplied(251, 191, 36, 120);
                    self.pill_fg = Color32::from_rgb(253, 224, 71);
                    self.status_text = format!(
                        "有新補丁 {}（約 {}），點擊「開始下載更新」。",
                        m.tag,
                        format_bytes(bytes)
                    );
                    let key = format!("upd:{}:{}", m.tag, chain_owned.len());
                    if self.last_notes_key != key {
                        if used_fb {
                            self.push_log(
                                format!(
                                    "偵測到舊版標記 ({from_tag}) 已整併，改用 {} -> {} 整合補丁（約 {}）。",
                                    m.base_tag,
                                    m.tag,
                                    format_bytes(bytes)
                                ),
                                theme::ACCENT_AMBER,
                                false,
                            );
                        } else {
                            self.push_log(
                                format!(
                                    "偵測到更新 {from_tag} -> {}，共 {} 個補丁（約 {}），點擊按鈕後才會下載。",
                                    m.tag,
                                    chain_owned.len(),
                                    format_bytes(bytes)
                                ),
                                theme::TEXT_SECONDARY,
                                false,
                            );
                        }
                        self.log_notes_if_changed(&m, Some(&chain_owned), false);
                    }
                } else {
                    self.pill_text = "無補丁鏈".to_string();
                    self.pill_bg = Color32::from_rgba_unmultiplied(239, 68, 68, 34);
                    self.pill_border = Color32::from_rgba_unmultiplied(248, 113, 113, 130);
                    self.pill_fg = Color32::from_rgb(252, 165, 165);
                    self.status_text = format!("找不到從 {from_tag} 到 {} 的補丁鏈。", m.tag);
                }
            }
        } else if self.can_offline_launch && self.version_dir.is_some() {
            self.primary_btn_text = "離線啟動遊戲".to_string();
        }
    }

    fn log_notes_if_changed(
        &mut self,
        manifest: &Manifest,
        chain: Option<&[cobblemon_core::schema::PatchInfo]>,
        up_to_date: bool,
    ) {
        let key = format!(
            "{}:{}:{}",
            if up_to_date { "up" } else { "upd" },
            manifest.tag,
            chain.map(|c| c.len()).unwrap_or(0)
        );
        if self.last_notes_key == key {
            return;
        }
        self.last_notes_key = key;

        let mut showed = false;
        if let Some(ch) = chain {
            for p in ch {
                if !p.release_notes.trim().is_empty() {
                    self.push_log(format!("【{} 更新內容】", p.to_tag), theme::ACCENT_CYAN, true);
                    for line in p.release_notes.lines() {
                        let t = line.trim();
                        if !t.is_empty() {
                            self.push_log(format!("  {t}"), theme::TEXT_PRIMARY, false);
                        }
                    }
                    showed = true;
                }
            }
        }
        if !showed && !manifest.release_notes.trim().is_empty() {
            self.push_log(format!("【{} 更新內容】", manifest.tag), theme::ACCENT_CYAN, true);
            for line in manifest.release_notes.lines() {
                let t = line.trim();
                if !t.is_empty() {
                    self.push_log(format!("  {t}"), theme::TEXT_PRIMARY, false);
                }
            }
        }
    }

    fn spawn_check_version(&mut self, ctx: egui::Context, is_manual: bool) {
        if self.is_busy {
            return;
        }
        self.is_busy = true;
        self.bg_state.busy.store(true, Ordering::Relaxed);
        let tx = self.tx.clone();
        self.status_text = "正在檢查最新補丁與更新器版本（不會自動下載）...".to_string();
        if is_manual {
            self.push_log("正在手動檢查更新器與補丁版本...".to_string(), theme::TEXT_SECONDARY, false);
        } else {
            self.push_log("正在讀取版本資訊（僅檢查版本號與更新內容，按按鈕後才會下載）...".to_string(), theme::TEXT_SECONDARY, false);
        }
        thread::spawn(move || {
            let res = (|| -> Result<(Manifest, SelfUpdateCheckResult)> {
                let raw = fetch_manifest_json(USER_AGENT, 20)?;
                let manifest: Manifest = serde_json::from_str(&raw)?;
                if manifest.tag.is_empty() {
                    bail!("遠端 manifest.json 格式異常。");
                }
                let exe = std::env::current_exe().unwrap_or_default();
                let self_upd = check_self_update(manifest.updater_exe.as_ref(), &exe, APP_VERSION);
                Ok((manifest, self_upd))
            })();
            match res {
                Ok((manifest, self_update)) => {
                    let _ = tx.send(WorkerMsg::VersionChecked {
                        manifest,
                        self_update,
                        is_manual,
                    });
                }
                Err(e) => {
                    let _ = tx.send(WorkerMsg::VersionCheckFailed(e.to_string()));
                }
            }
            ctx.request_repaint();
        });
    }

    fn spawn_update_pipeline(&mut self, ctx: egui::Context, force_reapply: bool) {
        let Some(ver_dir) = self.version_dir.clone() else {
            self.info_popup = Some((
                "提醒".to_string(),
                "請先點擊「選擇資料夾」指定你原本的整合包位置！".to_string(),
            ));
            return;
        };
        if self.is_busy {
            return;
        }
        self.is_busy = true;
        self.bg_state.busy.store(true, Ordering::Relaxed);
        let tx = self.tx.clone();
        let auto_launch = self.settings.auto_launch;

        thread::spawn(move || {
            let res = (|| -> Result<(Manifest, Option<PathBuf>, bool)> {
                let _ = tx.send(WorkerMsg::Status("正在檢查最新補丁...".to_string(), String::new(), Some(0)));
                let raw = fetch_manifest_json(USER_AGENT, 20)?;
                let manifest: Manifest = serde_json::from_str(&raw)?;
                if manifest.tag.is_empty() {
                    bail!("遠端 manifest.json 格式異常。");
                }
                let mut state = load_updater_state(&ver_dir);
                let pcl_exe = find_pcl_exe(&ver_dir);
                let up_to_date = !force_reapply && state.installed_tag.eq_ignore_ascii_case(&manifest.tag);
                if up_to_date {
                    return Ok((manifest, pcl_exe, false));
                }
                if is_version_running(&ver_dir) {
                    bail!("偵測到 Minecraft 正在執行。\n請先完全關閉遊戲，再點擊「開始下載更新」！");
                }
                let from_tag = if force_reapply || state.installed_tag.is_empty() {
                    &manifest.base_tag
                } else {
                    &state.installed_tag
                };
                let Some((chain, used_fb)) =
                    find_patch_chain_with_fallback(&manifest.patches, from_tag, &manifest.base_tag, &manifest.tag)
                else {
                    bail!("找不到從 {} 到 {} 的補丁鏈。", from_tag, manifest.tag);
                };
                if used_fb {
                    let _ = tx.send(WorkerMsg::Log(
                        format!("本機舊版標記 ({from_tag}) 已整併，改用 {} -> {} 整合補丁。", manifest.base_tag, manifest.tag),
                        theme::ACCENT_AMBER,
                        false,
                    ));
                }

                if !force_reapply && !chain_has_client_changes(&chain) {
                    state.installed_tag = manifest.tag.clone();
                    state.installed_version_name = manifest.version_name.clone();
                    let _ = save_updater_state(&ver_dir, &mut state);
                    let _ = tx.send(WorkerMsg::Log(
                        format!("{} 僅含伺服端更新，玩家端無須下載，直接啟動遊戲。", manifest.tag),
                        theme::ACCENT_GREEN,
                        false,
                    ));
                    return Ok((manifest, pcl_exe, false));
                }

                let tx_s = tx.clone();
                let ctx_s = ctx.clone();
                let tx_l = tx.clone();
                let ctx_l = ctx.clone();
                apply_client_patch_chain(
                    &ver_dir,
                    &chain,
                    USER_AGENT,
                    |msg, spd, pct| {
                        let _ = tx_s.send(WorkerMsg::Status(msg, spd, Some(pct)));
                        ctx_s.request_repaint();
                    },
                    |lg| {
                        let _ = tx_l.send(WorkerMsg::Log(lg, theme::TEXT_PRIMARY, false));
                        ctx_l.request_repaint();
                    },
                )?;

                if !manifest.managed_mods.is_empty() {
                    let pruned = prune_previously_managed_obsolete_mods(
                        &ver_dir.join("mods"),
                        &state.installed_managed_mods,
                        &manifest.managed_mods,
                    );
                    if pruned > 0 {
                        let _ = tx.send(WorkerMsg::Log(
                            format!("已清理 {pruned} 個官方淘汰的舊模組（玩家自加模組已保留）。"),
                            theme::ACCENT_CYAN,
                            false,
                        ));
                    }
                }

                state.installed_tag = manifest.tag.clone();
                state.installed_version_name = manifest.version_name.clone();
                state.installed_managed_mods = manifest.managed_mods.clone();
                save_updater_state(&ver_dir, &mut state)?;
                Ok((manifest, pcl_exe, true))
            })();

            match res {
                Ok((manifest, pcl_exe, did_apply_patch)) => {
                    let _ = tx.send(WorkerMsg::UpdateDone {
                        manifest,
                        pcl_exe,
                        auto_launch,
                        did_apply_patch,
                    });
                }
                Err(e) => {
                    let _ = tx.send(WorkerMsg::UpdateFailed(e.to_string()));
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
                "無法寫入更新器所在資料夾，請移至有寫入權限的資料夾再試：\n{}",
                exe_dir.display()
            ));
            return;
        }
        self.is_busy = true;
        self.bg_state.busy.store(true, Ordering::Relaxed);
        let tx = self.tx.clone();
        thread::spawn(move || {
            let ts = Local::now().format("%Y%m%d%H%M%S").to_string();
            let work_dir = get_updates_root_dir("CobblemonUpdater")
                .join(format!("upd-{ts}-{}", std::process::id()));
            let res = (|| -> Result<String> {
                reset_log(&format!("CobblemonUpdater self-update v{APP_VERSION}"), LOG_FILE_NAME);
                let _ = tx.send(WorkerMsg::Status("正在確認遠端更新器版本...".to_string(), String::new(), Some(20)));
                let raw = fetch_manifest_json(USER_AGENT, 20)?;
                let manifest: Manifest = serde_json::from_str(&raw)?;
                let fresh = check_self_update(manifest.updater_exe.as_ref(), &self_exe, APP_VERSION);
                if !fresh.has_update {
                    bail!("更新器目前已是最新版本 (v{APP_VERSION})。");
                }
                let _ = tx.send(WorkerMsg::Log("開始下載新版更新器至獨立暫存區...".to_string(), theme::ACCENT_CYAN, false));
                let tx_p = tx.clone();
                let ctx_p = ctx.clone();
                let staged = download_and_verify_self_update(
                    &fresh,
                    &work_dir,
                    "CobblemonUpdater-new.exe",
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
                            format!("下載新版更新器：{} / {}", format_bytes(done), format_bytes(total)),
                            format!("{show}%  ·  {mbps:.1} MB/s"),
                            Some(pct.clamp(50, 900)),
                        ));
                        ctx_p.request_repaint();
                    },
                )?;
                let _ = tx.send(WorkerMsg::Status("校驗通過，啟動背景安全替換程序...".to_string(), "驗證中".to_string(), Some(920)));
                let opts = SelfUpdateScriptOptions {
                    pid: std::process::id(),
                    target_exe: self_exe.clone(),
                    downloaded_exe: staged,
                    expected_sha256: fresh.expected_sha256,
                    relaunch_exe: self_exe,
                    relaunch_args: format!("--updated-from {APP_VERSION}"),
                    work_dir: work_dir.clone(),
                    log_file_name: LOG_FILE_NAME.to_string(),
                    mutex_prefix: "CobblemonUpdater".to_string(),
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

    fn process_messages(&mut self, ctx: &egui::Context) {
        self.bg_state.busy.store(self.is_busy, Ordering::Relaxed);

        while let Ok(tev) = self.tray_rx.try_recv() {
            match tev {
                TrayEvent::ShowWindow => {
                    self.is_hidden_in_tray = false;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                TrayEvent::CheckNow => {
                    if !self.is_hidden_in_tray
                        && self.bg_state.check_now.swap(false, Ordering::AcqRel)
                    {
                        self.spawn_check_version(ctx.clone(), true);
                    }
                }
                TrayEvent::Exit => {
                    self.allow_real_exit.store(true, Ordering::Release);
                    self.bg_state.stop.store(true, Ordering::Relaxed);
                    if let Some(ref tr) = self.tray {
                        tr.shutdown();
                    }
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }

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
                WorkerMsg::VersionChecked {
                    manifest,
                    self_update,
                    is_manual,
                } => {
                    self.is_busy = false;
                    self.can_offline_launch = false;
                    let has_upd = self_update.has_update;
                    let latest_v = self_update.latest_version.clone();
                    let expected_sz = self_update.expected_size;
                    self.push_log(
                        format!("最新補丁：{} ({})", manifest.version_name, manifest.tag),
                        theme::ACCENT_GREEN,
                        false,
                    );
                    let eval = evaluate_player_update_notification(
                        &manifest,
                        &self_update,
                        self.version_dir.as_deref(),
                    );
                    self.latest_manifest = Some(manifest.clone());
                    self.latest_self_update = Some(self_update);
                    if let Some((key, title, body)) = eval {
                        if let Some(ref tr) = self.tray {
                            tr.set_tooltip(&format!("方可夢啟動更新器 — 有新版本 {}", manifest.tag));
                        }
                        if self.start_in_tray
                            && self.settings.bg_notify_enabled
                            && self.settings.last_notified_tag != key
                        {
                            self.settings.last_notified_tag = key;
                            let _ = save_client_settings(&self.settings_path, &self.settings);
                            self.sync_bg_state();
                            if let Some(ref tr) = self.tray {
                                tr.notify(&title, &body);
                            }
                        }
                    } else if let Some(ref tr) = self.tray {
                        tr.set_tooltip(&format!("方可夢啟動更新器 — 已是最新 ({})", manifest.tag));
                    }
                    self.start_in_tray = false;

                    if has_upd {
                        self.push_log(
                            format!(
                                "偵測到更新器新版：v{}（{}），請點右上角綠色按鈕安全更新。",
                                if latest_v.is_empty() { "新版" } else { &latest_v },
                                format_bytes(expected_sz)
                            ),
                            theme::ACCENT_GREEN,
                            true,
                        );
                    } else if is_manual {
                        self.push_log(
                            format!("更新器已是最新版本 (v{APP_VERSION})。"),
                            theme::TEXT_SECONDARY,
                            false,
                        );
                    }
                    self.refresh_version_labels();
                }
                WorkerMsg::BackgroundChecked {
                    manifest,
                    self_update,
                    notified_key,
                } => {
                    self.latest_manifest = Some(manifest.clone());
                    self.latest_self_update = Some(self_update);
                    if let Some(key) = notified_key {
                        self.settings.last_notified_tag = key;
                        let _ = save_client_settings(&self.settings_path, &self.settings);
                        self.sync_bg_state();
                        self.push_log(
                            format!("背景檢查發現新版本 {}，已送出 Windows 桌面通知。", manifest.tag),
                            theme::ACCENT_AMBER,
                            true,
                        );
                    }
                    self.refresh_version_labels();
                }
                WorkerMsg::VersionCheckFailed(err) => {
                    self.is_busy = false;
                    self.can_offline_launch = self.version_dir.is_some();
                    self.pill_text = "離線模式".to_string();
                    self.pill_bg = Color32::from_rgba_unmultiplied(245, 158, 11, 28);
                    self.pill_border = Color32::from_rgba_unmultiplied(251, 191, 36, 105);
                    self.pill_fg = theme::ACCENT_AMBER;
                    self.status_text = format!("檢查版本失敗：{err}");
                    self.push_log(format!("檢查版本失敗：{err}"), theme::ACCENT_RED, false);
                    if self.version_dir.is_some() {
                        self.primary_btn_text = "離線啟動遊戲".to_string();
                        self.push_log("仍可點擊「離線啟動遊戲」直接開啟 PCL2。".to_string(), theme::ACCENT_AMBER, false);
                    }
                }
                WorkerMsg::UpdateDone {
                    manifest,
                    pcl_exe,
                    auto_launch,
                    did_apply_patch,
                } => {
                    self.is_busy = false;
                    self.can_offline_launch = false;
                    self.latest_manifest = Some(manifest.clone());
                    self.progress_permille = 1000;
                    self.speed_text = "100%".to_string();
                    self.status_text = if did_apply_patch {
                        "補丁更新完成！".to_string()
                    } else {
                        "已是最新補丁版本！".to_string()
                    };
                    if did_apply_patch {
                        self.push_log(
                            format!(
                                "已順利更新至 {} ({})！所有鍵位、光影、地圖與自加模組皆已保留。",
                                manifest.version_name, manifest.tag
                            ),
                            theme::ACCENT_GREEN,
                            true,
                        );
                    }
                    if !self.settings.last_notified_tag.is_empty() {
                        self.settings.last_notified_tag.clear();
                        let _ = save_client_settings(&self.settings_path, &self.settings);
                        self.sync_bg_state();
                    }
                    if let Some(ref tr) = self.tray {
                        tr.set_tooltip(&format!("方可夢啟動更新器 — 已是最新 ({})", manifest.tag));
                    }
                    self.refresh_version_labels();
                    let should_launch = !did_apply_patch || auto_launch;
                    if should_launch {
                        match pcl_exe {
                            Some(pcl) => {
                                let _ = std::process::Command::new(&pcl)
                                    .current_dir(pcl.parent().unwrap_or_else(|| std::path::Path::new(".")))
                                    .spawn();
                                self.push_log("已啟動 Plain Craft Launcher 2。".to_string(), theme::ACCENT_CYAN, false);
                            }
                            None => {
                                self.push_log(
                                    "找不到 Plain Craft Launcher 2.exe，請手動開啟啟動器。".to_string(),
                                    theme::ACCENT_AMBER,
                                    false,
                                );
                                self.info_popup = Some((
                                    "找不到啟動器".to_string(),
                                    "找不到 Plain Craft Launcher 2.exe，請手動開啟啟動器，或點「開啟資料夾」確認路徑。".to_string(),
                                ));
                            }
                        }
                    }
                }
                WorkerMsg::UpdateFailed(err) => {
                    self.is_busy = false;
                    self.status_text = format!("發生錯誤：{err}");
                    self.push_log(format!("錯誤：{err}"), theme::ACCENT_RED, true);
                    self.error_popup = Some(err);
                }
                WorkerMsg::SelfUpdateReadyToExit(via) => {
                    self.allow_real_exit.store(true, Ordering::Release);
                    self.bg_state.stop.store(true, Ordering::Relaxed);
                    if let Some(ref tr) = self.tray {
                        tr.shutdown();
                    }
                    self.push_log(
                        format!("背景替換程序已啟動 ({via})，即將重啟更新器..."),
                        theme::ACCENT_GREEN,
                        true,
                    );
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                WorkerMsg::SelfUpdateFailed(err) => {
                    self.is_busy = false;
                    let lp = get_log_file_path(LOG_FILE_NAME);
                    self.push_log(format!("更新器自更新失敗：{err}"), theme::ACCENT_RED, true);
                    self.error_popup = Some(format!("{err}\n\n診斷日誌：\n{}", lp.display()));
                }
                WorkerMsg::ImportDone(cnt) => {
                    self.is_busy = false;
                    self.push_log(
                        format!("已成功匯入 {cnt} 項舊版個人化設定與存檔！"),
                        theme::ACCENT_GREEN,
                        true,
                    );
                    self.info_popup = Some((
                        "匯入完成".to_string(),
                        format!("已成功匯入 {cnt} 項舊版個人化設定、按鍵、光影、地圖路徑點與存檔！"),
                    ));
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
}

impl eframe::App for UpdaterApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.process_messages(ctx);
        self.orbit.handle_keys(ctx);

        // Close-to-tray & busy-state interception
        if ctx.input(|i| i.viewport().close_requested()) {
            let allow_exit = self.allow_real_exit.load(Ordering::Acquire);
            if !allow_exit && self.is_busy {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                if self.tray.is_some() && self.settings.close_to_tray {
                    self.hide_to_tray(ctx, false);
                    if let Some(ref tr) = self.tray {
                        tr.notify(
                            "更新進行中，已縮到系統匣繼續執行",
                            "為避免補丁套用中斷，請等待背景更新完成後再關閉。",
                        );
                    }
                } else {
                    self.info_popup = Some((
                        "正在執行中".to_string(),
                        "目前正在下載或套用補丁，請等待完成後再關閉視窗。".to_string(),
                    ));
                }
            } else if !allow_exit
                && self.settings.bg_notify_enabled
                && self.settings.close_to_tray
                && self.tray.is_some()
            {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.hide_to_tray(ctx, true);
            } else {
                self.bg_state.stop.store(true, Ordering::Relaxed);
                if let Some(ref tr) = self.tray {
                    tr.shutdown();
                }
            }
        }

        // Close modals with Escape
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.error_popup.is_some() {
                self.error_popup = None;
            } else if self.info_popup.is_some() {
                self.info_popup = None;
            } else if self.show_notify_modal {
                self.show_notify_modal = false;
            } else if self.show_reapply_confirm {
                self.show_reapply_confirm = false;
            } else if self.show_self_update_modal {
                self.show_self_update_modal = false;
            }
        }

        // Drag-and-drop folder selection
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if !self.is_busy {
            if let Some(first_path) = dropped.first() {
                let target = if first_path.is_dir() {
                    first_path.as_path()
                } else {
                    first_path.parent().unwrap_or(first_path.as_path())
                };
                self.select_version_dir(target);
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
                            .fill(Color32::from_rgba_unmultiplied(124, 58, 237, 56))
                            .stroke(Stroke::new(
                                1.0_f32,
                                Color32::from_rgba_unmultiplied(196, 181, 253, 95),
                            ))
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::symmetric(10, 4))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new("COBBLEMON · CLIENT")
                                        .size(10.5)
                                        .strong()
                                        .color(theme::ACCENT_PURPLE_SOFT),
                                );
                            });
                    });
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new("方可夢啟動更新器")
                            .size(30.0)
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                    );
                    ui.add_space(5.0);
                    ui.label(
                        RichText::new("只下載變更的檔案，保留你的鍵位、光影、地圖與自加模組")
                            .size(13.5)
                            .color(Color32::from_rgb(209, 213, 228)),
                    );
                    ui.add_space(16.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        Frame::NONE
                            .fill(Color32::from_rgba_unmultiplied(12, 13, 18, 178))
                            .stroke(Stroke::new(
                                1.0_f32,
                                Color32::from_rgba_unmultiplied(167, 139, 250, 128),
                            ))
                            .corner_radius(CornerRadius::same(12))
                            .inner_margin(Margin::symmetric(11, 5))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    theme::paint_status_dot(ui, theme::ACCENT_PURPLE);
                                    ui.label(
                                        RichText::new(format!("最新 {}", self.hero_badge))
                                            .size(12.0)
                                            .strong()
                                            .color(theme::ACCENT_PURPLE_SOFT),
                                    );
                                });
                            });
                        let has_upd = self
                            .latest_self_update
                            .as_ref()
                            .map(|u| u.has_update)
                            .unwrap_or(false);
                        let (btn_bg, btn_border, btn_txt, btn_fg) = if has_upd {
                            (
                                Color32::from_rgba_unmultiplied(16, 185, 129, 68),
                                theme::ACCENT_GREEN,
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
                        let btn = egui::Button::new(
                            RichText::new(btn_txt).size(12.0).color(btn_fg),
                        )
                        .fill(btn_bg)
                        .stroke(Stroke::new(1.0_f32, btn_border))
                        .corner_radius(CornerRadius::same(12))
                        .min_size(Vec2::new(0.0, 26.0));
                        if ui.add_enabled(!self.is_busy, btn).clicked() {
                            if has_upd {
                                self.show_self_update_before_action = false;
                                self.show_self_update_modal = true;
                            } else {
                                self.spawn_check_version(ctx.clone(), true);
                            }
                        }

                        // Notification settings pill
                        let n_dot = if self.settings.bg_notify_enabled {
                            theme::ACCENT_GREEN
                        } else {
                            theme::TEXT_MUTED
                        };
                        let n_btn = egui::Button::new(
                            RichText::new(if self.settings.bg_notify_enabled {
                                "● 通知設定"
                            } else {
                                "通知設定"
                            })
                            .size(12.0)
                            .color(if self.settings.bg_notify_enabled {
                                n_dot
                            } else {
                                theme::TEXT_SECONDARY
                            }),
                        )
                        .fill(Color32::from_rgba_unmultiplied(12, 13, 18, 170))
                        .stroke(Stroke::new(
                            1.0_f32,
                            if self.settings.bg_notify_enabled {
                                Color32::from_rgba_unmultiplied(52, 211, 153, 110)
                            } else {
                                Color32::from_rgba_unmultiplied(255, 255, 255, 42)
                            },
                        ))
                        .corner_radius(CornerRadius::same(12))
                        .min_size(Vec2::new(0.0, 26.0));
                        if ui.add(n_btn).clicked() {
                            self.show_notify_modal = true;
                        }

                        if self.tray.is_some() || self.preview_out.is_some() {
                            let t_btn = egui::Button::new(
                                RichText::new("縮到系統匣")
                                    .size(12.0)
                                    .color(theme::TEXT_PRIMARY),
                            )
                            .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 16))
                            .stroke(Stroke::new(
                                1.0_f32,
                                Color32::from_rgba_unmultiplied(255, 255, 255, 42),
                            ))
                            .corner_radius(CornerRadius::same(12))
                            .min_size(Vec2::new(0.0, 26.0));
                            if ui.add_enabled(!self.is_busy && self.tray.is_some(), t_btn).clicked() {
                                self.hide_to_tray(ctx, true);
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
                            "保護項目：鍵位 · 光影畫質 · 小地圖路徑點 · 伺服器列表 · 單人存檔 · 自加模組 · 自勾選資源包",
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
                        if theme::primary_button(
                            ui,
                            !self.is_busy,
                            &self.primary_btn_text,
                            13.5,
                            Vec2::new(152.0, 40.0),
                        )
                        .clicked()
                        {
                            if self
                                .latest_self_update
                                .as_ref()
                                .map(|u| u.has_update)
                                .unwrap_or(false)
                            {
                                self.show_self_update_before_action = true;
                                self.show_self_update_modal = true;
                            } else {
                                self.run_primary_action(ctx.clone());
                            }
                        }

                        if theme::secondary_button(
                            ui,
                            !self.is_busy && self.version_dir.is_some(),
                            "匯入舊版個人化",
                            13.0,
                            Vec2::new(130.0, 40.0),
                        )
                        .clicked()
                        {
                            if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                                if let (Some(old_ver), Some(new_ver)) =
                                    (resolve_version_dir(&folder), self.version_dir.clone())
                                {
                                    self.is_busy = true;
                                    let tx = self.tx.clone();
                                    let ctx_c = ctx.clone();
                                    thread::spawn(move || {
                                        match personal::import_old_settings(&old_ver, &new_ver) {
                                            Ok(cnt) => {
                                                let _ = tx.send(WorkerMsg::ImportDone(cnt));
                                            }
                                            Err(e) => {
                                                let _ =
                                                    tx.send(WorkerMsg::UpdateFailed(e.to_string()));
                                            }
                                        }
                                        ctx_c.request_repaint();
                                    });
                                } else {
                                    self.error_popup = Some(
                                        "所選的舊版資料夾無效（找不到 mods/ 或 options.txt）。"
                                            .to_string(),
                                    );
                                }
                            }
                        }

                        if theme::secondary_button(
                            ui,
                            !self.is_busy && self.version_dir.is_some(),
                            "重新套用補丁",
                            13.0,
                            Vec2::new(118.0, 40.0),
                        )
                        .clicked()
                        {
                            self.show_reapply_confirm = true;
                        }

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .checkbox(
                                    &mut self.settings.auto_launch,
                                    RichText::new("更新後自動啟動 PCL2")
                                        .size(12.5)
                                        .color(theme::TEXT_SECONDARY),
                                )
                                .changed()
                            {
                                let _ = save_client_settings(&self.settings_path, &self.settings);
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
                    .id_salt("client_central_scroll")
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
                                .version_dir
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
                                        self.spawn_check_version(ctx.clone(), true);
                                    }
                                    if theme::secondary_button(
                                        ui,
                                        self.version_dir.is_some(),
                                        "開啟資料夾",
                                        12.5,
                                        Vec2::new(96.0, 34.0),
                                    )
                                    .clicked()
                                    {
                                        if let Some(ref d) = self.version_dir {
                                            Self::open_folder_in_explorer(d);
                                        }
                                    }
                                    if theme::secondary_button(
                                        ui,
                                        !self.is_busy,
                                        "選擇資料夾",
                                        12.5,
                                        Vec2::new(96.0, 34.0),
                                    )
                                    .clicked()
                                    {
                                        if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                                            self.select_version_dir(&folder);
                                        }
                                    }
                                    let path_w = ui.available_width().max(120.0);
                                    let dir_str = full_path.clone().unwrap_or_else(|| {
                                        "尚未選擇整合包資料夾（可拖曳至此或點右側選擇）".to_string()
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
                                            ui.make_persistent_id("client_dir_path_hover"),
                                            egui::Sense::hover(),
                                        )
                                        .on_hover_text(fp);
                                    }
                                },
                            );
                        });

                        ui.add_space(16.0);

                        // Progress section
                        ui.horizontal(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                                if !self.speed_text.is_empty() {
                                    ui.label(
                                        RichText::new(&self.speed_text)
                                            .size(13.0)
                                            .strong()
                                            .color(theme::ACCENT_PURPLE),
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
                                                .color(theme::TEXT_PRIMARY),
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
                        theme::paint_progress_bar(ui.painter(), bar_rect, frac, false, self.is_busy);

                        ui.add_space(16.0);

                        // Log & changelog card grows seamlessly with window height (no empty slab).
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
                                            RichText::new("更新內容與執行紀錄")
                                                .size(13.5)
                                                .strong()
                                                .color(theme::TEXT_PRIMARY),
                                        );
                                        ui.add_space(8.0);
                                        ui.label(
                                            RichText::new("開啟時不會自動下載")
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
                                        .id_salt("client_log_scroll")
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

        // Self-update confirmation modal
        if self.show_self_update_modal {
            let latest_ver = self
                .latest_self_update
                .as_ref()
                .map(|u| {
                    if u.latest_version.is_empty() {
                        "新版".to_string()
                    } else {
                        format!("v{}", u.latest_version)
                    }
                })
                .unwrap_or_default();
            let sz_txt = self
                .latest_self_update
                .as_ref()
                .map(|u| format_bytes(u.expected_size))
                .unwrap_or_default();
            egui::Window::new("更新方可夢啟動更新器")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_min_width(400.0);
                    ui.label(RichText::new(format!("目前版本：v{APP_VERSION}")).size(13.0));
                    ui.label(RichText::new(format!("目標版本：{latest_ver}（{sz_txt}）")).size(13.0));
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(
                            "會先驗證 PE 標頭與 SHA-256，備份舊檔後安全替換並重新啟動（失敗自動回滾）。",
                        )
                        .size(12.5)
                        .color(theme::TEXT_SECONDARY),
                    );
                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        if theme::primary_button(
                            ui,
                            true,
                            "立即更新更新器",
                            13.0,
                            Vec2::new(124.0, 34.0),
                        )
                        .clicked()
                        {
                            self.show_self_update_modal = false;
                            self.spawn_self_update(ctx.clone());
                        }
                        if self.show_self_update_before_action
                            && theme::secondary_button(
                                ui,
                                true,
                                "略過並繼續",
                                12.5,
                                Vec2::new(96.0, 34.0),
                            )
                            .clicked()
                        {
                            self.show_self_update_modal = false;
                            self.run_primary_action(ctx.clone());
                        }
                        if theme::secondary_button(ui, true, "取消", 12.5, Vec2::new(72.0, 34.0))
                            .clicked()
                        {
                            self.show_self_update_modal = false;
                        }
                    });
                });
        }

        if self.show_reapply_confirm {
            egui::Window::new("確認重新套用補丁")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_max_width(430.0);
                    ui.label(
                        RichText::new("確定要從基準版本重新下載並套用完整補丁鏈嗎？").size(13.5),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(
                            "僅建議在檔案損毀或手動誤刪官方模組時使用；個人鍵位、光影、地圖與自加模組仍會保留。",
                        )
                        .size(12.5)
                        .color(theme::TEXT_SECONDARY),
                    );
                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        if theme::secondary_button(ui, true, "取消", 12.5, Vec2::new(82.0, 34.0))
                            .clicked()
                        {
                            self.show_reapply_confirm = false;
                        }
                        let confirm = egui::Button::new(
                            RichText::new("確定重新套用")
                                .size(12.5)
                                .strong()
                                .color(theme::ACCENT_AMBER),
                        )
                        .fill(Color32::from_rgba_unmultiplied(245, 158, 11, 34))
                        .stroke(Stroke::new(
                            1.0_f32,
                            Color32::from_rgba_unmultiplied(251, 191, 36, 130),
                        ))
                        .min_size(Vec2::new(118.0, 34.0));
                        if ui.add(confirm).clicked() {
                            self.show_reapply_confirm = false;
                            self.spawn_update_pipeline(ctx.clone(), true);
                        }
                    });
                });
        }

        if self.show_notify_modal {
            let mut close_modal = false;
            let mut hide_now = false;
            let mut send_test = false;
            let mut settings_dirty = false;
            let mut startup_err: Option<String> = None;

            egui::Window::new("更新通知與背景檢查設定")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_min_width(430.0);
                    if ui
                        .checkbox(
                            &mut self.settings.bg_notify_enabled,
                            RichText::new("開啟背景定時檢查與 Windows 桌面通知")
                                .size(13.0)
                                .strong()
                                .color(theme::TEXT_PRIMARY),
                        )
                        .changed()
                    {
                        settings_dirty = true;
                    }

                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("檢查間隔：")
                                .size(12.5)
                                .color(theme::TEXT_SECONDARY),
                        );
                        for mins in [5_u32, 15, 30, 60] {
                            let active = self.settings.check_interval_mins == mins;
                            let btn = egui::Button::new(
                                RichText::new(format!("{mins} 分鐘"))
                                    .size(12.0)
                                    .color(if active {
                                        Color32::WHITE
                                    } else {
                                        theme::TEXT_SECONDARY
                                    }),
                            )
                            .fill(if active {
                                theme::BRAND_DEEP
                            } else {
                                theme::BG_CONTROL
                            })
                            .stroke(Stroke::new(
                                1.0_f32,
                                if active {
                                    theme::ACCENT_PURPLE
                                } else {
                                    theme::BORDER_CONTROL
                                },
                            ))
                            .corner_radius(CornerRadius::same(7))
                            .min_size(Vec2::new(66.0, 26.0));
                            if ui
                                .add_enabled(self.settings.bg_notify_enabled, btn)
                                .clicked()
                                && !active
                            {
                                self.settings.check_interval_mins = mins;
                                settings_dirty = true;
                            }
                        }
                    });

                    ui.add_space(8.0);
                    if ui
                        .add_enabled(
                            self.settings.bg_notify_enabled,
                            egui::Checkbox::new(
                                &mut self.settings.close_to_tray,
                                RichText::new("關閉視窗時縮小至系統匣（維持背景監測）")
                                    .size(12.5)
                                    .color(theme::TEXT_PRIMARY),
                            ),
                        )
                        .changed()
                    {
                        settings_dirty = true;
                    }

                    #[cfg(windows)]
                    {
                        let prev = self.settings.launch_on_startup;
                        if ui
                            .add_enabled(
                                self.settings.bg_notify_enabled,
                                egui::Checkbox::new(
                                    &mut self.settings.launch_on_startup,
                                    RichText::new("開機自動於背景啟動（靜默縮到系統匣）")
                                        .size(12.5)
                                        .color(theme::TEXT_PRIMARY),
                                ),
                            )
                            .changed()
                        {
                            let target = self.settings.launch_on_startup;
                            let exe = std::env::current_exe().unwrap_or_default();
                            match tray::set_launch_on_startup(target, &exe) {
                                Ok(()) => {
                                    settings_dirty = true;
                                }
                                Err(e) => {
                                    self.settings.launch_on_startup = prev;
                                    startup_err = Some(e.to_string());
                                }
                            }
                        }
                    }

                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("純伺服端調整（0 MB）不會打擾玩家；同一版本只會通知一次。")
                            .size(11.5)
                            .color(theme::TEXT_MUTED),
                    );
                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        if theme::primary_button(
                            ui,
                            self.tray.is_some(),
                            "測試桌面通知",
                            12.5,
                            Vec2::new(112.0, 32.0),
                        )
                        .clicked()
                        {
                            send_test = true;
                        }
                        if theme::secondary_button(
                            ui,
                            self.tray.is_some() && !self.is_busy,
                            "立即縮小至系統匣",
                            12.5,
                            Vec2::new(124.0, 32.0),
                        )
                        .clicked()
                        {
                            hide_now = true;
                            close_modal = true;
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if theme::secondary_button(
                                ui,
                                true,
                                "關閉",
                                12.5,
                                Vec2::new(72.0, 32.0),
                            )
                            .clicked()
                            {
                                close_modal = true;
                            }
                        });
                    });
                });

            if settings_dirty {
                let _ = save_client_settings(&self.settings_path, &self.settings);
                self.sync_bg_state();
            }
            if let Some(err) = startup_err {
                self.error_popup = Some(format!("設定開機啟動失敗：\n{err}"));
            }
            if send_test {
                if let Some(ref tr) = self.tray {
                    tr.notify(
                        "方可夢啟動更新器 — 測試通知",
                        "桌面通知運作正常！有新補丁時會自動提醒你，點擊通知即可打開更新器。",
                    );
                    self.push_log(
                        "已發送測試 Windows 桌面通知（若沒看到請確認系統專注輔助／勿擾模式）。"
                            .to_string(),
                        theme::ACCENT_GREEN,
                        false,
                    );
                }
            }
            if close_modal {
                self.show_notify_modal = false;
            }
            if hide_now {
                self.hide_to_tray(ctx, true);
            }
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
                    if theme::secondary_button(ui, true, "確定", 12.5, Vec2::new(80.0, 32.0))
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
                    ui.set_max_width(440.0);
                    ui.label(RichText::new(&body).size(13.0));
                    ui.add_space(12.0);
                    if theme::primary_button(ui, true, "確定", 12.5, Vec2::new(80.0, 32.0))
                        .clicked()
                    {
                        self.info_popup = None;
                    }
                });
        }

        if is_hovering_file && !self.is_busy {
            let screen = ctx.content_rect();
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("drop_overlay"),
            ));
            painter.rect_filled(
                screen,
                0.0,
                Color32::from_rgba_unmultiplied(30, 18, 56, 210),
            );
            painter.rect_stroke(
                screen.shrink(16.0),
                CornerRadius::same(14),
                Stroke::new(2.0_f32, theme::ACCENT_PURPLE),
                egui::StrokeKind::Inside,
            );
            painter.text(
                screen.center(),
                egui::Align2::CENTER_CENTER,
                "放開即可指定整合包資料夾",
                egui::FontId::proportional(24.0),
                Color32::WHITE,
            );
        }

        // Startup version checks set is_busy before the first paint.
        // Keep them running and yield immediately to dialogs or drops.
        let cancel_orbit = self.show_self_update_modal
            || self.show_reapply_confirm
            || self.show_notify_modal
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
    println!("Manifest tag={} base={} mods={}", manifest.tag, manifest.base_tag, manifest.managed_mods.len());
    if manifest.tag.is_empty() {
        bail!("tag 為空");
    }
    if let Some(ref u) = manifest.updater_exe {
        let (ok, info) = head_check(&u.url, USER_AGENT);
        println!("updaterExe v{}: {info}", u.version);
        if !ok {
            bail!("updaterExe HEAD check failed: {info}");
        }
    }
    for p in &manifest.patches {
        if !p.url.is_empty() {
            let (ok, info) = head_check(&p.url, USER_AGENT);
            println!("patch {}: {info}", p.file_name);
            if !ok {
                bail!("patch HEAD check failed: {info}");
            }
        }
    }
    println!("SELF_TEST_MANIFEST PASS");
    Ok(())
}

fn run_self_test_selfupdate() -> Result<()> {
    let mut pass = 0usize;
    assert_eq!(compare_semver("3.0.0", "2.3.1"), std::cmp::Ordering::Greater);
    pass += 1;
    assert_eq!(compare_semver("2.3.1", "2.3.1"), std::cmp::Ordering::Equal);
    pass += 1;
    assert_eq!(compare_semver("2.0.0-alpha", "2.0.0"), std::cmp::Ordering::Less);
    pass += 1;

    let tmp = std::env::temp_dir().join(format!("cobblemon_client_selftest_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp)?;

    let bad = tmp.join("bad.exe");
    std::fs::write(&bad, vec![0u8; 8192])?;
    if validate_executable_file(&bad, 8192, "").is_err() {
        pass += 1;
    } else {
        bail!("應該拒絕缺少 PE MZ 標頭的檔案");
    }

    let self_exe = std::env::current_exe()?;
    let target = tmp.join("target_app.exe");
    std::fs::copy(&self_exe, &target)?;
    let sha = compute_sha256(&target)?;
    let sz = std::fs::metadata(&target)?.len();
    validate_executable_file(&target, sz, &sha)?;
    pass += 1;

    let info = UpdaterExeInfo {
        version: "9.9.9".into(),
        url: "https://example.com/app.exe".into(),
        sha256: sha.clone(),
        size: sz,
    };
    let chk = check_self_update(Some(&info), &target, APP_VERSION);
    if chk.has_update {
        pass += 1;
    } else {
        bail!("check_self_update 應該回報有新版");
    }

    // Real helper spawn & marker verification test
    let marker = tmp.join("relaunch_marker.txt");
    let work_dir = tmp.join("work");
    let opts = SelfUpdateScriptOptions {
        pid: 0,
        target_exe: target.clone(),
        downloaded_exe: self_exe.clone(),
        expected_sha256: sha,
        relaunch_exe: target.clone(),
        relaunch_args: format!("--self-update-verify-marker \"{}\"", marker.display()),
        work_dir,
        log_file_name: format!("cobblemon-client-selftest-{}.log", std::process::id()),
        mutex_prefix: "CobblemonClientSelfTest".to_string(),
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
    if marker.exists() {
        let body = std::fs::read_to_string(&marker)?;
        if body.contains(&format!("RELAUNCH_OK:{APP_VERSION}")) {
            pass += 1;
        } else {
            bail!("relaunch marker 內容異常：{body}");
        }
    } else {
        bail!("helper ({via}) 未在時限內產生 relaunch marker");
    }

    let _ = std::fs::remove_dir_all(&tmp);
    println!("SELF_TEST_SELFUPDATE PASS ({pass}/{pass}, via={via})");
    Ok(())
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let mut updated_from: Option<String> = None;
    let mut preview_out: Option<PathBuf> = None;
    let mut preview_notify_modal = false;
    let mut start_in_tray = false;
    let mut is_special_mode = false;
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
            "--tray" => {
                start_in_tray = true;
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
            "--updated-from" if i + 1 < args.len() => {
                updated_from = Some(args[i + 1].clone());
                is_special_mode = true;
                i += 1;
            }
            "--render-preview" if i + 1 < args.len() => {
                preview_out = Some(PathBuf::from(&args[i + 1]));
                is_special_mode = true;
                i += 1;
            }
            "--render-preview-notify" if i + 1 < args.len() => {
                preview_out = Some(PathBuf::from(&args[i + 1]));
                preview_notify_modal = true;
                is_special_mode = true;
                i += 1;
            }
            _ => {}
        }
        i += 1;
    }

    if !is_special_mode && tray::try_wake_existing_instance() {
        return Ok(());
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("方可夢啟動更新器")
        .with_inner_size([900.0, 730.0])
        .with_min_inner_size([800.0, 650.0])
        .with_resizable(true);
    if start_in_tray {
        viewport = viewport.with_visible(false);
    }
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
        "方可夢啟動更新器",
        options,
        Box::new(move |cc| {
            Ok(Box::new(UpdaterApp::new(
                cc,
                updated_from,
                preview_out,
                preview_notify_modal,
                start_in_tray,
            )))
        }),
    ) {
        let log_path = std::env::temp_dir().join("cobblemon-updater-startup-error.log");
        let msg = format!(
            "方可夢啟動更新器 v{APP_VERSION} 啟動失敗：\n{e}\n\n提示：若為顯示卡驅動或遠端桌面相容問題，請改用指令列加上 --software 參數啟動。"
        );
        let _ = std::fs::write(&log_path, &msg);
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("方可夢啟動更新器 — 啟動失敗")
            .set_description(format!("{msg}\n\n錯誤紀錄：{}\n", log_path.display()))
            .show();
        return Err(e);
    }
    Ok(())
}
