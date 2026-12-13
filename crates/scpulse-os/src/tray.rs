use scpulse_core::PlayerCommand;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS,
};
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, DestroyIcon, DestroyMenu, GetCursorPos,
    PostMessageW, SetForegroundWindow, TrackPopupMenu, HICON, ICONINFO, MF_GRAYED, MF_SEPARATOR,
    MF_STRING, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RIGHTBUTTON, WM_APP, WM_NULL,
};

pub const WM_TRAY_CALLBACK: u32 = WM_APP + 42;

pub const MENU_OPEN_UI: usize = 2000;
pub const MENU_PLAY_PAUSE: usize = 2001;
pub const MENU_NEXT: usize = 2002;
pub const MENU_PREV: usize = 2003;
pub const MENU_LIKE: usize = 2004;
pub const MENU_SYNC: usize = 2005;
pub const MENU_QUIT: usize = 2006;

use crate::to_wide;

const TRAY_UID: u32 = 1;

/// Native Windows System Tray icon & context menu (zero extra GUI/WebView dependencies).
pub struct SystemTray {
    hwnd: HWND,
    hicon: HICON,
}

impl SystemTray {
    /// # Safety
    /// Must be called on the Win32 UI thread that owns `hwnd`; the window handle must be valid.
    pub unsafe fn create(hwnd: HWND) -> Self {
        let hicon = create_scpulse_icon();
        // SAFETY: plain-old-data Win32 struct; the all-zero bit pattern is valid.
        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = TRAY_UID;
        nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.uCallbackMessage = WM_TRAY_CALLBACK;
        nid.hIcon = hicon;
        write_tip(&mut nid.szTip, "SCPulse — Gaming SoundCloud Player");

        Shell_NotifyIconW(NIM_ADD, &nid);
        Self { hwnd, hicon }
    }

    /// # Safety
    /// Must be called on the Win32 UI thread that owns `hwnd`; the window handle must be valid.
    pub unsafe fn update_tooltip(&self, text: &str) {
        // SAFETY: plain-old-data Win32 struct; the all-zero bit pattern is valid.
        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = self.hwnd;
        nid.uID = TRAY_UID;
        nid.uFlags = NIF_TIP;
        write_tip(&mut nid.szTip, text);
        Shell_NotifyIconW(NIM_MODIFY, &nid);
    }

    /// # Safety
    /// Must be called on the Win32 UI thread that owns `hwnd`; the window handle must be valid.
    pub unsafe fn show_context_menu(&self, now_playing_label: &str) {
        let hmenu = CreatePopupMenu();
        if hmenu.is_null() {
            return;
        }

        let header = to_wide(now_playing_label);
        AppendMenuW(hmenu, MF_STRING | MF_GRAYED, 0, header.as_ptr());
        AppendMenuW(hmenu, MF_SEPARATOR, 0, std::ptr::null());

        let m_open = to_wide("Open SCPulse Window");
        let m_play = to_wide("Play / Pause\tCtrl+Alt+Space");
        let m_next = to_wide("Next Track\tCtrl+Alt+Right");
        let m_prev = to_wide("Previous Track\tCtrl+Alt+Left");
        let m_like = to_wide("♥ Toggle Like\tCtrl+Alt+L");
        let m_sync = to_wide("Sync SoundCloud Account");
        let m_quit = to_wide("Quit SCPulse");

        AppendMenuW(hmenu, MF_STRING, MENU_OPEN_UI, m_open.as_ptr());
        AppendMenuW(hmenu, MF_SEPARATOR, 0, std::ptr::null());
        AppendMenuW(hmenu, MF_STRING, MENU_PLAY_PAUSE, m_play.as_ptr());
        AppendMenuW(hmenu, MF_STRING, MENU_NEXT, m_next.as_ptr());
        AppendMenuW(hmenu, MF_STRING, MENU_PREV, m_prev.as_ptr());
        AppendMenuW(hmenu, MF_STRING, MENU_LIKE, m_like.as_ptr());
        AppendMenuW(hmenu, MF_SEPARATOR, 0, std::ptr::null());
        AppendMenuW(hmenu, MF_STRING, MENU_SYNC, m_sync.as_ptr());
        AppendMenuW(hmenu, MF_STRING, MENU_QUIT, m_quit.as_ptr());

        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(self.hwnd);
        TrackPopupMenu(
            hmenu,
            TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            0,
            self.hwnd,
            std::ptr::null(),
        );
        PostMessageW(self.hwnd, WM_NULL, 0, 0);
        DestroyMenu(hmenu);
    }

    /// # Safety
    /// Must be called on the Win32 UI thread that owns `hwnd`; the window handle must be valid.
    pub unsafe fn destroy(&self) {
        // SAFETY: plain-old-data Win32 struct; the all-zero bit pattern is valid.
        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = self.hwnd;
        nid.uID = TRAY_UID;
        Shell_NotifyIconW(NIM_DELETE, &nid);
        if !self.hicon.is_null() {
            DestroyIcon(self.hicon);
        }
    }
}

pub fn command_for_menu_id(id: usize) -> Option<PlayerCommand> {
    match id {
        MENU_PLAY_PAUSE => Some(PlayerCommand::TogglePlayPause),
        MENU_NEXT => Some(PlayerCommand::Next),
        MENU_PREV => Some(PlayerCommand::Previous),
        MENU_LIKE => Some(PlayerCommand::ToggleLikeCurrent),
        MENU_SYNC => Some(PlayerCommand::SyncAccount),
        MENU_QUIT => Some(PlayerCommand::Shutdown),
        _ => None,
    }
}

fn write_tip(dest: &mut [u16; 128], text: &str) {
    dest.fill(0);
    for (i, ch) in text.encode_utf16().take(127).enumerate() {
        dest[i] = ch;
    }
}

/// # Safety
/// Must be called on the Win32 UI thread that owns `hwnd`; the window handle must be valid.
/// Programmatically draws a crisp 32x32 SoundCloud-orange circle with white equalizer bars (no external .ico file needed).
unsafe fn create_scpulse_icon() -> HICON {
    const SIZE: i32 = scpulse_core::icon::ICON_SIZE as i32;
    // SAFETY: plain-old-data Win32 struct; the all-zero bit pattern is valid.
    let mut bmi: BITMAPINFO = std::mem::zeroed();
    bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = SIZE;
    bmi.bmiHeader.biHeight = -SIZE; // top-down DIB
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB;

    let mut bits_ptr: *mut core::ffi::c_void = null_mut();
    let hbm_color = CreateDIBSection(
        null_mut(),
        &bmi,
        DIB_RGB_COLORS,
        &mut bits_ptr,
        null_mut(),
        0,
    );

    if hbm_color.is_null() || bits_ptr.is_null() {
        return null_mut();
    }

    let pixels = std::slice::from_raw_parts_mut(bits_ptr as *mut u32, (SIZE * SIZE) as usize);
    for (dst, px) in pixels
        .iter_mut()
        .zip(scpulse_core::icon::icon_rgba().chunks_exact(4))
    {
        // RGBA -> packed BGRA u32 (little-endian: 0xAA_RR_GG_BB)
        *dst = u32::from_be_bytes([px[3], px[0], px[1], px[2]]);
    }

    let hbm_mask = CreateBitmap(SIZE, SIZE, 1, 1, std::ptr::null());
    let icon_info = ICONINFO {
        fIcon: 1,
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: hbm_mask,
        hbmColor: hbm_color,
    };
    let hicon = CreateIconIndirect(&icon_info);
    DeleteObject(hbm_color as _);
    DeleteObject(hbm_mask as _);
    hicon
}
