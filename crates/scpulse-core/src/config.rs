use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OsdCorner {
    TopRight,
    BottomRight,
    TopLeft,
    BottomLeft,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HotkeyConfig {
    pub play_pause: String,
    pub next_track: String,
    pub prev_track: String,
    pub volume_up: String,
    pub volume_down: String,
    pub toggle_like: String,
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        Self {
            play_pause: "Ctrl+Alt+Space".to_string(),
            next_track: "Ctrl+Alt+ArrowRight".to_string(),
            prev_track: "Ctrl+Alt+ArrowLeft".to_string(),
            volume_up: "Ctrl+Alt+ArrowUp".to_string(),
            volume_down: "Ctrl+Alt+ArrowDown".to_string(),
            toggle_like: "Ctrl+Alt+KeyL".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    /// Linear UI volume [0.0..=1.0], mapped to perceptual curve in audio engine.
    pub volume: f32,
    /// Automatically enqueue SoundCloud Track Station radio when queue ends.
    pub autoplay_station: bool,
    /// Show click-through Borderless in-game OSD toast on track change / like.
    pub osd_enabled: bool,
    /// Screen corner for in-game OSD toast.
    pub osd_corner: OsdCorner,
    /// Duration to display OSD toast in milliseconds.
    pub osd_duration_ms: u64,
    /// Broadcast Now Playing status to local Discord client via Named Pipe.
    pub discord_rpc_enabled: bool,
    /// Destroy UI window & free all textures when minimized/closed to tray.
    pub game_mode_destroy_ui_on_close: bool,
    /// Cached public SoundCloud web client_id for fast cold starts (<50ms).
    pub cached_client_id: Option<String>,
    /// Optional dedicated proxy (`http://127.0.0.1:7897` or `socks5://127.0.0.1:10808`) so games stay direct while SCPulse tunnels SoundCloud.
    /// When `None`, SCPulse automatically uses Windows System Proxy settings.
    #[serde(default)]
    pub proxy_url: Option<String>,
    /// Configurable global hotkeys.
    pub hotkeys: HotkeyConfig,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            volume: 0.70,
            autoplay_station: true,
            osd_enabled: true,
            osd_corner: OsdCorner::TopRight,
            osd_duration_ms: 3000,
            discord_rpc_enabled: true,
            game_mode_destroy_ui_on_close: true,
            cached_client_id: None,
            proxy_url: None,
            hotkeys: HotkeyConfig::default(),
        }
    }
}
