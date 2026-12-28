use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OsdCorner {
    TopRight,
    BottomRight,
    TopLeft,
    BottomLeft,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct HotkeyConfig {
    pub play_pause: String,
    pub next_track: String,
    pub prev_track: String,
    pub volume_up: String,
    pub volume_down: String,
    pub toggle_like: String,
    pub duck: String,
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        Self {
            play_pause: "Ctrl+Alt+Space".to_string(),
            next_track: "Ctrl+Alt+ArrowRight".to_string(),
            prev_track: "Ctrl+Alt+ArrowLeft".to_string(),
            volume_up: "Ctrl+Alt+ArrowUp".to_string(),
            volume_down: "Ctrl+Alt+ArrowDown".to_string(),
            duck: "Ctrl+Alt+KeyM".into(),
            toggle_like: "Ctrl+Alt+KeyL".to_string(),
        }
    }
}

/// 5-band graphic/parametric equalizer configuration (`[60 Hz, 230 Hz, 910 Hz, 3.6 kHz, 14 kHz]`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EqSettings {
    pub enabled: bool,
    pub preset: String,
    /// Per-band gain in dB (`-12.0..=+12.0`).
    pub bands_db: [f32; 5],
}

impl Default for EqSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            preset: "Плоский".to_string(),
            bands_db: [0.0; 5],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    /// Linear UI volume [0.0..=1.0], mapped to perceptual curve in audio engine.
    pub volume: f32,
    pub appearance: Appearance,
    pub discord_duck: bool,
    pub karaoke: bool,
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
    /// Cache finished tracks on disk so favorite tracks replay with 0 network/ping impact during online games.
    #[serde(default = "default_true")]
    pub offline_cache_enabled: bool,
    /// Maximum disk cache size in megabytes (LRU eviction).
    #[serde(default = "default_cache_max_mb")]
    pub offline_cache_max_mb: u32,
    /// Optional WASAPI audio output device name (`None` = Windows Default Output Device).
    #[serde(default)]
    pub output_device: Option<String>,
    /// Start SCPulse automatically with Windows minimized to System Tray (Game Mode).
    #[serde(default)]
    pub autostart_minimized: bool,
    /// Configurable global hotkeys.
    pub hotkeys: HotkeyConfig,
    /// Real-time 5-band audio equalizer settings.
    #[serde(default)]
    pub equalizer: EqSettings,
    /// Festive Winter Mode with falling snow overlay and frosty ice-violet accents.
    #[serde(default)]
    pub winter_mode: bool,
    /// Enable Bass-Nation particles, cover pump, and shockwaves in Fullscreen Track view.
    #[serde(default = "default_true")]
    pub fullscreen_visualizer: bool,
    /// Smooth crossfade duration between tracks in seconds (`0` = off, `1..=5` seconds).
    #[serde(default = "default_crossfade_secs")]
    pub crossfade_secs: u8,
}

fn default_true() -> bool {
    true
}

fn default_cache_max_mb() -> u32 {
    500
}

fn default_crossfade_secs() -> u8 {
    3
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            volume: 0.70,
            appearance: Appearance::default(),
            discord_duck: false,
            karaoke: true,
            autoplay_station: true,
            osd_enabled: true,
            osd_corner: OsdCorner::TopRight,
            osd_duration_ms: 3000,
            discord_rpc_enabled: true,
            game_mode_destroy_ui_on_close: true,
            cached_client_id: None,
            proxy_url: None,
            offline_cache_enabled: true,
            offline_cache_max_mb: 500,
            output_device: None,
            autostart_minimized: false,
            hotkeys: HotkeyConfig::default(),
            equalizer: EqSettings::default(),
            winter_mode: false,
            fullscreen_visualizer: true,
            crossfade_secs: 3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Palette {
    #[default]
    Pulse,
    Amoled,
    Midnight,
    Frost,
    Graphite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Appearance {
    pub palette: Palette,
    pub dynamic: bool,
    pub background: Option<[u8; 3]>,
    pub accent: Option<[u8; 3]>,
}
