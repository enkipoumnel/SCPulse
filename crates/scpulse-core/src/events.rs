use crate::models::{Playlist, Track, UserProfile};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RepeatMode {
    Off,
    All,
    One,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlaybackStatus {
    Stopped,
    Buffering,
    Playing,
    Paused,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerSnapshot {
    pub status: PlaybackStatus,
    pub current_track: Option<Track>,
    pub position_ms: u64,
    pub buffered_ms: u64,
    pub volume: f32,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub queue_len: usize,
    pub queue_index: usize,
}

impl Default for PlayerSnapshot {
    fn default() -> Self {
        Self {
            status: PlaybackStatus::Stopped,
            current_track: None,
            position_ms: 0,
            buffered_ms: 0,
            volume: 0.70,
            shuffle: false,
            repeat: RepeatMode::Off,
            queue_len: 0,
            queue_index: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub enum PlayerCommand {
    PlayTrack(Box<Track>),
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
    ResolveUrl(String),
    SetOutputDevice(Option<String>),
    SetAutostart(bool),
    ClearAudioCache,
    Shutdown,
}

#[derive(Debug, Clone)]
pub enum CoreEvent {
    StateChanged(PlayerSnapshot),
    TrackStarted(Box<Track>),
    AccountSynced(UserProfile),
    LikesUpdated(Vec<Track>),
    PlaylistsUpdated(Vec<Playlist>),
    StreamFeedUpdated(Vec<Track>),
    SearchResults {
        query: String,
        tracks: Vec<Track>,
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
        artwork_url: Option<String>,
        liked: bool,
    },
    CaptchaRequired {
        url: String,
        track_id: u64,
        target_liked: bool,
    },
    AudioCacheSizeUpdated(u64),
    Error(String),
}
