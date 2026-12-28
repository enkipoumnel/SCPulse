use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum StreamProtocol {
    Hls,
    Progressive,
    Other(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Transcoding {
    #[serde(default)]
    pub preview_ms: Option<u64>,
    pub url: String,
    pub protocol: StreamProtocol,
    pub mime_type: String,
    pub preset: String,
    pub quality: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Track {
    pub id: u64,
    pub title: String,
    pub artist: String,
    #[serde(default)]
    pub artist_id: Option<u64>,
    pub duration_ms: u64,
    #[serde(default)]
    pub playback_count: Option<u64>,
    pub artwork_url: Option<String>,
    pub waveform_url: Option<String>,
    pub permalink_url: String,
    pub liked: bool,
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
    #[serde(default)]
    pub last_modified: Option<String>,
    pub id: u64,
    pub title: String,
    pub author: String,
    pub track_count: u32,
    pub artwork_url: Option<String>,
    pub permalink_url: String,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserProfile {
    pub id: u64,
    pub username: String,
    pub permalink: String,
    #[serde(default)]
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArtistProfile {
    pub id: u64,
    pub username: String,
    pub permalink: String,
    pub permalink_url: String,
    pub avatar_url: Option<String>,
    pub followers_count: u64,
    pub track_count: u32,
    pub verified: bool,
    pub city: Option<String>,
    pub description: Option<String>,
    pub popular_tracks: Vec<Track>,
    pub latest_tracks: Vec<Track>,
}

impl ArtistProfile {
    /// High-resolution 500x500 avatar URL for the artist profile banner.
    pub fn avatar_hd(&self) -> Option<String> {
        self.avatar_url.as_ref().map(|url| {
            url.replace("-large.", "-t500x500.")
                .replace("-t300x300.", "-t500x500.")
                .replace("-badge.", "-t500x500.")
        })
    }

    pub fn to_favorite(&self) -> FavoriteArtist {
        FavoriteArtist {
            id: self.id,
            username: self.username.clone(),
            permalink: self.permalink.clone(),
            permalink_url: self.permalink_url.clone(),
            avatar_url: self.avatar_url.clone(),
            followers_count: self.followers_count,
            verified: self.verified,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FavoriteArtist {
    pub id: u64,
    pub username: String,
    pub permalink: String,
    pub permalink_url: String,
    pub avatar_url: Option<String>,
    pub followers_count: u64,
    pub verified: bool,
}

impl FavoriteArtist {
    pub fn avatar_medium(&self) -> Option<String> {
        self.avatar_url.as_ref().map(|url| {
            url.replace("-large.", "-t300x300.")
                .replace("-badge.", "-t300x300.")
        })
    }
}
