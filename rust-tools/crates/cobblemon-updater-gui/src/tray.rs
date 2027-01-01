#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayEvent {
    ShowWindow,
    CheckNow,
    Exit,
}

#[cfg(windows)]
mod platform {
    use super::TrayEvent;
    use anyhow::{bail, Result};
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use std::ptr::{null, null_mut};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::Sender;
    use std::sync::{Arc, Mutex, OnceLock};
    use std::thread::{self, JoinHandle};
    use windows_sys::Win32::Foundation::{
        ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, HWND, LPARAM, LRESULT, POINT, WPARAM,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyW, RegDeleteValueW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        REG_SZ,
    };
    use windows_sys::Win32::UI::Shell::{
        Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIIF_LARGE_ICON,
        NIIF_USER, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIN_BALLOONUSERCLICK, NOTIFYICONDATAW,
        NOTIFYICONDATAW_0,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu,
        DestroyWindow, DispatchMessageW, FindWindowW, GetCursorPos, GetMessageW, LoadIconW,
        LoadImageW, PostMessageW, PostQuitMessage, RegisterClassW, RegisterWindowMessageW,
        SetForegroundWindow, SetMenuDefaultItem, TrackPopupMenu, TranslateMessage, CW_USEDEFAULT,
        HICON, IDI_APPLICATION, IMAGE_ICON, LR_DEFAULTSIZE, MF_SEPARATOR, MF_STRING, MSG,
        TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP, WM_CLOSE, WM_CONTEXTMENU,
        WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WNDCLASSW, WS_OVERLAPPED,
    };

    const TRAY_CLASS_NAME: &str = "CobblemonUpdaterTrayWindowClass";
    const RUN_KEY_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const RUN_VALUE_NAME: &str = "CobblemonUpdater";

    const WM_TRAYICON: u32 = WM_APP + 1;
    const WM_TRAY_NOTIFY: u32 = WM_APP + 2;
    const WM_TRAY_TIP: u32 = WM_APP + 3;
    const WM_TRAY_WAKE: u32 = WM_APP + 4;
    const WM_TRAY_EXIT: u32 = WM_APP + 5;

    const ID_MENU_SHOW: usize = 1001;
    const ID_MENU_CHECK: usize = 1002;
    const ID_MENU_EXIT: usize = 1003;
    const TRAY_ICON_ID: u32 = 1;

    struct TrayShared {
        event_tx: Sender<TrayEvent>,
        egui_ctx: egui::Context,
        allow_exit_flag: Arc<AtomicBool>,
        check_now_flag: Arc<AtomicBool>,
        pending_notify: Mutex<Option<(String, String)>>,
        pending_tip: Mutex<Option<String>>,
        taskbar_created_msg: u32,
        hicon_raw: Mutex<isize>,
        owns_icon: AtomicBool,
    }

    static TRAY_SHARED: OnceLock<Mutex<Option<Arc<TrayShared>>>> = OnceLock::new();

