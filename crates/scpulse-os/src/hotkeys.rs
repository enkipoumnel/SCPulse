use scpulse_core::{HotkeyConfig, PlayerCommand};
use tracing::{info, warn};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN,
    VK_DOWN, VK_F1, VK_LEFT, VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK,
    VK_OEM_MINUS, VK_OEM_PLUS, VK_RIGHT, VK_SPACE, VK_UP,
};

pub const HK_PLAY_PAUSE: i32 = 1;
pub const HK_NEXT: i32 = 2;
pub const HK_PREV: i32 = 3;
pub const HK_VOL_UP: i32 = 4;
pub const HK_VOL_DOWN: i32 = 5;
pub const HK_DUCK: i32 = 7;
pub const HK_TOGGLE_LIKE: i32 = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParsedHotkey {
    pub modifiers: u32,
    pub vk: u32,
}

/// Parses human-readable hotkey specs like `"Ctrl+Alt+ArrowRight"`, `"Ctrl+Alt+KeyL"`, `"Ctrl+Alt+Space"`.
pub fn parse_hotkey_spec(spec: &str, allow_repeat: bool) -> Option<ParsedHotkey> {
    let mut modifiers = if allow_repeat { 0 } else { MOD_NOREPEAT };
    let mut vk: Option<u32> = None;

    for raw_part in spec.split('+') {
        let part = raw_part.trim().to_ascii_lowercase();
        match part.as_str() {
            "" => continue,
            "ctrl" | "control" => modifiers |= MOD_CONTROL,
            "alt" => modifiers |= MOD_ALT,
            "shift" => modifiers |= MOD_SHIFT,
            "win" | "super" | "meta" => modifiers |= MOD_WIN,
            "space" => vk = Some(VK_SPACE as u32),
            "arrowright" | "right" => vk = Some(VK_RIGHT as u32),
            "arrowleft" | "left" => vk = Some(VK_LEFT as u32),
            "arrowup" | "up" => vk = Some(VK_UP as u32),
            "arrowdown" | "down" => vk = Some(VK_DOWN as u32),
            "plus" | "equal" | "=" | "+" => vk = Some(VK_OEM_PLUS as u32),
            "minus" | "-" => vk = Some(VK_OEM_MINUS as u32),
            "mediaplaypause" => vk = Some(VK_MEDIA_PLAY_PAUSE as u32),
            "medianexttrack" => vk = Some(VK_MEDIA_NEXT_TRACK as u32),
            "mediaprevtrack" => vk = Some(VK_MEDIA_PREV_TRACK as u32),
            other => {
                // Handle "keyl" -> 'L' or single ASCII letter/digit 'l', '5'
                let stripped = other.strip_prefix("key").unwrap_or(other);
                if stripped.len() == 1 {
                    let ch = stripped.as_bytes()[0].to_ascii_uppercase();
                    if ch.is_ascii_uppercase() || ch.is_ascii_digit() {
                        vk = Some(ch as u32);
                        continue;
                    }
                }
                // Handle F1..F12
                if let Some(num_str) = other.strip_prefix('f') {
                    if let Ok(n) = num_str.parse::<u32>() {
                        if (1..=12).contains(&n) {
                            vk = Some((VK_F1 as u32) + (n - 1));
                            continue;
                        }
                    }
                }
                return None;
            }
        }
    }

    vk.map(|code| ParsedHotkey {
        modifiers,
        vk: code,
    })
}

/// # Safety
/// Must be called on the thread that owns `hwnd`, with a valid window handle.
/// Registers all configured global gaming hotkeys on the Win32 message-only window (`hwnd`).
/// Returns the list of successfully registered hotkey IDs so they can be unregistered on exit.
pub unsafe fn register_all_hotkeys(hwnd: HWND, cfg: &HotkeyConfig) -> Vec<i32> {
    let specs: [(i32, &str, bool); 7] = [
        (HK_PLAY_PAUSE, &cfg.play_pause, false),
        (HK_NEXT, &cfg.next_track, false),
        (HK_PREV, &cfg.prev_track, false),
        (HK_VOL_UP, &cfg.volume_up, true),
        (HK_VOL_DOWN, &cfg.volume_down, true),
        (HK_TOGGLE_LIKE, &cfg.toggle_like, false),
        (HK_DUCK, &cfg.duck, false),
    ];

    let mut registered = Vec::with_capacity(specs.len());
    for (id, spec, allow_repeat) in specs {
        match parse_hotkey_spec(spec, allow_repeat) {
            Some(parsed) => {
                let ok = RegisterHotKey(hwnd, id, parsed.modifiers, parsed.vk);
                if ok != 0 {
                    registered.push(id);
                } else {
                    warn!(
                        "Could not register global hotkey '{spec}' (already bound by another app)"
                    );
                }
            }
            None => warn!("Invalid hotkey spec in config: '{spec}'"),
        }
    }

    info!(
        "Registered {}/{} global gaming hotkeys (Ctrl+Alt+Space/Arrows/L/M)",
        registered.len(),
        specs.len()
    );
    registered
}

/// # Safety
/// Must be called on the thread that owns `hwnd`, with a valid window handle.
pub unsafe fn unregister_all_hotkeys(hwnd: HWND, ids: &[i32]) {
    for &id in ids {
        UnregisterHotKey(hwnd, id);
    }
}

pub fn command_for_hotkey_id(id: i32) -> Option<PlayerCommand> {
    match id {
        HK_PLAY_PAUSE => Some(PlayerCommand::TogglePlayPause),
        HK_NEXT => Some(PlayerCommand::Next),
        HK_PREV => Some(PlayerCommand::Previous),
        HK_VOL_UP => Some(PlayerCommand::AdjustVolume(0.05)),
        HK_VOL_DOWN => Some(PlayerCommand::AdjustVolume(-0.05)),
        HK_DUCK => Some(PlayerCommand::ToggleDuck),
        HK_TOGGLE_LIKE => Some(PlayerCommand::ToggleLikeCurrent),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_default_gaming_hotkeys() {
        let cfg = HotkeyConfig::default();

        let play = parse_hotkey_spec(&cfg.play_pause, false).unwrap();
        assert_eq!(play.vk, VK_SPACE as u32);
        assert_eq!(play.modifiers, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT);

        let next = parse_hotkey_spec(&cfg.next_track, false).unwrap();
        assert_eq!(next.vk, VK_RIGHT as u32);

        let vol_up = parse_hotkey_spec(&cfg.volume_up, true).unwrap();
        assert_eq!(vol_up.vk, VK_UP as u32);
        assert_eq!(vol_up.modifiers, MOD_CONTROL | MOD_ALT);

        let like = parse_hotkey_spec(&cfg.toggle_like, false).unwrap();
        assert_eq!(like.vk, b'L' as u32);
    }
}
