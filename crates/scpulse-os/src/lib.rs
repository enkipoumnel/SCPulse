pub mod autostart;
pub mod discord;
#[cfg(windows)]
pub mod hotkeys;
#[cfg(windows)]
pub mod osd;
#[cfg(windows)]
pub mod smtc;
#[cfg(windows)]
pub mod tray;

use scpulse_core::{AppConfig, CoreEvent, PlayerCommand};
use tokio::sync::{broadcast, mpsc};

/// Signals sent from the System Tray to the native `iced` GUI daemon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiSignal {
    OpenOrFocusWindow,
    ExitApp,
}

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
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
        PostMessageW, PostQuitMessage, RegisterClassW, TranslateMessage, MSG, WM_APP, WM_COMMAND,
        WM_HOTKEY, WM_LBUTTONUP, WM_RBUTTONUP, WNDCLASSW,
    };

    const WM_CORE_EVENT_WAKE: u32 = WM_APP + 100;
    const WM_OS_SHUTDOWN: u32 = WM_APP + 101;

    struct Win32HostState {
        cmd_tx: mpsc::UnboundedSender<PlayerCommand>,
        ui_tx: Option<mpsc::UnboundedSender<UiSignal>>,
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

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Handle to cleanly stop all Windows OS integrations (Tray, Hotkeys, SMTC, OSD) on exit.
    pub struct OsIntegrationGuard {
        host_hwnd: usize,
    }

    impl OsIntegrationGuard {
        pub fn shutdown(&self) {
            if self.host_hwnd != 0 {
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

    pub fn spawn_os_integrations(
        config: AppConfig,
        cmd_tx: mpsc::UnboundedSender<PlayerCommand>,
        mut event_rx: broadcast::Receiver<CoreEvent>,
        discord_rx: broadcast::Receiver<CoreEvent>,
        ui_tx: Option<mpsc::UnboundedSender<UiSignal>>,
    ) -> OsIntegrationGuard {
        if config.discord_rpc_enabled {
            discord::spawn_discord_rpc(discord_rx);
        }

        let pending_events: Arc<Mutex<VecDeque<CoreEvent>>> = Arc::new(Mutex::new(VecDeque::new()));
        let pending_for_thread = pending_events.clone();
        let (hwnd_tx, hwnd_rx) = std::sync::mpsc::sync_channel::<usize>(1);

        std::thread::Builder::new()
            .name("scpulse-win32".into())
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

                info!("Win32 gaming integrations active (Tray + Hotkeys + SMTC + Click-Through OSD)");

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
            })
            .ok();

        let host_hwnd = hwnd_rx.recv().unwrap_or(0);

        if host_hwnd != 0 {
            tokio::spawn(async move {
                loop {
                    match event_rx.recv().await {
                        Ok(ev) => {
                            if let Ok(mut q) = pending_events.lock() {
                                q.push_back(ev);
                            }
                            unsafe {
                                PostMessageW(host_hwnd as HWND, WM_CORE_EVENT_WAKE, 0, 0);
                            }
                        }
                        Err(broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(broadcast::error::RecvError::Closed) => {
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
                                    let _ = ui_tx.send(UiSignal::OpenOrFocusWindow);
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
                                let _ = ui_tx.send(UiSignal::OpenOrFocusWindow);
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
                                    let _ = ui_tx.send(UiSignal::ExitApp);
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

    unsafe fn handle_core_event_on_win32(state: &mut Win32HostState, ev: CoreEvent) {
        match ev {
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
        _event_rx: broadcast::Receiver<CoreEvent>,
        discord_rx: broadcast::Receiver<CoreEvent>,
        _ui_tx: Option<mpsc::UnboundedSender<UiSignal>>,
    ) -> OsIntegrationGuard {
        if config.discord_rpc_enabled {
            discord::spawn_discord_rpc(discord_rx);
        }
        info!("Linux OS integration layer active (Discord RPC: {})", config.discord_rpc_enabled);
        OsIntegrationGuard
    }
}

pub use platform::{spawn_os_integrations, OsIntegrationGuard};
