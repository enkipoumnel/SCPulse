use crate::config::{AppConfig, EqSettings};
use crate::models::{ArtistProfile, FavoriteArtist, Playlist, Track, UserProfile};

/// Window lifecycle commands from the System Tray into the `iced` GUI daemon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiWindowCommand {
    OpenOrFocus,
    Exit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepeatMode {
    Off,
    All,
    One,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackStatus {
    Stopped,
    Buffering,
    Playing,
    Paused,
}

#[derive(Debug, Clone)]
pub struct PlayerSnapshot {
    pub status: PlaybackStatus,
    pub current_track: Option<Track>,
    pub position_ms: u64,
    pub volume: f32,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub queue_index: usize,
}

impl Default for PlayerSnapshot {
    fn default() -> Self {
        Self {
            status: PlaybackStatus::Stopped,
            current_track: None,
            position_ms: 0,
            volume: 0.70,
            shuffle: false,
            repeat: RepeatMode::Off,
            queue_index: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub enum PlayerCommand {
    PlayQueue {
        tracks: Vec<Track>,
        start_index: usize,
    },
    TogglePlayPause,
    Pause,
    Resume,
    Stop,
    Next,
    Previous,
    Seek(u64),
    SetVolume(f32),
    AdjustVolume(f32),
    SetEqualizer(EqSettings),
    SetShuffle(bool),
    SetRepeat(RepeatMode),
    ToggleLikeCurrent,
    ToggleLikeTrack(Box<Track>),
    SolveCaptcha {
        url: String,
        retry_like: Option<(u64, bool)>,
    },
    LoginWithWebView,
    SetOAuthToken(String),
    Logout,
    SyncAccount,
    Search(String),
    PlayGenreMix {
        title: String,
        query: String,
    },
    ResolveUrl(String),
    OpenArtist {
        artist_id: Option<u64>,
        artist_name: String,
        track_permalink_url: Option<String>,
    },
    ToggleFavoriteArtist(Box<FavoriteArtist>),
    StartMyWave {
        refresh: bool,
    },
    SetOutputDevice(Option<String>),
    SetAutostart(bool),
    UpdateConfig(Box<AppConfig>),
    OpenExternalUrl(String),
    ClearAudioCache,
    Shutdown,
}

#[derive(Debug, Clone)]
pub enum CoreEvent {
    StateChanged(Box<PlayerSnapshot>),
    PositionSync(u64),
    TrackStarted(Box<Track>),
    AccountSynced(UserProfile),
    LikesUpdated(Vec<Track>),
    PlaylistsUpdated(Vec<Playlist>),
    StreamFeedUpdated(Vec<Track>),
    SearchResults {
        query: String,
        tracks: Vec<Track>,
    },
    ArtistLoaded(Box<ArtistProfile>),
    FavoriteArtistsUpdated(Vec<FavoriteArtist>),
    WaveUpdated {
        tracks: Vec<Track>,
        auto_started: bool,
    },
    LikeToggled {
        track_id: u64,
        title: String,
        liked: bool,
    },
    AuthStatusChanged {
        authenticated: bool,
        username: Option<String>,
    },
    ShowOsdToast {
        title: String,
        subtitle: String,
        liked: bool,
    },
    CaptchaRequired {
        url: String,
        track_id: u64,
        target_liked: bool,
    },
    QueueUpdated(Vec<Track>),
    AudioCacheSizeUpdated(u64),
    ConfigUpdated(Box<AppConfig>),
    SyncFinished {
        ok: bool,
    },
    AuthExpired,
    Notice(String),
    Error(String),
}
