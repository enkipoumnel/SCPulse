use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum StreamProtocol {
    Hls,
    Progressive,
    Other(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Transcoding {
    pub url: String,
    pub protocol: StreamProtocol,
    pub mime_type: String,
    pub preset: String,
    pub quality: String,
    pub is_legacy_transcoding: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Track {
    pub id: u64,
    pub urn: Option<String>,
    pub title: String,
    pub artist: String,
    pub artist_id: u64,
    pub duration_ms: u64,
    pub artwork_url: Option<String>,
    pub waveform_url: Option<String>,
    pub permalink_url: String,
    pub genre: Option<String>,
    pub streamable: bool,
    pub liked: bool,
    pub playback_count: Option<u64>,
    pub likes_count: Option<u64>,
    pub track_authorization: Option<String>,
    pub transcodings: Vec<Transcoding>,
}

impl Track {
    /// Lightweight 47x47 badge thumbnail URL to keep list view RAM under a few megabytes.
    pub fn artwork_small(&self) -> Option<String> {
        self.artwork_url
            .as_ref()
            .map(|url| url.replace("-large.", "-badge."))
    }

    /// High-resolution 300x300 artwork URL for Now Playing bar, SMTC, and Discord Rich Presence.
    pub fn artwork_high(&self) -> Option<String> {
        self.artwork_url
            .as_ref()
            .map(|url| url.replace("-large.", "-t300x300."))
    }

    /// Formats duration_ms as `MM:SS` or `H:MM:SS`.
    pub fn duration_formatted(&self) -> String {
        format_duration_ms(self.duration_ms)
    }
}

pub fn format_duration_ms(ms: u64) -> String {
    let total_secs = ms / 1000;
    let hours = total_secs / 3600;
    let mins = (total_secs % 3600) / 60;
    let secs = total_secs % 60;
    if hours > 0 {
        format!("{hours}:{mins:02}:{secs:02}")
    } else {
        format!("{mins:02}:{secs:02}")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Playlist {
    pub id: u64,
    pub title: String,
    pub author: String,
    pub track_count: u32,
    pub artwork_url: Option<String>,
    pub permalink_url: String,
    pub is_album: bool,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserProfile {
    pub id: u64,
    pub username: String,
    pub permalink: String,
    pub avatar_url: Option<String>,
    pub likes_count: u32,
    pub playlists_count: u32,
}
