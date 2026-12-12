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
            likes_count: raw.track_likes_count.or(raw.likes_count).unwrap_or(0),
            playlists_count: raw.playlist_count.unwrap_or(0),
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
    pub url: String,
    #[serde(default)]
    pub preset: String,
    #[serde(default)]
    pub quality: String,
    #[serde(default)]
    pub is_legacy_transcoding: bool,
    pub format: Option<RawFormat>,
}

#[derive(Debug, Deserialize)]
pub struct RawMedia {
    #[serde(default)]
    pub transcodings: Vec<RawTranscoding>,
}

#[derive(Debug, Deserialize)]
pub struct RawTrackUser {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub username: String,
    pub avatar_url: Option<String>,
}

/// Note: SoundCloud playlists sometimes return stub track objects containing only `{ "id": 12345 }`.
/// All other fields are defaulted so we can detect stubs (`title.is_empty() && media.is_none()`) and batch-hydrate them.
#[derive(Debug, Deserialize)]
pub struct RawTrack {
    pub id: u64,
    pub urn: Option<String>,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub duration: u64,
    #[serde(default)]
    pub full_duration: Option<u64>,
    pub artwork_url: Option<String>,
    pub waveform_url: Option<String>,
    #[serde(default)]
    pub permalink_url: String,
    pub genre: Option<String>,
    #[serde(default)]
    pub streamable: Option<bool>,
    pub playback_count: Option<u64>,
    pub likes_count: Option<u64>,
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
        let (artist_id, artist) = self
            .user
            .map(|u| (u.id, u.username))
            .unwrap_or_else(|| (0, "Unknown Artist".to_string()));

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
                            url: t.url,
                            protocol,
                            mime_type,
                            preset: t.preset,
                            quality: t.quality,
                            is_legacy_transcoding: t.is_legacy_transcoding,
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();

        Track {
            id: self.id,
            urn: self.urn,
            title: self.title,
            artist,
            artist_id,
            duration_ms: self.full_duration.unwrap_or(self.duration),
            artwork_url: self.artwork_url.or(user_avatar),
            waveform_url: self.waveform_url,
            permalink_url: self.permalink_url,
            genre: self.genre,
            streamable: self.streamable.unwrap_or(true),
            liked,
            playback_count: self.playback_count,
            likes_count: self.likes_count,
            track_authorization: self.track_authorization,
            transcodings,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct RawPlaylist {
    pub id: u64,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub track_count: u32,
    pub artwork_url: Option<String>,
    #[serde(default)]
    pub permalink_url: String,
    #[serde(default)]
    pub is_album: bool,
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
            id: self.id,
            title: self.title,
            author,
            track_count: count,
            artwork_url: self.artwork_url.or(fallback_art),
            permalink_url: self.permalink_url,
            is_album: self.is_album,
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
    #[serde(rename = "type", default)]
    pub item_type: String,
    pub track: Option<RawTrack>,
}

#[derive(Debug, Deserialize)]
pub struct StreamUrlResponse {
    pub url: String,
}
