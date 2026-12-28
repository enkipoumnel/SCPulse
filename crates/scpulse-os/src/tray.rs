use scpulse_core::PlayerCommand;
use std::cell::RefCell;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CreateBitmap, CreateDIBSection, CreateFontW, CreatePen, CreateRoundRectRgn,
    CreateSolidBrush, DeleteObject, DrawTextW, EndPaint, FillRect, GetStockObject, InvalidateRect,
    RoundRect, SelectObject, SetBkMode, SetTextColor, SetWindowRgn, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS,
    DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, FF_SWISS,
    FW_NORMAL, FW_SEMIBOLD, NULL_BRUSH, OUT_DEFAULT_PRECIS, PAINTSTRUCT, PS_SOLID, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyWindow, GetCursorPos,
    LoadCursorW, PostMessageW, RegisterClassW, SetCursor, SetForegroundWindow,
    SetLayeredWindowAttributes, SetWindowPos, ShowWindow, SystemParametersInfoW, HICON,
    HWND_TOPMOST, ICONINFO, IDC_ARROW, IDC_HAND, LWA_ALPHA, SPI_GETWORKAREA, SWP_SHOWWINDOW,
    SW_HIDE, SW_SHOW, WA_INACTIVE, WM_ACTIVATE, WM_APP, WM_COMMAND, WM_KEYDOWN, WM_KILLFOCUS,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_SETCURSOR, WNDCLASSW, WS_EX_LAYERED, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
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
const MENU_WIDTH: i32 = 264;
const HEADER_HEIGHT: i32 = 46;
const ITEM_HEIGHT: i32 = 34;
const SEP_HEIGHT: i32 = 9;
const PAD_Y: i32 = 8;

#[inline]
const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

#[derive(Clone)]
enum MenuRow {
    Item {
        id: usize,
        icon: &'static str,
        label: &'static str,
        shortcut: &'static str,
        danger: bool,
    },
    Separator,
}

const MENU_ROWS: &[MenuRow] = &[
    MenuRow::Item {
        id: MENU_OPEN_UI,
        icon: "◈",
        label: "Открыть SCPulse",
        shortcut: "",
        danger: false,
    },
    MenuRow::Separator,
    MenuRow::Item {
        id: MENU_PLAY_PAUSE,
        icon: "⏯",
        label: "Пауза / Играть",
        shortcut: "Ctrl+Alt+Space",
        danger: false,
    },
    MenuRow::Item {
        id: MENU_NEXT,
        icon: "⏭",
        label: "Следующий трек",
        shortcut: "Ctrl+Alt+→",
        danger: false,
    },
    MenuRow::Item {
        id: MENU_PREV,
        icon: "⏮",
        label: "Предыдущий трек",
        shortcut: "Ctrl+Alt+←",
        danger: false,
    },
    MenuRow::Item {
        id: MENU_LIKE,
        icon: "♥",
        label: "Лайк / Убрать",
        shortcut: "Ctrl+Alt+L",
        danger: false,
    },
    MenuRow::Separator,
    MenuRow::Item {
        id: MENU_SYNC,
        icon: "↻",
        label: "Синхронизировать",
        shortcut: "",
        danger: false,
    },
    MenuRow::Item {
        id: MENU_QUIT,
        icon: "✕",
        label: "Выйти из SCPulse",
        shortcut: "",
        danger: true,
    },
];

fn compute_menu_height() -> i32 {
    let mut h = HEADER_HEIGHT + PAD_Y * 2;
    for row in MENU_ROWS {
        h += match row {
            MenuRow::Item { .. } => ITEM_HEIGHT,
            MenuRow::Separator => SEP_HEIGHT,
        };
    }
    h
}

fn hit_test_row(y: i32) -> Option<usize> {
    let mut cur_y = HEADER_HEIGHT + PAD_Y;
    for (idx, row) in MENU_ROWS.iter().enumerate() {
        let h = match row {
            MenuRow::Item { .. } => ITEM_HEIGHT,
            MenuRow::Separator => SEP_HEIGHT,
        };
        if y >= cur_y && y < cur_y + h {
            return match row {
                MenuRow::Item { .. } => Some(idx),
                MenuRow::Separator => None,
            };
        }
        cur_y += h;
    }
    None
}

struct TrayMenuState {
    owner_hwnd: HWND,
    now_playing: String,
    hovered_idx: Option<usize>,
}

thread_local! {
    static TRAY_MENU_STATE: RefCell<Option<TrayMenuState>> = const { RefCell::new(None) };
}

