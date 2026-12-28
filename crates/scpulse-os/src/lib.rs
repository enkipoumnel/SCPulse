pub mod autostart;
pub mod discord;
#[cfg(windows)]
pub mod duck;
#[cfg(windows)]
pub mod hotkeys;
#[cfg(windows)]
pub mod osd;
#[cfg(windows)]
pub mod smtc;
#[cfg(windows)]
pub mod tray;

use scpulse_core::{AppConfig, CoreEvent, PlayerCommand, UiWindowCommand};
use tokio::sync::{broadcast, mpsc};

#[cfg(windows)]
mod platform {
    use super::*;
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::ptr::{null, null_mut};
    use std::sync::{Arc, Mutex};
    use tracing::info;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowW, GetMessageW,
        PostMessageW, PostQuitMessage, RegisterClassW, TranslateMessage, MSG, WM_APP, WM_COMMAND,
        WM_HOTKEY, WM_LBUTTONUP, WM_RBUTTONUP, WNDCLASSW,
    };

    const WM_CORE_EVENT_WAKE: u32 = WM_APP + 100;
    const WM_OS_SHUTDOWN: u32 = WM_APP + 101;

    struct Win32HostState {
        cmd_tx: mpsc::UnboundedSender<PlayerCommand>,
        ui_tx: Option<mpsc::UnboundedSender<UiWindowCommand>>,
        tray: tray::SystemTray,
        osd: Option<osd::OsdToastWindow>,
        smtc: Option<smtc::SmtcBridge>,
        pending_events: Arc<Mutex<VecDeque<CoreEvent>>>,
        now_playing_label: String,
        last_title: String,
        last_subtitle: String,
        last_liked: bool,
    }

    thread_local! {
        static HOST_STATE: RefCell<Option<Win32HostState>> = const { RefCell::new(None) };
    }

    /// Handle to cleanly stop all Windows OS integrations (Tray, Hotkeys, SMTC, OSD) on exit.
    pub struct OsIntegrationGuard {
        host_hwnd: usize,
    }

    impl OsIntegrationGuard {
        pub fn shutdown(&self) {
            if self.host_hwnd != 0 {
                // SAFETY: Win32 calls on handles owned by this module; see surrounding invariants.
                unsafe {
                    PostMessageW(self.host_hwnd as HWND, WM_OS_SHUTDOWN, 0, 0);
                }
            }
        }
    }

    impl Drop for OsIntegrationGuard {
        fn drop(&mut self) {
            self.shutdown();
        }
    }

    /// Acquires a per-session Win32 Named Mutex so two SCPulse processes can never race on
    /// startup and open duplicate windows. If another instance is already running, optionally
    /// asks it to reopen & focus its window and returns `true` so the new process exits cleanly.
    pub fn focus_existing_instance(focus_if_running: bool) -> bool {
        use std::sync::atomic::{AtomicUsize, Ordering};
        extern "system" {
            fn CreateMutexW(
                lp_mutex_attributes: *const core::ffi::c_void,
                b_initial_owner: i32,
                lp_name: *const u16,
            ) -> isize;
            fn GetLastError() -> u32;
        }
        const ERROR_ALREADY_EXISTS: u32 = 183;
        static MUTEX_HANDLE: AtomicUsize = AtomicUsize::new(0);

        let mutex_name = to_wide("Local\\SCPulse_SingleInstance_Mutex_v1");
        let class_name = to_wide("SCPulseHostClass");

        // SAFETY: `mutex_name` and `class_name` are valid NUL-terminated UTF-16 strings;
        // `CreateMutexW`, `GetLastError`, `FindWindowW`, and `PostMessageW` are thread-safe Win32 APIs.
        unsafe {
            let handle = CreateMutexW(null(), 0, mutex_name.as_ptr());
            let already_exists = GetLastError() == ERROR_ALREADY_EXISTS;
            if !already_exists && handle != 0 {
                MUTEX_HANDLE.store(handle as usize, Ordering::Relaxed);
                return false;
            }
            if focus_if_running {
                // Retry briefly in case the primary instance is still initializing its host window
                for _ in 0..10 {
                    let existing = FindWindowW(class_name.as_ptr(), null());
                    if !existing.is_null() {
                        PostMessageW(existing, WM_COMMAND, tray::MENU_OPEN_UI, 0);
                        return true;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
            }
            already_exists
        }
    }

    pub fn spawn_os_integrations(
        config: AppConfig,
        cmd_tx: mpsc::UnboundedSender<PlayerCommand>,
        mut event_rx: broadcast::Receiver<CoreEvent>,
        ui_tx: Option<mpsc::UnboundedSender<UiWindowCommand>>,
    ) -> OsIntegrationGuard {
        discord::spawn_discord_rpc(event_rx.resubscribe(), config.discord_rpc_enabled);

        let pending_events: Arc<Mutex<VecDeque<CoreEvent>>> = Arc::new(Mutex::new(VecDeque::new()));
        let pending_for_thread = pending_events.clone();
        let (hwnd_tx, hwnd_rx) = std::sync::mpsc::sync_channel::<usize>(1);

        let spawn_res = std::thread::Builder::new()
            .name("scpulse-win32".into())
            // SAFETY: Win32 calls on handles owned by this module; see surrounding invariants.
            .spawn(move || unsafe {
                let hinstance = GetModuleHandleW(null());
                let class_name = to_wide("SCPulseHostClass");

                let wc = WNDCLASSW {
                    style: 0,
                    lpfnWndProc: Some(host_wnd_proc),
                    cbClsExtra: 0,
                    cbWndExtra: 0,
                    hInstance: hinstance,
                    hIcon: null_mut(),
                    hCursor: null_mut(),
                    hbrBackground: null_mut(),
                    lpszMenuName: null(),
                    lpszClassName: class_name.as_ptr(),
                };
                RegisterClassW(&wc);

                let hwnd = CreateWindowExW(
                    0,
                    class_name.as_ptr(),
                    to_wide("SCPulse Host").as_ptr(),
                    0,
                    0,
                    0,
                    0,
                    0,
                    null_mut(),
                    null_mut(),
                    hinstance,
                    null(),
                );

                let _ = hwnd_tx.send(hwnd as usize);
                if hwnd.is_null() {
                    return;
                }

                let registered_hotkeys = hotkeys::register_all_hotkeys(hwnd, &config.hotkeys);
                let tray = tray::SystemTray::create(hwnd);
                let osd = if config.osd_enabled {
                    osd::OsdToastWindow::create(config.osd_corner, config.osd_duration_ms)
                } else {
                    None
                };
                let smtc = smtc::SmtcBridge::try_new(hwnd, cmd_tx.clone());

                HOST_STATE.with(|cell| {
                    *cell.borrow_mut() = Some(Win32HostState {
                        cmd_tx,
                        ui_tx,
                        tray,
                        osd,
                        smtc,
                        pending_events: pending_for_thread,
                        now_playing_label: "SCPulse — Idle".to_string(),
                        last_title: "SCPulse Ready".to_string(),
                        last_subtitle: "Ctrl+Alt+Space to Play/Pause".to_string(),
                        last_liked: false,
                    });
                });

                info!(
                    "Win32 gaming integrations active (Tray + Hotkeys + SMTC + Click-Through OSD)"
                );

                // SAFETY: plain-old-data Win32 struct; the all-zero bit pattern is valid.
                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }

                hotkeys::unregister_all_hotkeys(hwnd, &registered_hotkeys);
                HOST_STATE.with(|cell| {
                    if let Some(state) = cell.borrow_mut().take() {
                        if let Some(osd_win) = &state.osd {
                            osd_win.destroy();
                        }
                        state.tray.destroy();
                    }
                });
                DestroyWindow(hwnd);
            });
        if let Err(err) = spawn_res {
            tracing::warn!("Failed to spawn Win32 OS integration thread: {err}");
        }

        let host_hwnd = hwnd_rx.recv().unwrap_or(0);

        if host_hwnd != 0 {
            tokio::spawn(async move {
                loop {
                    match event_rx.recv().await {
                        Ok(ev) => {
                            if !matches!(
                                ev,
                                CoreEvent::StateChanged(_)
                                    | CoreEvent::ConfigUpdated(_)
                                    | CoreEvent::TrackStarted(_)
                                    | CoreEvent::ShowOsdToast { .. }
                            ) {
                                continue;
                            }
                            if let Ok(mut q) = pending_events.lock() {
                                q.push_back(ev);
                            }
                            // SAFETY: `host_hwnd` is a valid HWND created on the Win32 thread;
                            // `PostMessageW` is thread-safe and returns an error if the window closed.
                            // SAFETY: Win32 calls on handles owned by this module; see surrounding invariants.
                            unsafe {
                                PostMessageW(host_hwnd as HWND, WM_CORE_EVENT_WAKE, 0, 0);
                            }
                        }
                        Err(broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(broadcast::error::RecvError::Closed) => {
                            // SAFETY: Same valid `host_hwnd`; signals the Win32 message loop to exit.
                            unsafe {
                                PostMessageW(host_hwnd as HWND, WM_OS_SHUTDOWN, 0, 0);
                            }
                            break;
                        }
                    }
                }
            });
        }

        OsIntegrationGuard { host_hwnd }
    }

    /// # Safety
    /// Win32 window procedure; only called by the system with valid message parameters.
    unsafe extern "system" fn host_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_HOTKEY => {
                if let Some(cmd) = hotkeys::command_for_hotkey_id(wparam as i32) {
                    HOST_STATE.with(|cell| {
                        if let Some(state) = cell.borrow().as_ref() {
                            let _ = state.cmd_tx.send(cmd);
                        }
                    });
                }
                0
            }
            tray::WM_TRAY_CALLBACK => {
                let mouse_msg = (lparam & 0xFFFF) as u32;
                match mouse_msg {
                    WM_RBUTTONUP => {
                        HOST_STATE.with(|cell| {
                            if let Some(state) = cell.borrow().as_ref() {
                                state.tray.show_context_menu(&state.now_playing_label);
                            }
                        });
                    }
                    WM_LBUTTONUP => {
                        HOST_STATE.with(|cell| {
                            if let Some(state) = cell.borrow().as_ref() {
                                if let Some(ui_tx) = &state.ui_tx {
                                    let _ = ui_tx.send(UiWindowCommand::OpenOrFocus);
                                } else if let Some(osd_win) = &state.osd {
                                    osd_win.show_toast(
                                        state.last_title.clone(),
                                        state.last_subtitle.clone(),
                                        state.last_liked,
                                    );
                                }
                            }
                        });
                    }
                    _ => {}
                }
                0
            }
            WM_COMMAND => {
                let menu_id = wparam & 0xFFFF;
                if menu_id == tray::MENU_OPEN_UI {
                    HOST_STATE.with(|cell| {
                        if let Some(state) = cell.borrow().as_ref() {
                            if let Some(ui_tx) = &state.ui_tx {
                                let _ = ui_tx.send(UiWindowCommand::OpenOrFocus);
                            }
                        }
                    });
                    return 0;
                }
                if let Some(cmd) = tray::command_for_menu_id(menu_id) {
                    let is_quit = matches!(cmd, PlayerCommand::Shutdown);
                    HOST_STATE.with(|cell| {
                        if let Some(state) = cell.borrow().as_ref() {
                            let _ = state.cmd_tx.send(cmd);
                            if is_quit {
                                if let Some(ui_tx) = &state.ui_tx {
                                    let _ = ui_tx.send(UiWindowCommand::Exit);
                                }
                            }
                        }
                    });
                    if is_quit {
                        PostQuitMessage(0);
                    }
                }
                0
            }
            WM_CORE_EVENT_WAKE => {
                HOST_STATE.with(|cell| {
                    if let Some(state) = cell.borrow_mut().as_mut() {
                        let events: Vec<CoreEvent> = state
                            .pending_events
                            .lock()
                            .map(|mut q| q.drain(..).collect())
                            .unwrap_or_default();

                        for ev in events {
                            handle_core_event_on_win32(state, ev);
                        }
                    }
                });
                0
            }
            WM_OS_SHUTDOWN => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    /// # Safety
    /// Must run on the Win32 host-window thread; `state` must outlive the call.
    unsafe fn handle_core_event_on_win32(state: &mut Win32HostState, ev: CoreEvent) {
        match ev {
            CoreEvent::ConfigUpdated(config) => {
                if !config.osd_enabled {
                    if let Some(win) = state.osd.take() {
                        // SAFETY: this is the owner thread for the live OSD window.
                        unsafe {
                            win.destroy();
                        }
                    }
                } else if let Some(win) = state.osd.as_mut() {
                    win.set_corner(config.osd_corner);
                } else {
                    // SAFETY: creation and destruction both run on the Win32 host thread.
                    state.osd = unsafe {
                        osd::OsdToastWindow::create(config.osd_corner, config.osd_duration_ms)
                    };
                }
            }
            CoreEvent::TrackStarted(track) => {
                let label = format!("▶ {} — {}", track.artist, track.title);
                state.now_playing_label = label.clone();
                state.last_title = track.title.clone();
                state.last_subtitle = track.artist.clone();
                state.last_liked = track.liked;
                state.tray.update_tooltip(&format!("SCPulse: {}", label));

                if let Some(smtc) = state.smtc.as_mut() {
                    smtc.set_track_metadata(&track);
                    smtc.set_playback_status(scpulse_core::PlaybackStatus::Playing, 0);
                }
            }
            CoreEvent::StateChanged(snap) => {
                if let Some(smtc) = state.smtc.as_mut() {
                    smtc.set_playback_status(snap.status, snap.position_ms);
                }
            }
            CoreEvent::ShowOsdToast {
                title,
                subtitle,
                liked,
                ..
            } => {
                state.last_title = title.clone();
                state.last_subtitle = subtitle.clone();
                state.last_liked = liked;
                if let Some(osd_win) = &state.osd {
                    osd_win.show_toast(title, subtitle, liked);
                }
            }
            _ => {}
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use super::*;
    use tracing::info;

    pub struct OsIntegrationGuard;

    impl OsIntegrationGuard {
        pub fn shutdown(&self) {}
    }

    pub fn spawn_os_integrations(
        config: AppConfig,
        _cmd_tx: mpsc::UnboundedSender<PlayerCommand>,
        mut event_rx: broadcast::Receiver<CoreEvent>,
        _ui_tx: Option<mpsc::UnboundedSender<UiWindowCommand>>,
    ) -> OsIntegrationGuard {
        discord::spawn_discord_rpc(event_rx.resubscribe(), config.discord_rpc_enabled);
        {
            let timeout_ms = config.osd_duration_ms.clamp(1000, 10_000).to_string();
            tokio::spawn(async move {
                loop {
                    match event_rx.recv().await {
                        Ok(CoreEvent::ShowOsdToast {
                            title,
                            subtitle,
                            liked,
                            ..
                        }) => {
                            let summary = if liked { format!("♥ {title}") } else { title };
                            let _ = tokio::process::Command::new("notify-send")
                                .args([
                                    "-a",
                                    "SCPulse",
                                    "-t",
                                    &timeout_ms,
                                    "-h",
                                    "string:x-canonical-private-synchronous:scpulse-now-playing",
                                    &summary,
                                    &subtitle,
                                ])
                                .stdout(std::process::Stdio::null())
                                .stderr(std::process::Stdio::null())
                                .spawn();
                        }
                        Ok(_) => {}
                        Err(broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(broadcast::error::RecvError::Closed) => break,
                    }
                }
            });
        }
        info!(
            "Linux OS integration layer active (Discord RPC: {}, Desktop OSD: {})",
            config.discord_rpc_enabled, config.osd_enabled
        );
        OsIntegrationGuard
    }

    pub fn focus_existing_instance(_focus_if_running: bool) -> bool {
        false
    }
}

pub use platform::{focus_existing_instance, spawn_os_integrations, OsIntegrationGuard};

/// NUL-terminated UTF-16 buffer for Win32 wide-string APIs.
#[cfg(windows)]
pub(crate) fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Validates that an external URL uses an allowed web scheme (`https` or `http`)
/// and returns its canonicalized string representation.
pub fn validate_external_url(raw: &str) -> Result<String, String> {
    let parsed = url::Url::parse(raw.trim()).map_err(|e| format!("invalid URL: {e}"))?;
    match parsed.scheme() {
        "https" | "http" => {
            if parsed.host_str().is_none() {
                return Err("URL must include a host".into());
            }
            Ok(parsed.into())
        }
        other => Err(format!("disallowed URL scheme: {other}")),
    }
}

/// Opens a validated `http://` or `https://` URL in the OS default browser.
/// On Windows, calls Win32 `ShellExecuteW` directly (never `cmd /C start`).
pub fn open_url_in_system_browser(raw_url: &str) -> Result<(), String> {
    let safe_url = validate_external_url(raw_url)?;

    #[cfg(target_os = "windows")]
    {
        use std::ptr::{null, null_mut};
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

        let verb: Vec<u16> = "open".encode_utf16().chain(std::iter::once(0)).collect();
        let url_wide: Vec<u16> = safe_url.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: `verb` and `url_wide` are NUL-terminated UTF-16 buffers valid for the duration
        // of the Win32 `ShellExecuteW` call; all other pointer parameters are null.
        // SAFETY: Win32 calls on handles owned by this module; see surrounding invariants.
        let result = unsafe {
            ShellExecuteW(
                null_mut(),
                verb.as_ptr(),
                url_wide.as_ptr(),
                null(),
                null(),
                SW_SHOWNORMAL,
            )
        };
        if (result as isize) <= 32 {
            return Err(format!(
                "ShellExecuteW failed with code {}",
                result as isize
            ));
        }
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&safe_url)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("failed to launch system browser: {e}"))
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(&safe_url)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("failed to launch system browser: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::validate_external_url;

    #[test]
    fn validates_http_and_https_urls() {
        assert_eq!(
            validate_external_url("https://soundcloud.com/artist/track").unwrap(),
            "https://soundcloud.com/artist/track"
        );
        assert_eq!(
            validate_external_url("http://127.0.0.1:8080/captcha").unwrap(),
            "http://127.0.0.1:8080/captcha"
        );
    }

    #[test]
    fn rejects_dangerous_url_schemes_and_invalid_urls() {
        assert!(validate_external_url("file:///etc/passwd").is_err());
        assert!(validate_external_url("javascript:alert(1)").is_err());
        assert!(validate_external_url("cmd.exe /c calc").is_err());
        assert!(validate_external_url("https://").is_err());
    }
}
