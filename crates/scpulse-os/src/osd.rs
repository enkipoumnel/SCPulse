use scpulse_core::OsdCorner;
use std::cell::RefCell;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreatePen, CreateRoundRectRgn, CreateSolidBrush, DeleteObject,
    DrawTextW, EndPaint, FillRect, GetStockObject, InvalidateRect, RoundRect, SelectObject,
    SetBkMode, SetTextColor, SetWindowRgn, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET,
    DEFAULT_PITCH, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER,
    FF_SWISS, FW_NORMAL, FW_SEMIBOLD, NULL_BRUSH, OUT_DEFAULT_PRECIS, PAINTSTRUCT, PS_SOLID,
    TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, KillTimer, RegisterClassW,
    SetLayeredWindowAttributes, SetTimer, SetWindowPos, ShowWindow, SystemParametersInfoW,
    HWND_TOPMOST, LWA_ALPHA, SPI_GETWORKAREA, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE,
    SW_SHOWNOACTIVATE, WM_PAINT, WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use crate::to_wide;

const OSD_WIDTH: i32 = 328;
const OSD_HEIGHT: i32 = 72;
const OSD_MARGIN: i32 = 20;
const OSD_HIDE_TIMER_ID: usize = 1001;

#[derive(Default, Clone)]
struct OsdContent {
    title: String,
    subtitle: String,
    liked: bool,
}

thread_local! {
    static OSD_CONTENT: RefCell<OsdContent> = RefCell::new(OsdContent::default());
}

#[inline]
const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

/// Zero-GPU Win32 click-through OSD toast for Borderless/Windowed games.
/// Never steals keyboard focus (`WS_EX_NOACTIVATE`) and lets mouse clicks pass straight through (`WS_EX_TRANSPARENT`).
pub struct OsdToastWindow {
    hwnd: HWND,
    corner: OsdCorner,
    duration_ms: u32,
}

impl OsdToastWindow {
    pub fn set_corner(&mut self, corner: OsdCorner) {
        self.corner = corner;
    }
    /// # Safety
    /// Must be called on the Win32 UI thread that owns the OSD window; handles must be valid.
    pub unsafe fn create(corner: OsdCorner, duration_ms: u64) -> Option<Self> {
        let hinstance = GetModuleHandleW(null());
        let class_name = to_wide("SCPulseOsdToastClass");

        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(osd_wnd_proc),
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

        let ex_style =
            WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW;

        let hwnd = CreateWindowExW(
            ex_style,
            class_name.as_ptr(),
            to_wide("SCPulse OSD").as_ptr(),
            WS_POPUP,
            0,
            0,
            OSD_WIDTH,
            OSD_HEIGHT,
            null_mut(),
            null_mut(),
            hinstance,
            null(),
        );

        if hwnd.is_null() {
            return None;
        }

        // Translucent graphite glass (~80% opacity)
        SetLayeredWindowAttributes(hwnd, 0, 204, LWA_ALPHA);

        // Rounded corners (OS takes ownership of HRGN after SetWindowRgn succeeds)
        let rgn = CreateRoundRectRgn(0, 0, OSD_WIDTH + 1, OSD_HEIGHT + 1, 14, 14);
        if !rgn.is_null() {
            SetWindowRgn(hwnd, rgn, 1);
        }

        Some(Self {
            hwnd,
            corner,
            duration_ms: duration_ms.clamp(800, 15_000) as u32,
        })
    }

    /// # Safety
    /// Must be called on the Win32 UI thread that owns the OSD window; handles must be valid.
    pub unsafe fn show_toast(&self, title: String, subtitle: String, liked: bool) {
        OSD_CONTENT.with(|cell| {
            let mut content = cell.borrow_mut();
            content.title = title;
            content.subtitle = subtitle;
            content.liked = liked;
        });

        let (x, y) = compute_corner_pos(self.corner);
        SetWindowPos(
            self.hwnd,
            HWND_TOPMOST,
            x,
            y,
            OSD_WIDTH,
            OSD_HEIGHT,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        InvalidateRect(self.hwnd, null(), 1);
        SetTimer(self.hwnd, OSD_HIDE_TIMER_ID, self.duration_ms, None);
    }

    /// # Safety
    /// Must be called on the Win32 UI thread that owns the OSD window; handles must be valid.
    pub unsafe fn destroy(&self) {
        KillTimer(self.hwnd, OSD_HIDE_TIMER_ID);
        DestroyWindow(self.hwnd);
    }
}

/// # Safety
/// Must be called on the Win32 UI thread that owns the OSD window; handles must be valid.
unsafe fn compute_corner_pos(corner: OsdCorner) -> (i32, i32) {
    let mut work = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };
    SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work as *mut RECT as *mut _, 0);

    match corner {
        OsdCorner::TopRight => (work.right - OSD_WIDTH - OSD_MARGIN, work.top + OSD_MARGIN),
        OsdCorner::BottomRight => (
            work.right - OSD_WIDTH - OSD_MARGIN,
            work.bottom - OSD_HEIGHT - OSD_MARGIN,
        ),
        OsdCorner::TopLeft => (work.left + OSD_MARGIN, work.top + OSD_MARGIN),
        OsdCorner::BottomLeft => (
            work.left + OSD_MARGIN,
            work.bottom - OSD_HEIGHT - OSD_MARGIN,
        ),
    }
}

