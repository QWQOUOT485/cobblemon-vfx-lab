#[cfg(windows)]
mod platform {
    use anyhow::{bail, Result};
    use chrono::Local;
    use cobblemon_core::net::{fetch_latest_release_tag_via_redirect, fetch_manifest_json};
    use cobblemon_core::schema::{Manifest, SelfUpdateCheckResult};
    use cobblemon_core::self_update::check_self_update;
    use cobblemon_core::sync_client::{
        default_client_settings_path, load_client_settings, load_updater_state,
        resolve_version_dir, save_client_settings,
    };
    use std::collections::VecDeque;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::ptr::{null, null_mut};
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::mpsc::{self, RecvTimeoutError, Sender};
    use std::sync::{Arc, Mutex, OnceLock};
    use std::thread;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::{
        CloseHandle, BOOL, ERROR_ALREADY_EXISTS, ERROR_FILE_NOT_FOUND, ERROR_SUCCESS,
        GetLastError, HANDLE, HWND, LPARAM, LRESULT, POINT, WPARAM,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyW, RegDeleteValueW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        REG_SZ,
    };
    use windows_sys::Win32::System::Threading::{
        CreateMutexW, OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE,
    };
    use windows_sys::Win32::UI::Shell::{
        Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIIF_LARGE_ICON,
        NIIF_USER, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIN_BALLOONUSERCLICK, NOTIFYICONDATAW,
        NOTIFYICONDATAW_0,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AllowSetForegroundWindow, AppendMenuW, BringWindowToTop, CreatePopupMenu,
        CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW,
        EnumWindows, FindWindowW, GetCursorPos, GetClassNameW, GetMessageW, GetWindowTextW,
        GetWindowThreadProcessId, IsIconic, LoadIconW, LoadImageW, PostMessageW, PostQuitMessage,
        RegisterClassW, RegisterWindowMessageW, SetForegroundWindow, SetMenuDefaultItem,
        ShowWindow, TrackPopupMenu, TranslateMessage, ASFW_ANY, CW_USEDEFAULT, HICON,
        IDI_APPLICATION, IMAGE_ICON, LR_DEFAULTSIZE, MF_SEPARATOR, MF_STRING, MSG, SW_RESTORE,
        SW_SHOW, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP, WM_CLOSE, WM_CONTEXTMENU,
        WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WNDCLASSW, WS_OVERLAPPED,
    };

    const TRAY_CLASS_NAME: &str = "CobblemonUpdaterTrayWindowClass";
    const MAIN_WINDOW_TITLE: &str = "方可夢啟動更新器";
    const DAEMON_MUTEX_NAME: &str = r"Local\CobblemonUpdaterTrayDaemonMutex";
    const GUI_MUTEX_NAME: &str = r"Local\CobblemonUpdaterGuiMutex";
    const RUN_KEY_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const RUN_VALUE_NAME: &str = "CobblemonUpdater";
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    const WM_TRAYICON: u32 = WM_APP + 1;
    const WM_TRAY_NOTIFY: u32 = WM_APP + 2;
    const WM_TRAY_TIP: u32 = WM_APP + 3;
    const WM_TRAY_RELOAD: u32 = WM_APP + 4;
    const WM_TRAY_EXIT: u32 = WM_APP + 5;
    const WM_TRAY_TEST_NOTIFY: u32 = WM_APP + 6;
    const WM_TRAY_HID_TIP: u32 = WM_APP + 7;

    const ID_MENU_SHOW: usize = 1001;
    const ID_MENU_CHECK: usize = 1002;
    const ID_MENU_EXIT: usize = 1003;
    const TRAY_ICON_ID: u32 = 1;

    const DEFAULT_TIP: &str = "方可夢啟動更新器 — 背景監測更新中";

    type EvalFn =
        fn(&Manifest, &SelfUpdateCheckResult, Option<&Path>) -> Option<(String, String, String)>;

    enum MonitorCmd {
        Reload,
        CheckNow,
        Stop,
    }

    struct DaemonShared {
        hwnd: isize,
        exe_path: PathBuf,
        interval_mins: AtomicU32,
        stop: AtomicBool,
        cmd_tx: Sender<MonitorCmd>,
        pending_notify: Mutex<VecDeque<(String, String)>>,
        pending_tip: Mutex<Option<String>>,
        taskbar_created_msg: u32,
        hicon_raw: Mutex<isize>,
        owns_icon: AtomicBool,
        last_gui_spawn: Mutex<Option<Instant>>,
    }