/// Native Windows System Tray icon & custom graphite glass popup menu (0% GPU).
pub struct SystemTray {
    hwnd: HWND,
    menu_hwnd: HWND,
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

        let menu_hwnd = create_tray_menu_window(hwnd);
        Self {
            hwnd,
            menu_hwnd,
            hicon,
        }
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
        if self.menu_hwnd.is_null() {
            return;
        }
        TRAY_MENU_STATE.with(|cell| {
            *cell.borrow_mut() = Some(TrayMenuState {
                owner_hwnd: self.hwnd,
                now_playing: now_playing_label.to_string(),
                hovered_idx: None,
            });
        });

        let menu_h = compute_menu_height();
        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);

        let mut work = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work as *mut RECT as *mut _, 0);

        let mut x = pt.x - MENU_WIDTH / 2;
        let mut y = pt.y - menu_h - 10;
        if x + MENU_WIDTH > work.right - 8 {
            x = work.right - MENU_WIDTH - 8;
        }
        if x < work.left + 8 {
            x = work.left + 8;
        }
        if y < work.top + 8 {
            y = pt.y + 10;
        }
        if y + menu_h > work.bottom - 8 {
            y = work.bottom - menu_h - 8;
        }

        SetWindowPos(
            self.menu_hwnd,
            HWND_TOPMOST,
            x,
            y,
            MENU_WIDTH,
            menu_h,
            SWP_SHOWWINDOW,
        );
        ShowWindow(self.menu_hwnd, SW_SHOW);
        SetForegroundWindow(self.menu_hwnd);
        InvalidateRect(self.menu_hwnd, null(), 1);
    }

    /// # Safety
    /// Must be called on the Win32 UI thread that owns `hwnd`; the window handle must be valid.
    pub unsafe fn destroy(&self) {
        if !self.menu_hwnd.is_null() {
            DestroyWindow(self.menu_hwnd);
        }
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

unsafe fn create_tray_menu_window(owner_hwnd: HWND) -> HWND {
    let hinstance = GetModuleHandleW(null());
    let class_name = to_wide("SCPulseTrayMenuClass");
    let wc = WNDCLASSW {
        style: 0,
        lpfnWndProc: Some(tray_menu_wnd_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinstance,
        hIcon: null_mut(),
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        hbrBackground: null_mut(),
        lpszMenuName: null(),
        lpszClassName: class_name.as_ptr(),
    };
    RegisterClassW(&wc);

    let menu_h = compute_menu_height();
    let hwnd = CreateWindowExW(
        WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
        class_name.as_ptr(),
        to_wide("SCPulse Menu").as_ptr(),
        WS_POPUP,
        0,
        0,
        MENU_WIDTH,
        menu_h,
        owner_hwnd,
        null_mut(),
        hinstance,
        null(),
    );

    if !hwnd.is_null() {
        SetLayeredWindowAttributes(hwnd, 0, 240, LWA_ALPHA);
        let rgn = CreateRoundRectRgn(0, 0, MENU_WIDTH + 1, menu_h + 1, 14, 14);
        if !rgn.is_null() {
            SetWindowRgn(hwnd, rgn, 1);
        }
    }
    hwnd
}

unsafe extern "system" fn tray_menu_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ACTIVATE => {
            if (wparam & 0xFFFF) == WA_INACTIVE as usize {
                ShowWindow(hwnd, SW_HIDE);
            }
            0
        }
        WM_KILLFOCUS => {
            ShowWindow(hwnd, SW_HIDE);
            0
        }
        WM_KEYDOWN => {
            if wparam == 0x1B {
                // VK_ESCAPE
                ShowWindow(hwnd, SW_HIDE);
            }
            0
        }
        WM_SETCURSOR => {
            let over_item = TRAY_MENU_STATE
                .with(|c| c.borrow().as_ref().is_some_and(|s| s.hovered_idx.is_some()));
            let cursor = LoadCursorW(null_mut(), if over_item { IDC_HAND } else { IDC_ARROW });
            SetCursor(cursor);
            1
        }
        WM_MOUSEMOVE => {
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            let new_hover = hit_test_row(y);
            let changed = TRAY_MENU_STATE.with(|cell| {
                if let Some(st) = cell.borrow_mut().as_mut() {
                    if st.hovered_idx != new_hover {
                        st.hovered_idx = new_hover;
                        return true;
                    }
                }
                false
            });
            if changed {
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_LBUTTONUP => {
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            ShowWindow(hwnd, SW_HIDE);
            if let Some(idx) = hit_test_row(y) {
                if let MenuRow::Item { id, .. } = MENU_ROWS[idx] {
                    let owner = TRAY_MENU_STATE.with(|c| c.borrow().as_ref().map(|s| s.owner_hwnd));
                    if let Some(owner_hwnd) = owner {
                        PostMessageW(owner_hwnd, WM_COMMAND, id, 0);
                    }
                }
            }
            0
        }
        WM_PAINT => {
            let menu_h = compute_menu_height();
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);

            // Background
            let bg_brush = CreateSolidBrush(rgb(18, 19, 22));
            let full = RECT {
                left: 0,
                top: 0,
                right: MENU_WIDTH,
                bottom: menu_h,
            };
            FillRect(hdc, &full, bg_brush);
            DeleteObject(bg_brush as _);

            // Header tint
            let hdr_brush = CreateSolidBrush(rgb(25, 26, 30));
            let hdr_rect = RECT {
                left: 0,
                top: 0,
                right: MENU_WIDTH,
                bottom: HEADER_HEIGHT,
            };
            FillRect(hdc, &hdr_rect, hdr_brush);
            DeleteObject(hdr_brush as _);

            // Thin graphite divider under header
            let sep_brush = CreateSolidBrush(rgb(52, 53, 58));
            let hdr_line = RECT {
                left: 0,
                top: HEADER_HEIGHT - 1,
                right: MENU_WIDTH,
                bottom: HEADER_HEIGHT,
            };
            FillRect(hdc, &hdr_line, sep_brush);

            SetBkMode(hdc, TRANSPARENT as i32);
            let font_name = to_wide("Segoe UI");

            let hdr_font = CreateFontW(
                -13,
                0,
                0,
                0,
                FW_SEMIBOLD as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_DEFAULT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32,
                CLEARTYPE_QUALITY as u32,
                (DEFAULT_PITCH | FF_SWISS) as u32,
                font_name.as_ptr(),
            );
            let item_font = CreateFontW(
                -13,
                0,
                0,
                0,
                FW_NORMAL as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_DEFAULT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32,
                CLEARTYPE_QUALITY as u32,
                (DEFAULT_PITCH | FF_SWISS) as u32,
                font_name.as_ptr(),
            );
            let sub_font = CreateFontW(
                -11,
                0,
                0,
                0,
                FW_NORMAL as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_DEFAULT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32,
                CLEARTYPE_QUALITY as u32,
                (DEFAULT_PITCH | FF_SWISS) as u32,
                font_name.as_ptr(),
            );

            let (now_playing, hovered_idx) = TRAY_MENU_STATE.with(|cell| {
                cell.borrow()
                    .as_ref()
                    .map(|s| (s.now_playing.clone(), s.hovered_idx))
                    .unwrap_or_else(|| ("SCPulse".to_string(), None))
            });

            // Header label
            let old_font = SelectObject(hdc, sub_font as _);
            SetTextColor(hdc, rgb(202, 255, 54));
            let mut badge_r = RECT {
                left: 14,
                top: 6,
                right: MENU_WIDTH - 14,
                bottom: 20,
            };
            let badge_w = to_wide("● SCPulse");
            DrawTextW(
                hdc,
                badge_w.as_ptr(),
                (badge_w.len().saturating_sub(1)) as i32,
                &mut badge_r,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );

            SelectObject(hdc, hdr_font as _);
            SetTextColor(hdc, rgb(246, 246, 248));
            let mut np_r = RECT {
                left: 14,
                top: 21,
                right: MENU_WIDTH - 14,
                bottom: HEADER_HEIGHT - 4,
            };
            let np_w = to_wide(&now_playing);
            DrawTextW(
                hdc,
                np_w.as_ptr(),
                (np_w.len().saturating_sub(1)) as i32,
                &mut np_r,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            );

            // Menu items
            let hover_brush = CreateSolidBrush(rgb(48, 49, 55));
            let danger_hover_brush = CreateSolidBrush(rgb(74, 28, 48));
            let null_pen = CreatePen(PS_SOLID, 1, rgb(48, 49, 55));
            let danger_pen = CreatePen(PS_SOLID, 1, rgb(110, 44, 70));

            let mut cur_y = HEADER_HEIGHT + PAD_Y;
            for (idx, row) in MENU_ROWS.iter().enumerate() {
                match row {
                    MenuRow::Separator => {
                        let line_r = RECT {
                            left: 14,
                            top: cur_y + SEP_HEIGHT / 2,
                            right: MENU_WIDTH - 14,
                            bottom: cur_y + SEP_HEIGHT / 2 + 1,
                        };
                        FillRect(hdc, &line_r, sep_brush);
                        cur_y += SEP_HEIGHT;
                    }
                    MenuRow::Item {
                        icon,
                        label,
                        shortcut,
                        danger,
                        ..
                    } => {
                        let is_hov = hovered_idx == Some(idx);
                        if is_hov {
                            let op = SelectObject(
                                hdc,
                                if *danger {
                                    danger_pen as _
                                } else {
                                    null_pen as _
                                },
                            );
                            let ob = SelectObject(
                                hdc,
                                if *danger {
                                    danger_hover_brush as _
                                } else {
                                    hover_brush as _
                                },
                            );
                            RoundRect(
                                hdc,
                                8,
                                cur_y + 1,
                                MENU_WIDTH - 8,
                                cur_y + ITEM_HEIGHT - 1,
                                8,
                                8,
                            );
                            SelectObject(hdc, ob);
                            SelectObject(hdc, op);
                        }

                        // Icon glyph
                        SelectObject(hdc, item_font as _);
                        SetTextColor(
                            hdc,
                            if *danger {
                                rgb(255, 118, 140)
                            } else if is_hov {
                                rgb(220, 255, 120)
                            } else {
                                rgb(202, 255, 54)
                            },
                        );
                        let mut ico_r = RECT {
                            left: 16,
                            top: cur_y,
                            right: 36,
                            bottom: cur_y + ITEM_HEIGHT,
                        };
                        let ico_w = to_wide(icon);
                        DrawTextW(
                            hdc,
                            ico_w.as_ptr(),
                            (ico_w.len().saturating_sub(1)) as i32,
                            &mut ico_r,
                            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                        );

                        // Label
                        SetTextColor(
                            hdc,
                            if *danger && is_hov {
                                rgb(255, 168, 182)
                            } else if is_hov {
                                rgb(255, 255, 255)
                            } else {
                                rgb(211, 212, 217)
                            },
                        );
                        let mut lbl_r = RECT {
                            left: 38,
                            top: cur_y,
                            right: if shortcut.is_empty() {
                                MENU_WIDTH - 14
                            } else {
                                MENU_WIDTH - 92
                            },
                            bottom: cur_y + ITEM_HEIGHT,
                        };
                        let lbl_w = to_wide(label);
                        DrawTextW(
                            hdc,
                            lbl_w.as_ptr(),
                            (lbl_w.len().saturating_sub(1)) as i32,
                            &mut lbl_r,
                            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
                        );

                        // Shortcut hint
                        if !shortcut.is_empty() {
                            SelectObject(hdc, sub_font as _);
                            SetTextColor(hdc, rgb(146, 147, 155));
                            let mut sc_r = RECT {
                                left: MENU_WIDTH - 96,
                                top: cur_y,
                                right: MENU_WIDTH - 14,
                                bottom: cur_y + ITEM_HEIGHT,
                            };
                            let sc_w = to_wide(shortcut);
                            DrawTextW(
                                hdc,
                                sc_w.as_ptr(),
                                (sc_w.len().saturating_sub(1)) as i32,
                                &mut sc_r,
                                DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                            );
                        }

                        cur_y += ITEM_HEIGHT;
                    }
                }
            }

            // Outer rounded graphite border
            let border_pen = CreatePen(PS_SOLID, 1, rgb(52, 53, 58));
            let old_pen = SelectObject(hdc, border_pen as _);
            let old_brush = SelectObject(hdc, GetStockObject(NULL_BRUSH));
            RoundRect(hdc, 0, 0, MENU_WIDTH, menu_h, 14, 14);
            SelectObject(hdc, old_brush);
            SelectObject(hdc, old_pen);
            DeleteObject(border_pen as _);

            SelectObject(hdc, old_font);
            DeleteObject(sep_brush as _);
            DeleteObject(hover_brush as _);
            DeleteObject(danger_hover_brush as _);
            DeleteObject(null_pen as _);
            DeleteObject(danger_pen as _);
            DeleteObject(hdr_font as _);
            DeleteObject(item_font as _);
            DeleteObject(sub_font as _);
            EndPaint(hwnd, &ps);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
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
/// Programmatically builds the crisp 32x32 lime pulse SCPulse tray icon.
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