/// # Safety
/// Win32 window procedure; only called by the system with valid message parameters.
unsafe extern "system" fn osd_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TIMER => {
            if wparam == OSD_HIDE_TIMER_ID {
                KillTimer(hwnd, OSD_HIDE_TIMER_ID);
                ShowWindow(hwnd, SW_HIDE);
            }
            0
        }
        WM_PAINT => {
            // SAFETY: plain-old-data Win32 struct; the all-zero bit pattern is valid.
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);

            // Deep graphite SCPulse background
            let bg_brush = CreateSolidBrush(rgb(18, 19, 22));
            let full_rect = RECT {
                left: 0,
                top: 0,
                right: OSD_WIDTH,
                bottom: OSD_HEIGHT,
            };
            FillRect(hdc, &full_rect, bg_brush);
            DeleteObject(bg_brush as _);

            // Signature SCPulse lime left accent bar
            let accent_brush = CreateSolidBrush(rgb(202, 255, 54));
            let bar_rect = RECT {
                left: 0,
                top: 0,
                right: 5,
                bottom: OSD_HEIGHT,
            };
            FillRect(hdc, &bar_rect, accent_brush);
            DeleteObject(accent_brush as _);

            // Subtle rounded graphite border
            let border_pen = CreatePen(PS_SOLID, 1, rgb(52, 53, 58));
            let old_pen = SelectObject(hdc, border_pen as _);
            let old_brush = SelectObject(hdc, GetStockObject(NULL_BRUSH));
            RoundRect(hdc, 0, 0, OSD_WIDTH, OSD_HEIGHT, 14, 14);
            SelectObject(hdc, old_brush);
            SelectObject(hdc, old_pen);
            DeleteObject(border_pen as _);

            SetBkMode(hdc, TRANSPARENT as i32);

            let content = OSD_CONTENT.with(|c| c.borrow().clone());
            let font_name = to_wide("Segoe UI");

            // Title text (Semibold, white)
            let title_font = CreateFontW(
                -15,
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
            let old_font = SelectObject(hdc, title_font as _);
            SetTextColor(hdc, rgb(245, 245, 250));

            let mut title_rect = RECT {
                left: 16,
                top: 12,
                right: if content.liked {
                    OSD_WIDTH - 36
                } else {
                    OSD_WIDTH - 14
                },
                bottom: 36,
            };
            let title_w = to_wide(&content.title);
            DrawTextW(
                hdc,
                title_w.as_ptr(),
                (title_w.len().saturating_sub(1)) as i32,
                &mut title_rect,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            );

            // Subtitle / Artist text (Regular, cool gray)
            let sub_font = CreateFontW(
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
            SelectObject(hdc, sub_font as _);
            SetTextColor(hdc, rgb(166, 167, 175));

            let mut sub_rect = RECT {
                left: 16,
                top: 38,
                right: OSD_WIDTH - 14,
                bottom: 60,
            };
            let sub_w = to_wide(&content.subtitle);
            DrawTextW(
                hdc,
                sub_w.as_ptr(),
                (sub_w.len().saturating_sub(1)) as i32,
                &mut sub_rect,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            );

            // Liked heart badge in lime
            if content.liked {
                SelectObject(hdc, title_font as _);
                SetTextColor(hdc, rgb(202, 255, 54));
                let mut heart_rect = RECT {
                    left: OSD_WIDTH - 34,
                    top: 12,
                    right: OSD_WIDTH - 12,
                    bottom: 36,
                };
                let heart_w = to_wide("♥");
                DrawTextW(
                    hdc,
                    heart_w.as_ptr(),
                    (heart_w.len().saturating_sub(1)) as i32,
                    &mut heart_rect,
                    DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                );
            }

            SelectObject(hdc, old_font);
            DeleteObject(title_font as _);
            DeleteObject(sub_font as _);
            EndPaint(hwnd, &ps);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