    impl DaemonShared {
        fn enqueue_notify(&self, title: &str, body: &str) {
            if self.hwnd == 0 {
                return;
            }
            if let Ok(mut q) = self.pending_notify.lock() {
                q.push_back((title.to_string(), body.to_string()));
            }
            unsafe {
                PostMessageW(self.hwnd as HWND, WM_TRAY_NOTIFY, 0, 0);
            }
        }

        fn set_tooltip(&self, tip: &str) {
            if self.hwnd == 0 {
                return;
            }
            if let Ok(mut slot) = self.pending_tip.lock() {
                *slot = Some(tip.to_string());
            }
            unsafe {
                PostMessageW(self.hwnd as HWND, WM_TRAY_TIP, 0, 0);
            }
        }
    }

    static DAEMON_SHARED: OnceLock<Mutex<Option<Arc<DaemonShared>>>> = OnceLock::new();

    fn shared_slot() -> &'static Mutex<Option<Arc<DaemonShared>>> {
        DAEMON_SHARED.get_or_init(|| Mutex::new(None))
    }

    fn current_shared() -> Option<Arc<DaemonShared>> {
        shared_slot().lock().ok().and_then(|g| g.clone())
    }

    fn to_wide_null(s: &str) -> Vec<u16> {
        OsStr::new(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    pub(super) fn copy_utf16_fixed<const N: usize>(dst: &mut [u16; N], text: &str) {
        dst.fill(0);
        if N == 0 {
            return;
        }
        let max_units = N - 1;
        let mut pos = 0usize;
        let mut buf = [0u16; 2];
        for ch in text.chars() {
            let encoded = ch.encode_utf16(&mut buf);
            if pos + encoded.len() > max_units {
                break;
            }
            for &unit in encoded.iter() {
                dst[pos] = unit;
                pos += 1;
            }
        }
    }

    unsafe extern "system" fn enum_gui_window_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let found = &mut *(lparam as *mut HWND);
        let mut cls_buf = [0u16; 128];
        let cls_len = GetClassNameW(hwnd, cls_buf.as_mut_ptr(), cls_buf.len() as i32);
        if cls_len > 0 {
            let cls = String::from_utf16_lossy(&cls_buf[..cls_len as usize]);
            if cls == TRAY_CLASS_NAME {
                return 1;
            }
        }
        let mut title_buf = [0u16; 128];
        let title_len = GetWindowTextW(hwnd, title_buf.as_mut_ptr(), title_buf.len() as i32);
        if title_len > 0 {
            let title = String::from_utf16_lossy(&title_buf[..title_len as usize]);
            if title == MAIN_WINDOW_TITLE {
                *found = hwnd;
                return 0;
            }
        }
        1
    }

    unsafe fn find_gui_hwnd() -> HWND {
        let mut found: HWND = null_mut();
        EnumWindows(
            Some(enum_gui_window_proc),
            &mut found as *mut HWND as LPARAM,
        );
        found
    }

    unsafe fn find_tray_hwnd() -> HWND {
        let class_w = to_wide_null(TRAY_CLASS_NAME);
        FindWindowW(class_w.as_ptr(), null())
    }

    pub fn focus_existing_gui_window() -> bool {
        unsafe {
            let hwnd = find_gui_hwnd();
            if hwnd.is_null() {
                return false;
            }
            AllowSetForegroundWindow(ASFW_ANY);
            ShowWindow(hwnd, SW_SHOW);
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            }
            BringWindowToTop(hwnd);
            SetForegroundWindow(hwnd);
            true
        }
    }

    pub struct GuiInstanceGuard {
        handle: HANDLE,
    }

    impl Drop for GuiInstanceGuard {
        fn drop(&mut self) {
            if !self.handle.is_null() {
                unsafe {
                    CloseHandle(self.handle);
                }
                self.handle = null_mut();
            }
        }
    }

    pub fn acquire_gui_instance_guard() -> Option<GuiInstanceGuard> {
        let mutex_name_w = to_wide_null(GUI_MUTEX_NAME);
        unsafe {
            let h = CreateMutexW(null(), 0, mutex_name_w.as_ptr());
            if !h.is_null() && GetLastError() == ERROR_ALREADY_EXISTS {
                CloseHandle(h);
                let deadline = Instant::now() + Duration::from_millis(1500);
                while Instant::now() < deadline {
                    if focus_existing_gui_window() {
                        break;
                    }
                    thread::sleep(Duration::from_millis(50));
                }
                return None;
            }
            Some(GuiInstanceGuard { handle: h })
        }
    }

    pub fn is_tray_daemon_running() -> bool {
        unsafe { !find_tray_hwnd().is_null() }
    }

    pub fn notify_tray_reload() {
        unsafe {
            let hwnd = find_tray_hwnd();
            if !hwnd.is_null() {
                PostMessageW(hwnd, WM_TRAY_RELOAD, 0, 0);
            }
        }
    }

    pub fn ensure_tray_daemon(exe_path: &Path, show_hid_tip: bool) -> bool {
        unsafe {
            let hwnd = find_tray_hwnd();
            if !hwnd.is_null() {
                PostMessageW(hwnd, WM_TRAY_RELOAD, 0, 0);
                if show_hid_tip {
                    PostMessageW(hwnd, WM_TRAY_HID_TIP, 0, 0);
                }
                return true;
            }
        }

        let mut cmd = Command::new(exe_path);
        cmd.arg("--tray");
        if show_hid_tip {
            cmd.arg("--hid-tip");
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW);
        if cmd.spawn().is_err() {
            return false;
        }

        let deadline = Instant::now() + Duration::from_millis(1500);
        while Instant::now() < deadline {
            if is_tray_daemon_running() {
                return true;
            }
            thread::sleep(Duration::from_millis(50));
        }
        is_tray_daemon_running()
    }

    pub fn send_tray_test_notification(exe_path: &Path) -> bool {
        if !ensure_tray_daemon(exe_path, false) {
            return false;
        }
        unsafe {
            let hwnd = find_tray_hwnd();
            if hwnd.is_null() {
                return false;
            }
            PostMessageW(hwnd, WM_TRAY_TEST_NOTIFY, 0, 0) != 0
        }
    }

    pub fn stop_tray_daemon() {
        unsafe {
            let hwnd = find_tray_hwnd();
            if hwnd.is_null() {
                return;
            }
            let mut pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, &mut pid);
            let proc_handle: HANDLE = if pid != 0 {
                OpenProcess(PROCESS_SYNCHRONIZE, 0, pid)
            } else {
                null_mut()
            };
            PostMessageW(hwnd, WM_TRAY_EXIT, 0, 0);
            if !proc_handle.is_null() {
                WaitForSingleObject(proc_handle, 3000);
                CloseHandle(proc_handle);
            } else {
                let deadline = Instant::now() + Duration::from_millis(3000);
                while Instant::now() < deadline && !find_tray_hwnd().is_null() {
                    thread::sleep(Duration::from_millis(50));
                }
            }
        }
    }

    fn base_nid(hwnd: HWND, hicon: HICON) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: TRAY_ICON_ID,
            uFlags: 0,
            uCallbackMessage: WM_TRAYICON,
            hIcon: hicon,
            szTip: [0; 128],
            dwState: 0,
            dwStateMask: 0,
            szInfo: [0; 256],
            Anonymous: NOTIFYICONDATAW_0 { uTimeout: 10000 },
            szInfoTitle: [0; 64],
            dwInfoFlags: 0,
            guidItem: windows_sys::core::GUID {
                data1: 0,
                data2: 0,
                data3: 0,
                data4: [0; 8],
            },
            hBalloonIcon: null_mut(),
        }
    }

    unsafe fn add_tray_icon(hwnd: HWND, hicon: HICON, tip: &str) {
        let mut nid = base_nid(hwnd, hicon);
        nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        copy_utf16_fixed(&mut nid.szTip, tip);
        Shell_NotifyIconW(NIM_ADD, &nid);
    }

    unsafe fn update_tray_tip(hwnd: HWND, hicon: HICON, tip: &str) {
        let mut nid = base_nid(hwnd, hicon);
        nid.uFlags = NIF_TIP;
        copy_utf16_fixed(&mut nid.szTip, tip);
        Shell_NotifyIconW(NIM_MODIFY, &nid);
    }

    unsafe fn show_tray_balloon(hwnd: HWND, hicon: HICON, title: &str, body: &str) {
        let mut nid = base_nid(hwnd, hicon);
        nid.uFlags = NIF_INFO;
        copy_utf16_fixed(&mut nid.szInfoTitle, title);
        copy_utf16_fixed(&mut nid.szInfo, body);
        if !hicon.is_null() {
            nid.dwInfoFlags = NIIF_USER | NIIF_LARGE_ICON;
            nid.hBalloonIcon = hicon;
            if Shell_NotifyIconW(NIM_MODIFY, &nid) != 0 {
                return;
            }
            // Fallback for Windows 11 builds that reject custom balloon icons
            nid.dwInfoFlags = NIIF_INFO;
            nid.hBalloonIcon = null_mut();
        } else {
            nid.dwInfoFlags = NIIF_INFO;
        }
        Shell_NotifyIconW(NIM_MODIFY, &nid);
    }

    unsafe fn remove_tray_icon(hwnd: HWND) {
        let nid = base_nid(hwnd, null_mut());
        Shell_NotifyIconW(NIM_DELETE, &nid);
    }

    fn open_or_focus_gui(shared: &DaemonShared) {
        if focus_existing_gui_window() {
            return;
        }
        if let Ok(mut last) = shared.last_gui_spawn.lock() {
            if let Some(t) = *last {
                if t.elapsed() < Duration::from_millis(1500) {
                    return;
                }
            }
            *last = Some(Instant::now());
        }
        let _ = Command::new(&shared.exe_path).arg("--from-tray").spawn();
    }

    fn trigger_exit(hwnd: HWND, shared: &DaemonShared) {
        shared.stop.store(true, Ordering::Release);
        let _ = shared.cmd_tx.send(MonitorCmd::Stop);
        unsafe {
            remove_tray_icon(hwnd);
            let hicon = *shared.hicon_raw.lock().unwrap_or_else(|e| e.into_inner()) as HICON;
            if !hicon.is_null() && shared.owns_icon.swap(false, Ordering::AcqRel) {
                DestroyIcon(hicon);
            }
            *shared.hicon_raw.lock().unwrap_or_else(|e| e.into_inner()) = 0;
            DestroyWindow(hwnd);
            PostQuitMessage(0);
        }
    }

    unsafe fn show_context_menu(hwnd: HWND, shared: &DaemonShared) {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        let show_txt = to_wide_null("顯示更新器視窗");
        let chk_txt = to_wide_null("立即檢查更新");
        let exit_txt = to_wide_null("結束背景常駐");

        AppendMenuW(menu, MF_STRING, ID_MENU_SHOW, show_txt.as_ptr());
        AppendMenuW(menu, MF_STRING, ID_MENU_CHECK, chk_txt.as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, ID_MENU_EXIT, exit_txt.as_ptr());
        SetMenuDefaultItem(menu, ID_MENU_SHOW as u32, 0);

        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RIGHTBUTTON | TPM_NONOTIFY | TPM_RETURNCMD,
            pt.x,
            pt.y,
            0,
            hwnd,
            null(),
        ) as usize;
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);

        match cmd {
            ID_MENU_SHOW => open_or_focus_gui(shared),
            ID_MENU_CHECK => {
                let _ = shared.cmd_tx.send(MonitorCmd::CheckNow);
            }
            ID_MENU_EXIT => trigger_exit(hwnd, shared),
            _ => {}
        }
    }

    unsafe extern "system" fn tray_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if let Some(shared) = current_shared() {
            if shared.taskbar_created_msg != 0 && msg == shared.taskbar_created_msg {
                let hicon = *shared.hicon_raw.lock().unwrap_or_else(|e| e.into_inner()) as HICON;
                add_tray_icon(hwnd, hicon, DEFAULT_TIP);
                return 0;
            }
            match msg {
                WM_TRAYICON => {
                    let event_code = (lparam as u32) & 0xFFFF;
                    match event_code {
                        WM_LBUTTONUP | WM_LBUTTONDBLCLK | NIN_BALLOONUSERCLICK => {
                            open_or_focus_gui(&shared);
                        }
                        WM_RBUTTONUP | WM_CONTEXTMENU => {
                            show_context_menu(hwnd, &shared);
                        }
                        _ => {}
                    }
                    return 0;
                }
                WM_TRAY_NOTIFY => {
                    let items: Vec<(String, String)> = shared
                        .pending_notify
                        .lock()
                        .map(|mut q| q.drain(..).collect())
                        .unwrap_or_default();
                    let hicon =
                        *shared.hicon_raw.lock().unwrap_or_else(|e| e.into_inner()) as HICON;
                    for (title, body) in items {
                        show_tray_balloon(hwnd, hicon, &title, &body);
                    }
                    return 0;
                }
                WM_TRAY_TIP => {
                    let tip = shared
                        .pending_tip
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .take();
                    if let Some(t) = tip {
                        let hicon =
                            *shared.hicon_raw.lock().unwrap_or_else(|e| e.into_inner()) as HICON;
                        update_tray_tip(hwnd, hicon, &t);
                    }
                    return 0;
                }
                WM_TRAY_RELOAD => {
                    let _ = shared.cmd_tx.send(MonitorCmd::Reload);
                    return 0;
                }
                WM_TRAY_TEST_NOTIFY => {
                    let hicon =
                        *shared.hicon_raw.lock().unwrap_or_else(|e| e.into_inner()) as HICON;
                    show_tray_balloon(
                        hwnd,
                        hicon,
                        "方可夢啟動更新器 — 測試通知",
                        "桌面通知運作正常！有新補丁時會自動提醒你，點擊通知即可打開更新器。",
                    );
                    return 0;
                }
                WM_TRAY_HID_TIP => {
                    let s = load_client_settings(&default_client_settings_path());
                    let mins = s.check_interval_mins.max(1);
                    shared.interval_mins.store(mins, Ordering::Relaxed);
                    let hicon =
                        *shared.hicon_raw.lock().unwrap_or_else(|e| e.into_inner()) as HICON;
                    let body = if s.bg_notify_enabled {
                        format!("將每 {mins} 分鐘背景檢查新補丁；右鍵系統匣圖示可結束背景常駐。")
                    } else {
                        "目前已關閉背景檢查；右鍵系統匣圖示可開啟視窗或結束背景常駐。".to_string()
                    };
                    show_tray_balloon(hwnd, hicon, "方可夢啟動更新器已縮到系統匣", &body);
                    return 0;
                }
                WM_TRAY_EXIT | WM_CLOSE => {
                    trigger_exit(hwnd, &shared);
                    return 0;
                }
                _ => {}
            }
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    fn resolve_daemon_version_dir(exe_path: &Path, game_dir: &str) -> Option<PathBuf> {
        let from_exe = exe_path.parent().and_then(resolve_version_dir);
        if from_exe.is_some() {
            return from_exe;
        }
        if !game_dir.is_empty() {
            return resolve_version_dir(Path::new(game_dir));
        }
        None
    }

    struct MonitorContext {
        settings_path: PathBuf,
        app_version: &'static str,
        user_agent: &'static str,
        eval_fn: EvalFn,
        enabled: bool,
        interval_mins: u32,
        last_seen_tag: String,
        last_notified_tag: String,
        vdir: Option<PathBuf>,
    }

    fn perform_poll_check(shared: &DaemonShared, ctx: &mut MonitorContext, forced: bool) {
        let now_hm = Local::now().format("%H:%M").to_string();
        let vdir = ctx.vdir.as_deref();
        let local_tag = vdir
            .map(|d| load_updater_state(d).installed_tag)
            .unwrap_or_default();

        // Fast zero-body HEAD redirect check when not forced.
        if !forced {
            if let Ok(remote_tag) = fetch_latest_release_tag_via_redirect(ctx.user_agent, 10) {
                let unchanged_tag = !ctx.last_seen_tag.is_empty()
                    && remote_tag.eq_ignore_ascii_case(&ctx.last_seen_tag);
                let already_handled = vdir.is_none()
                    || local_tag.eq_ignore_ascii_case(&remote_tag)
                    || ctx
                        .last_notified_tag
                        .eq_ignore_ascii_case(&format!("patch:{remote_tag}"));
                if unchanged_tag && already_handled {
                    let label = if local_tag.eq_ignore_ascii_case(&remote_tag) {
                        format!("方可夢啟動更新器 — 已是最新 ({remote_tag} · {now_hm})")
                    } else {
                        format!("方可夢啟動更新器 — 有新版本 {remote_tag}（{now_hm} 檢查）")
                    };
                    shared.set_tooltip(&label);
                    return;
                }
            }
        }

        let raw = match fetch_manifest_json(ctx.user_agent, 20) {
            Ok(r) => r,
            Err(_) => {
                if forced {
                    shared.enqueue_notify(
                        "方可夢啟動更新器 — 檢查失敗",
                        "暫時無法連線至 GitHub 檢查更新，請稍後再試。",
                    );
                }
                return;
            }
        };
        let manifest: Manifest = match serde_json::from_str::<Manifest>(&raw) {
            Ok(m) if !m.tag.is_empty() => m,
            _ => return,
        };
        ctx.last_seen_tag = manifest.tag.clone();

        let self_upd =
            check_self_update(manifest.updater_exe.as_ref(), &shared.exe_path, ctx.app_version);
        match (ctx.eval_fn)(&manifest, &self_upd, vdir) {
            Some((key, title, body)) => {
                let should_notify = ctx.last_notified_tag != key || forced;
                if should_notify {
                    ctx.last_notified_tag = key.clone();
                    let mut disk = load_client_settings(&ctx.settings_path);
                    disk.last_notified_tag = key;
                    let _ = save_client_settings(&ctx.settings_path, &disk);
                    shared.enqueue_notify(&title, &body);
                }
                shared.set_tooltip(&format!(
                    "方可夢啟動更新器 — 有新版本 {}（{now_hm} 檢查）",
                    manifest.tag
                ));
            }
            None => {
                shared.set_tooltip(&format!(
                    "方可夢啟動更新器 — 已是最新 ({} · {now_hm})",
                    manifest.tag
                ));
                if forced {
                    shared.enqueue_notify(
                        "方可夢啟動更新器 — 已是最新版本",
                        &format!("目前版本已是最新 ({})，無須更新。", manifest.tag),
                    );
                }
            }
        }
    }

    pub fn run_tray_daemon(
        app_version: &'static str,
        user_agent: &'static str,
        show_hid_tip: bool,
        eval_fn: EvalFn,
    ) -> Result<()> {
        let exe_path = std::env::current_exe().unwrap_or_default();
        let mutex_name_w = to_wide_null(DAEMON_MUTEX_NAME);
        let mutex_handle: HANDLE = unsafe {
            let h = CreateMutexW(null(), 0, mutex_name_w.as_ptr());
            if !h.is_null() && GetLastError() == ERROR_ALREADY_EXISTS {
                CloseHandle(h);
                if show_hid_tip {
                    let existing = find_tray_hwnd();
                    if !existing.is_null() {
                        PostMessageW(existing, WM_TRAY_HID_TIP, 0, 0);
                    }
                }
                return Ok(());
            }
            h
        };

        if is_tray_daemon_running() {
            if show_hid_tip {
                unsafe {
                    let existing = find_tray_hwnd();
                    if !existing.is_null() {
                        PostMessageW(existing, WM_TRAY_HID_TIP, 0, 0);
                    }
                }
            }
            if !mutex_handle.is_null() {
                unsafe {
                    CloseHandle(mutex_handle);
                }
            }
            return Ok(());
        }

        let settings_path = default_client_settings_path();
        let initial_settings = load_client_settings(&settings_path);
        let initial_interval = initial_settings.check_interval_mins.max(1);

        let (cmd_tx, cmd_rx) = mpsc::channel::<MonitorCmd>();

        unsafe {
            let hinstance = GetModuleHandleW(null());
            let class_w = to_wide_null(TRAY_CLASS_NAME);
            let wc = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(tray_wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinstance,
                hIcon: null_mut(),
                hCursor: null_mut(),
                hbrBackground: null_mut(),
                lpszMenuName: null(),
                lpszClassName: class_w.as_ptr(),
            };
            RegisterClassW(&wc);

            let taskbar_msg_name = to_wide_null("TaskbarCreated");
            let taskbar_created_msg = RegisterWindowMessageW(taskbar_msg_name.as_ptr());

            #[allow(clippy::manual_dangling_ptr)]
            let loaded_icon = LoadImageW(
                hinstance,
                1usize as *const u16,
                IMAGE_ICON,
                0,
                0,
                LR_DEFAULTSIZE,
            ) as HICON;
            let owns_icon = !loaded_icon.is_null();
            let hicon = if owns_icon {
                loaded_icon
            } else {
                LoadIconW(null_mut(), IDI_APPLICATION)
            };

            let title_w = to_wide_null("CobblemonUpdaterTray");
            let hwnd = CreateWindowExW(
                0,
                class_w.as_ptr(),
                title_w.as_ptr(),
                WS_OVERLAPPED,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                0,
                0,
                null_mut(),
                null_mut(),
                hinstance,
                null(),
            );
            if hwnd.is_null() {
                if owns_icon {
                    DestroyIcon(hicon);
                }
                if !mutex_handle.is_null() {
                    CloseHandle(mutex_handle);
                }
                bail!("無法建立系統匣訊息視窗");
            }

            let shared = Arc::new(DaemonShared {
                hwnd: hwnd as isize,
                exe_path: exe_path.clone(),
                interval_mins: AtomicU32::new(initial_interval),
                stop: AtomicBool::new(false),
                cmd_tx,
                pending_notify: Mutex::new(VecDeque::new()),
                pending_tip: Mutex::new(None),
                taskbar_created_msg,
                hicon_raw: Mutex::new(hicon as isize),
                owns_icon: AtomicBool::new(owns_icon),
                last_gui_spawn: Mutex::new(None),
            });
            if let Ok(mut slot) = shared_slot().lock() {
                *slot = Some(shared.clone());
            }

            add_tray_icon(hwnd, hicon, DEFAULT_TIP);
            if show_hid_tip {
                let body = format!(
                    "將每 {initial_interval} 分鐘背景檢查新補丁；右鍵系統匣圖示可完全結束。"
                );
                show_tray_balloon(hwnd, hicon, "方可夢啟動更新器已縮到系統匣", &body);
            }

            let mon_shared = shared.clone();
            let mut mon_ctx = MonitorContext {
                settings_path,
                app_version,
                user_agent,
                eval_fn,
                enabled: initial_settings.bg_notify_enabled,
                interval_mins: initial_interval,
                last_seen_tag: String::new(),
                last_notified_tag: initial_settings.last_notified_tag,
                vdir: resolve_daemon_version_dir(&mon_shared.exe_path, &initial_settings.game_dir),
            };
            let mon_thread = thread::spawn(move || {
                let mut initial_wait = true;
                let mut deadline = Instant::now() + Duration::from_secs(5);

                loop {
                    if mon_shared.stop.load(Ordering::Acquire) {
                        break;
                    }
                    let wait = deadline.saturating_duration_since(Instant::now());
                    match cmd_rx.recv_timeout(wait) {
                        Ok(MonitorCmd::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                        Ok(MonitorCmd::Reload) => {
                            let s = load_client_settings(&mon_ctx.settings_path);
                            mon_ctx.enabled = s.bg_notify_enabled;
                            let new_interval = s.check_interval_mins.max(1);
                            let interval_changed = new_interval != mon_ctx.interval_mins;
                            mon_ctx.interval_mins = new_interval;
                            mon_shared
                                .interval_mins
                                .store(mon_ctx.interval_mins, Ordering::Relaxed);
                            mon_ctx.last_notified_tag = s.last_notified_tag;
                            mon_ctx.vdir =
                                resolve_daemon_version_dir(&mon_shared.exe_path, &s.game_dir);
                            if interval_changed && !initial_wait {
                                deadline = Instant::now()
                                    + Duration::from_secs(mon_ctx.interval_mins as u64 * 60);
                            }
                        }
                        Ok(MonitorCmd::CheckNow) => {
                            perform_poll_check(&mon_shared, &mut mon_ctx, true);
                            initial_wait = false;
                            deadline = Instant::now()
                                + Duration::from_secs(mon_ctx.interval_mins as u64 * 60);
                        }
                        Err(RecvTimeoutError::Timeout) => {
                            if mon_ctx.enabled {
                                perform_poll_check(&mon_shared, &mut mon_ctx, false);
                            }
                            initial_wait = false;
                            deadline = Instant::now()
                                + Duration::from_secs(mon_ctx.interval_mins as u64 * 60);
                        }
                    }
                }
            });

            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            shared.stop.store(true, Ordering::Release);
            let _ = shared.cmd_tx.send(MonitorCmd::Stop);
            let _ = mon_thread.join();

            if let Ok(mut slot) = shared_slot().lock() {
                *slot = None;
            }
            if !mutex_handle.is_null() {
                CloseHandle(mutex_handle);
            }
        }
        Ok(())
    }

    pub fn set_launch_on_startup(enabled: bool, exe_path: &Path) -> Result<()> {
        let key_w = to_wide_null(RUN_KEY_PATH);
        let val_name_w = to_wide_null(RUN_VALUE_NAME);
        unsafe {
            let mut hkey: HKEY = null_mut();
            let status = RegCreateKeyW(HKEY_CURRENT_USER, key_w.as_ptr(), &mut hkey);
            if status != ERROR_SUCCESS {
                bail!("無法開啟開機啟動登錄檔機碼（錯誤碼 {status}）");
            }

            let op_res = if enabled {
                let cmd = format!("\"{}\" --tray", exe_path.display());
                let data_w = to_wide_null(&cmd);
                let byte_len = (data_w.len() * std::mem::size_of::<u16>()) as u32;
                let st = RegSetValueExW(
                    hkey,
                    val_name_w.as_ptr(),
                    0,
                    REG_SZ,
                    data_w.as_ptr() as *const u8,
                    byte_len,
                );
                if st != ERROR_SUCCESS {
                    Err(anyhow::anyhow!("寫入開機啟動項目失敗（錯誤碼 {st}）"))
                } else {
                    Ok(())
                }
            } else {
                let st = RegDeleteValueW(hkey, val_name_w.as_ptr());
                if st != ERROR_SUCCESS && st != ERROR_FILE_NOT_FOUND {
                    Err(anyhow::anyhow!("移除開機啟動項目失敗（錯誤碼 {st}）"))
                } else {
                    Ok(())
                }
            };

            RegCloseKey(hkey);
            op_res
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use anyhow::Result;
    use cobblemon_core::schema::{Manifest, SelfUpdateCheckResult};
    use std::path::Path;

    type EvalFn =
        fn(&Manifest, &SelfUpdateCheckResult, Option<&Path>) -> Option<(String, String, String)>;

    pub fn focus_existing_gui_window() -> bool {
        false
    }

    pub struct GuiInstanceGuard;

    pub fn acquire_gui_instance_guard() -> Option<GuiInstanceGuard> {
        Some(GuiInstanceGuard)
    }

    pub fn is_tray_daemon_running() -> bool {
        false
    }

    pub fn ensure_tray_daemon(_exe_path: &Path, _show_hid_tip: bool) -> bool {
        false
    }

    pub fn notify_tray_reload() {}

    pub fn send_tray_test_notification(_exe_path: &Path) -> bool {
        false
    }

    pub fn stop_tray_daemon() {}

    pub fn set_launch_on_startup(_enabled: bool, _exe_path: &Path) -> Result<()> {
        Ok(())
    }

    pub fn run_tray_daemon(
        _app_version: &'static str,
        _user_agent: &'static str,
        _show_hid_tip: bool,
        _eval_fn: EvalFn,
    ) -> Result<()> {
        Ok(())
    }
}

pub use platform::{
    acquire_gui_instance_guard, ensure_tray_daemon, is_tray_daemon_running, notify_tray_reload,
    run_tray_daemon, send_tray_test_notification, set_launch_on_startup, stop_tray_daemon,
};

#[cfg(all(test, windows))]
mod tests {
    use super::platform::copy_utf16_fixed;

    #[test]
    fn copy_utf16_fixed_does_not_split_surrogate_pair() {
        // 'a' (1 unit) + '😀' (2 units) -> buffer of 3 units (max_units=2) must NOT emit half surrogate
        let mut buf = [0u16; 3];
        copy_utf16_fixed(&mut buf, "a😀b");
        assert_eq!(buf, [b'a' as u16, 0, 0]);

        // Buffer of 4 units (max_units=3) fits 'a' + full '😀' + null
        let mut buf4 = [0u16; 4];
        copy_utf16_fixed(&mut buf4, "a😀b");
        assert_eq!(String::from_utf16(&buf4[..3]).unwrap(), "a😀");
        assert_eq!(buf4[3], 0);
    }
}