    fn shared_slot() -> &'static Mutex<Option<Arc<TrayShared>>> {
        TRAY_SHARED.get_or_init(|| Mutex::new(None))
    }

    fn current_shared() -> Option<Arc<TrayShared>> {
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
        } else {
            nid.dwInfoFlags = NIIF_INFO;
        }
        Shell_NotifyIconW(NIM_MODIFY, &nid);
    }

    unsafe fn remove_tray_icon(hwnd: HWND) {
        let nid = base_nid(hwnd, null_mut());
        Shell_NotifyIconW(NIM_DELETE, &nid);
    }

    unsafe fn show_context_menu(hwnd: HWND, shared: &TrayShared) {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        let show_txt = to_wide_null("顯示更新器視窗");
        let chk_txt = to_wide_null("立即檢查更新");
        let exit_txt = to_wide_null("結束更新器");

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

        let evt = match cmd {
            ID_MENU_SHOW => Some(TrayEvent::ShowWindow),
            ID_MENU_CHECK => Some(TrayEvent::CheckNow),
            ID_MENU_EXIT => Some(TrayEvent::Exit),
            _ => None,
        };
        if let Some(ev) = evt {
            match ev {
                TrayEvent::ShowWindow => {
                    shared
                        .egui_ctx
                        .send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    shared
                        .egui_ctx
                        .send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    shared
                        .egui_ctx
                        .send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                TrayEvent::CheckNow => {
                    shared.check_now_flag.store(true, Ordering::Release);
                }
                TrayEvent::Exit => {
                    shared.allow_exit_flag.store(true, Ordering::Release);
                    shared
                        .egui_ctx
                        .send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    shared
                        .egui_ctx
                        .send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            let _ = shared.event_tx.send(ev);
            shared.egui_ctx.request_repaint();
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
                add_tray_icon(hwnd, hicon, "方可夢啟動更新器 — 背景監測更新中");
                return 0;
            }
            match msg {
                WM_TRAYICON => {
                    let event_code = (lparam as u32) & 0xFFFF;
                    match event_code {
                        WM_LBUTTONUP | WM_LBUTTONDBLCLK | NIN_BALLOONUSERCLICK => {
                            let _ = shared.event_tx.send(TrayEvent::ShowWindow);
                            shared
                                .egui_ctx
                                .send_viewport_cmd(egui::ViewportCommand::Visible(true));
                            shared
                                .egui_ctx
                                .send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                            shared
                                .egui_ctx
                                .send_viewport_cmd(egui::ViewportCommand::Focus);
                            shared.egui_ctx.request_repaint();
                        }
                        WM_RBUTTONUP | WM_CONTEXTMENU => {
                            show_context_menu(hwnd, &shared);
                        }
                        _ => {}
                    }
                    return 0;
                }
                WM_TRAY_WAKE => {
                    let _ = shared.event_tx.send(TrayEvent::ShowWindow);
                    shared
                        .egui_ctx
                        .send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    shared
                        .egui_ctx
                        .send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    shared
                        .egui_ctx
                        .send_viewport_cmd(egui::ViewportCommand::Focus);
                    shared.egui_ctx.request_repaint();
                    return 0;
                }
                WM_TRAY_NOTIFY => {
                    let payload = shared
                        .pending_notify
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .take();
                    if let Some((title, body)) = payload {
                        let hicon =
                            *shared.hicon_raw.lock().unwrap_or_else(|e| e.into_inner()) as HICON;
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
                WM_TRAY_EXIT | WM_CLOSE => {
                    remove_tray_icon(hwnd);
                    let hicon =
                        *shared.hicon_raw.lock().unwrap_or_else(|e| e.into_inner()) as HICON;
                    if !hicon.is_null() && shared.owns_icon.swap(false, Ordering::AcqRel) {
                        DestroyIcon(hicon);
                    }
                    *shared.hicon_raw.lock().unwrap_or_else(|e| e.into_inner()) = 0;
                    DestroyWindow(hwnd);
                    PostQuitMessage(0);
                    return 0;
                }
                _ => {}
            }
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    pub fn try_wake_existing_instance() -> bool {
        let class_w = to_wide_null(TRAY_CLASS_NAME);
        unsafe {
            let hwnd = FindWindowW(class_w.as_ptr(), null());
            if !hwnd.is_null() {
                PostMessageW(hwnd, WM_TRAY_WAKE, 0, 0);
                return true;
            }
        }
        false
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

    #[derive(Clone)]
    pub struct TrayHandle {
        inner: Arc<TrayHandleInner>,
    }

    struct TrayHandleInner {
        hwnd: isize,
        shared: Arc<TrayShared>,
        thread: Mutex<Option<JoinHandle<()>>>,
        shut_down: AtomicBool,
    }

    impl TrayHandle {
        pub fn notify(&self, title: &str, body: &str) {
            if self.inner.shut_down.load(Ordering::Acquire) {
                return;
            }
            if let Ok(mut slot) = self.inner.shared.pending_notify.lock() {
                *slot = Some((title.to_string(), body.to_string()));
            }
            unsafe {
                PostMessageW(self.inner.hwnd as HWND, WM_TRAY_NOTIFY, 0, 0);
            }
        }

        pub fn set_tooltip(&self, tip: &str) {
            if self.inner.shut_down.load(Ordering::Acquire) {
                return;
            }
            if let Ok(mut slot) = self.inner.shared.pending_tip.lock() {
                *slot = Some(tip.to_string());
            }
            unsafe {
                PostMessageW(self.inner.hwnd as HWND, WM_TRAY_TIP, 0, 0);
            }
        }

        pub fn shutdown(&self) {
            if self.inner.shut_down.swap(true, Ordering::AcqRel) {
                return;
            }
            unsafe {
                PostMessageW(self.inner.hwnd as HWND, WM_TRAY_EXIT, 0, 0);
            }
            if let Ok(mut g) = self.inner.thread.lock() {
                if let Some(jh) = g.take() {
                    let _ = jh.join();
                }
            }
            if let Ok(mut slot) = shared_slot().lock() {
                *slot = None;
            }
        }
    }

    impl Drop for TrayHandleInner {
        fn drop(&mut self) {
            if self.shut_down.swap(true, Ordering::AcqRel) {
                return;
            }
            unsafe {
                PostMessageW(self.hwnd as HWND, WM_TRAY_EXIT, 0, 0);
            }
            if let Ok(mut g) = self.thread.lock() {
                if let Some(jh) = g.take() {
                    let _ = jh.join();
                }
            }
            if let Ok(mut slot) = shared_slot().lock() {
                *slot = None;
            }
        }
    }

    pub fn start_tray(
        event_tx: Sender<TrayEvent>,
        egui_ctx: egui::Context,
        allow_exit_flag: Arc<AtomicBool>,
        check_now_flag: Arc<AtomicBool>,
    ) -> Option<TrayHandle> {
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Option<(isize, Arc<TrayShared>)>>();

        let jh = thread::spawn(move || unsafe {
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

            let shared = Arc::new(TrayShared {
                event_tx,
                egui_ctx,
                allow_exit_flag,
                check_now_flag,
                pending_notify: Mutex::new(None),
                pending_tip: Mutex::new(None),
                taskbar_created_msg,
                hicon_raw: Mutex::new(hicon as isize),
                owns_icon: AtomicBool::new(owns_icon),
            });
            if let Ok(mut slot) = shared_slot().lock() {
                *slot = Some(shared.clone());
            }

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
                if owns_icon && shared.owns_icon.swap(false, Ordering::AcqRel) {
                    DestroyIcon(hicon);
                }
                if let Ok(mut slot) = shared_slot().lock() {
                    *slot = None;
                }
                let _ = ready_tx.send(None);
                return;
            }

            add_tray_icon(hwnd, hicon, "方可夢啟動更新器 — 背景監測更新中");
            let _ = ready_tx.send(Some((hwnd as isize, shared)));

            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        });

        match ready_rx.recv().ok().flatten() {
            Some((hwnd, shared)) => Some(TrayHandle {
                inner: Arc::new(TrayHandleInner {
                    hwnd,
                    shared,
                    thread: Mutex::new(Some(jh)),
                    shut_down: AtomicBool::new(false),
                }),
            }),
            None => {
                let _ = jh.join();
                None
            }
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use super::TrayEvent;
    use anyhow::Result;
    use std::path::Path;
    use std::sync::atomic::AtomicBool;
    use std::sync::mpsc::Sender;
    use std::sync::Arc;

    #[derive(Clone)]
    pub struct TrayHandle;

    impl TrayHandle {
        pub fn notify(&self, _title: &str, _body: &str) {}
        pub fn set_tooltip(&self, _tip: &str) {}
        pub fn shutdown(&self) {}
    }

    pub fn try_wake_existing_instance() -> bool {
        false
    }

    pub fn set_launch_on_startup(_enabled: bool, _exe_path: &Path) -> Result<()> {
        Ok(())
    }

    pub fn start_tray(
        _event_tx: Sender<TrayEvent>,
        _egui_ctx: egui::Context,
        _allow_exit_flag: Arc<AtomicBool>,
        _check_now_flag: Arc<AtomicBool>,
    ) -> Option<TrayHandle> {
        None
    }
}

pub use platform::{set_launch_on_startup, start_tray, try_wake_existing_instance, TrayHandle};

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
