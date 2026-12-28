use scpulse_core::{Playlist, StreamProtocol, Track, Transcoding, UserProfile};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct RawUser {
    pub id: u64,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub permalink: String,
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub track_likes_count: Option<u32>,
    #[serde(default)]
    pub likes_count: Option<u32>,
    #[serde(default)]
    pub playlist_count: Option<u32>,
}

impl From<RawUser> for UserProfile {
    fn from(raw: RawUser) -> Self {
        Self {
            id: raw.id,
            username: raw.username,
            permalink: raw.permalink,
            avatar_url: raw.avatar_url,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct RawFormat {
    #[serde(default)]
    pub protocol: String,
    #[serde(default)]
    pub mime_type: String,
}

#[derive(Debug, Deserialize)]
pub struct RawTranscoding {
    #[serde(default)]
    pub snipped: bool,
    pub duration: Option<u64>,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub preset: String,
    #[serde(default)]
    pub quality: String,
    pub format: Option<RawFormat>,
}

#[derive(Debug, Deserialize)]
pub struct RawMedia {
    #[serde(default)]
    pub transcodings: Vec<RawTranscoding>,
}

#[derive(Debug, Deserialize)]
pub struct RawUserBadges {
    #[serde(default)]
    pub verified: bool,
}

#[derive(Debug, Deserialize)]
pub struct RawArtistUser {
    pub id: u64,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub permalink: String,
    #[serde(default)]
    pub permalink_url: String,
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub followers_count: u64,
    #[serde(default)]
    pub track_count: u32,
    #[serde(default)]
    pub verified: bool,
    pub badges: Option<RawUserBadges>,
    pub city: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RawTrackUser {
    #[serde(default)]
    pub id: Option<u64>,
    #[serde(default)]
    pub username: String,
    pub avatar_url: Option<String>,
}

/// Note: SoundCloud playlists sometimes return stub track objects containing only `{ "id": 12345 }`.
/// All other fields are defaulted so we can detect stubs (`title.is_empty() && media.is_none()`) and batch-hydrate them.
#[derive(Debug, Deserialize)]
pub struct RawTrack {
    pub policy: Option<String>,
    pub id: u64,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub duration: u64,
    #[serde(default)]
    pub full_duration: Option<u64>,
    #[serde(default)]
    pub playback_count: Option<u64>,
    pub artwork_url: Option<String>,
    pub waveform_url: Option<String>,
    #[serde(default)]
    pub permalink_url: String,
    pub track_authorization: Option<String>,
    pub user: Option<RawTrackUser>,
    pub media: Option<RawMedia>,
}

impl RawTrack {
    pub fn is_stub(&self) -> bool {
        self.title.is_empty() && self.media.is_none()
    }

    pub fn into_track(self, liked: bool) -> Track {
        let user_avatar = self.user.as_ref().and_then(|u| u.avatar_url.clone());
        let artist_id = self.user.as_ref().and_then(|u| u.id);
        let artist = self
            .user
            .map(|u| u.username)
            .unwrap_or_else(|| "Unknown Artist".to_string());

        let full_ms = self.full_duration.unwrap_or(self.duration);
        let snip = self.policy.as_deref() == Some("SNIP");
        let transcodings = self
            .media
            .map(|m| {
                m.transcodings
                    .into_iter()
                    .filter(|t| !t.url.is_empty())
                    .map(|t| {
                        let (proto_str, mime_type) = t
                            .format
                            .map(|f| (f.protocol, f.mime_type))
                            .unwrap_or_default();
                        let protocol = match proto_str.as_str() {
                            "hls" => StreamProtocol::Hls,
                            "progressive" => StreamProtocol::Progressive,
                            other => StreamProtocol::Other(other.to_string()),
                        };
                        Transcoding {
                            preview_ms: if t.snipped
                                || snip
                                || t.url.contains("/preview/")
                                || (full_ms > 33_000
                                    && t.duration.is_some_and(|d| (29_000..=31_000).contains(&d)))
                            {
                                Some(
                                    [t.duration.unwrap_or(0), self.duration, 30_000]
                                        .into_iter()
                                        .find(|&ms| ms > 0 && ms < full_ms)
                                        .unwrap_or(30_000),
                                )
                            } else {
                                None
                            },
                            url: t.url,
                            protocol,
                            mime_type,
                            preset: t.preset,
                            quality: t.quality,
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();

        Track {
            id: self.id,
            title: self.title,
            artist,
            artist_id,
            duration_ms: self.full_duration.unwrap_or(self.duration),
            playback_count: self.playback_count,
            artwork_url: self.artwork_url.or(user_avatar),
            waveform_url: self.waveform_url,
            permalink_url: self.permalink_url,
            liked,
            track_authorization: self.track_authorization,
            transcodings,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct RawPlaylist {
    pub last_modified: Option<String>,
    pub id: u64,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub track_count: u32,
    pub artwork_url: Option<String>,
    #[serde(default)]
    pub permalink_url: String,
    pub user: Option<RawTrackUser>,
    #[serde(default)]
    pub tracks: Vec<RawTrack>,
}

impl RawPlaylist {
    pub fn into_playlist(self) -> Playlist {
        let fallback_art = self
            .tracks
            .iter()
            .find_map(|t| t.artwork_url.clone())
            .or_else(|| self.user.as_ref().and_then(|u| u.avatar_url.clone()));
        let author = self
            .user
            .map(|u| u.username)
            .unwrap_or_else(|| "SoundCloud".to_string());
        let tracks: Vec<Track> = self
            .tracks
            .into_iter()
            .map(|rt| rt.into_track(false))
            .collect();
        let count = if self.track_count > 0 {
            self.track_count
        } else {
            tracks.len() as u32
        };

        Playlist {
            last_modified: self.last_modified,
            id: self.id,
            title: self.title,
            author,
            track_count: count,
            artwork_url: self.artwork_url.or(fallback_art),
            permalink_url: self.permalink_url,
            tracks,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(bound(deserialize = "T: serde::Deserialize<'de>"))]
pub struct PaginatedResponse<T> {
    #[serde(default)]
    pub collection: Vec<T>,
    pub next_href: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct LikeTrackItem {
    pub track: Option<RawTrack>,
}

#[derive(Debug, Deserialize)]
pub struct LikePlaylistItem {
    pub playlist: Option<RawPlaylist>,
}

#[derive(Debug, Deserialize)]
pub struct StreamFeedItem {
    pub track: Option<RawTrack>,
}

#[derive(Debug, Deserialize)]
pub struct StreamUrlResponse {
    pub url: String,
}
