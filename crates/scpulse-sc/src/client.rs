use crate::api_types::{
    LikePlaylistItem, LikeTrackItem, PaginatedResponse, RawArtistUser, RawPlaylist, RawTrack,
    RawUser, StreamFeedItem, StreamUrlResponse,
};
use reqwest::{header, StatusCode};
use scpulse_core::{
    ArtistProfile, FavoriteArtist, Playlist, StreamProtocol, Track, Transcoding, UserProfile,
};
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;
use thiserror::Error;
use tokio::sync::RwLock;
use tracing::{debug, info, warn};

const SC_BASE_WEB: &str = "https://soundcloud.com";
const SC_API_PUBLIC: &str = "https://api.soundcloud.com";
const SC_API_V2: &str = "https://api-v2.soundcloud.com";
pub const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

#[derive(Debug, Error)]
pub enum ScError {
    #[error("Network error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("Could not extract SoundCloud public client_id from web assets")]
    ClientIdNotFound,
    #[error("Authentication required or OAuth token expired (HTTP {0})")]
    Unauthorized(u16),
    #[error("SoundCloud API returned status {status}: {body}")]
    ApiStatus { status: u16, body: String },
    #[error("SoundCloud requested human CAPTCHA verification")]
    CaptchaBlocked(String),
    #[error("Track '{0}' has no compatible pure-Rust stream (MP3/AAC) or is geo-blocked")]
    NoCompatibleStream(String),
    #[error("Invalid URL or resource type: {0}")]
    InvalidResource(String),
}

#[derive(Debug, Clone)]
pub struct ResolvedStream {
    pub url: String,
    pub protocol: StreamProtocol,
    pub mime_type: String,
}

#[derive(Debug, Clone)]
pub enum ResolvedResource {
    Track(Track),
    Playlist(Playlist),
}

#[derive(Clone)]
pub struct SoundCloudClient {
    http: reqwest::Client,
    client_id: Arc<RwLock<Option<String>>>,
    oauth_token: Arc<RwLock<Option<String>>>,
    datadome_cookie: Arc<RwLock<Option<String>>>,
}

impl SoundCloudClient {
    pub fn new(
        cached_client_id: Option<String>,
        oauth_token: Option<String>,
        proxy_url: Option<&str>,
    ) -> Result<Self, ScError> {
        let mut default_headers = header::HeaderMap::new();
        default_headers.insert(
            header::ORIGIN,
            header::HeaderValue::from_static("https://soundcloud.com"),
        );
        default_headers.insert(
            header::REFERER,
            header::HeaderValue::from_static("https://soundcloud.com/"),
        );

        let mut builder = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .default_headers(default_headers)
            .pool_max_idle_per_host(4)
            .pool_idle_timeout(Duration::from_secs(20))
            .tcp_keepalive(Duration::from_secs(15))
            .timeout(Duration::from_secs(15));

        if let Some(proxy_str) = proxy_url.filter(|s| !s.trim().is_empty()) {
            info!("Using dedicated SoundCloud proxy: {}", proxy_str.trim());
            builder = builder.proxy(reqwest::Proxy::all(proxy_str.trim())?);
        }

        let http = builder.build()?;

        Ok(Self {
            http,
            client_id: Arc::new(RwLock::new(cached_client_id)),
            oauth_token: Arc::new(RwLock::new(oauth_token)),
            datadome_cookie: Arc::new(RwLock::new(None)),
        })
    }

    pub async fn set_datadome_cookie(&self, cookie: Option<String>) {
        *self.datadome_cookie.write().await = cookie;
    }

    pub fn http_client(&self) -> &reqwest::Client {
        &self.http
    }

    pub async fn set_oauth_token(&self, token: Option<String>) {
        let cleaned = token.map(|t| t.trim().trim_start_matches("OAuth ").trim().to_string());
        *self.oauth_token.write().await = cleaned;
    }

    pub async fn has_oauth_token(&self) -> bool {
        self.oauth_token
            .read()
            .await
            .as_ref()
            .is_some_and(|t| !t.is_empty())
    }

    pub async fn current_client_id(&self) -> Option<String> {
        self.client_id.read().await.clone()
    }

    /// Ensures we have a valid `client_id` (returns cached one or scrapes a fresh one from SoundCloud JS bundles).
    pub async fn ensure_client_id(&self) -> Result<String, ScError> {
        if let Some(existing) = self.client_id.read().await.clone() {
            if !existing.is_empty() {
                return Ok(existing);
            }
        }
        self.refresh_client_id().await
    }

    /// Scrapes a fresh 32-char `client_id` from SoundCloud's public web JS bundles.
    pub async fn refresh_client_id(&self) -> Result<String, ScError> {
        info!("Scraping fresh SoundCloud client_id from public web bundles...");
        let html = self
            .http
            .get(SC_BASE_WEB)
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?;

        let script_urls = extract_sndcdn_script_urls(&html);
        // SoundCloud places app config & client_id in the trailing JS bundles
        for script_url in script_urls.into_iter().rev().take(8) {
            match self.http.get(&script_url).send().await {
                Ok(resp) => {
                    if let Ok(js) = resp.text().await {
                        if let Some(cid) = extract_client_id_from_js(&js) {
                            info!("Resolved fresh SoundCloud client_id ({} chars)", cid.len());
                            *self.client_id.write().await = Some(cid.clone());
                            return Ok(cid);
                        }
                    }
                }
                Err(err) => warn!("Failed to fetch asset bundle {script_url}: {err}"),
            }
        }

        Err(ScError::ClientIdNotFound)
    }

    /// Executes an authenticated/public GET request against `api-v2.soundcloud.com`,
    /// automatically refreshing `client_id` once on HTTP 401/403.
    async fn api_get_json<T: serde::de::DeserializeOwned>(&self, url: &str) -> Result<T, ScError> {
        self.api_get_json_inner(url, true).await
    }

    async fn api_get_json_public<T: serde::de::DeserializeOwned>(
        &self,
        url: &str,
    ) -> Result<T, ScError> {
        self.api_get_json_inner(url, false).await
    }

    async fn api_get_json_inner<T: serde::de::DeserializeOwned>(
        &self,
        url: &str,
        include_oauth: bool,
    ) -> Result<T, ScError> {
        let mut refreshed_client_id = false;
        let mut last_http_err: Option<reqwest::Error> = None;

        for attempt in 0..3 {
            let cid = self.ensure_client_id().await?;
            let full_url = append_query_param(url, "client_id", &cid);

            let mut req = self.http.get(&full_url);
            if include_oauth {
                if is_soundcloud_api_url(&full_url) {
                    if let Some(token) = self.oauth_token.read().await.as_ref() {
                        req = req.header(header::AUTHORIZATION, format!("OAuth {token}"));
                    }
                } else {
                    warn!("Refusing to send OAuth header to non-SoundCloud URL: {full_url}");
                }
            }

            let resp = match req.send().await {
                Ok(r) => r,
                Err(err) => {
                    warn!(
                        "Transient SoundCloud network error (attempt {}/3): {err}",
                        attempt + 1
                    );
                    last_http_err = Some(err);
                    if attempt < 2 {
                        tokio::time::sleep(Duration::from_millis(350 * (attempt as u64 + 1))).await;
                        continue;
                    }
                    break;
                }
            };
            let status = resp.status();

            if (status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN)
                && !refreshed_client_id
            {
                refreshed_client_id = true;
                warn!(
                    "SoundCloud API returned {status}; refreshing client_id and retrying once..."
                );
                if let Err(err) = self.refresh_client_id().await {
                    warn!("Failed to refresh client_id after HTTP {status}: {err}");
                    return Err(ScError::Unauthorized(status.as_u16()));
                }
                continue;
            }

            if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
                return Err(ScError::Unauthorized(status.as_u16()));
            }

            if !status.is_success() {
                let body = resp.text().await.unwrap_or_default();
                return Err(ScError::ApiStatus {
                    status: status.as_u16(),
                    body,
                });
            }

            return Ok(resp.json::<T>().await?);
        }

        if let Some(err) = last_http_err {
            Err(ScError::Http(err))
        } else {
            Err(ScError::Unauthorized(401))
        }
    }

    /// Fetches fresh metadata and `track_authorization` for a single track ID.
    pub async fn get_track(&self, track_id: u64) -> Result<Track, ScError> {
        let url = format!("{SC_API_V2}/tracks/{track_id}");
        let raw: RawTrack = self.api_get_json(&url).await?;
        Ok(raw.into_track(false))
    }

    /// Fetches the authenticated user's SoundCloud profile (`GET /me`).
    pub async fn get_me(&self) -> Result<UserProfile, ScError> {
        let url = format!("{SC_API_V2}/me");
        let raw: RawUser = self.api_get_json(&url).await?;
        Ok(UserProfile::from(raw))
    }

    /// Fetches the user's Liked Tracks (`GET /users/{id}/track_likes`), following cursor pagination up to `max_tracks`.
    pub async fn get_liked_tracks(
        &self,
        user_id: u64,
        max_tracks: usize,
    ) -> Result<Vec<Track>, ScError> {
        let mut next_url = Some(format!(
            "{SC_API_V2}/users/{user_id}/track_likes?limit=200&linked_partitioning=1"
        ));
        let mut tracks = Vec::new();

        while let Some(url) = next_url.take() {
            let page: PaginatedResponse<LikeTrackItem> = self.api_get_json(&url).await?;
            for item in page.collection {
                if let Some(raw_track) = item.track {
                    if !raw_track.is_stub() {
                        tracks.push(raw_track.into_track(true));
                        if tracks.len() >= max_tracks {
                            return Ok(tracks);
                        }
                    }
                }
            }
            next_url = page.next_href;
        }

        Ok(tracks)
    }

    /// Fetches both the user's created playlists and liked playlists/albums.
    pub async fn get_user_playlists(&self, user_id: u64) -> Result<Vec<Playlist>, ScError> {
        let own_url = format!(
            "{SC_API_V2}/users/{user_id}/playlists_without_albums?limit=50&linked_partitioning=1"
        );
        let liked_url = format!(
            "{SC_API_V2}/users/{user_id}/likes/playlists_and_albums?limit=50&linked_partitioning=1"
        );

        let mut playlists = Vec::new();
        let mut seen_ids = HashSet::new();
        let mut own_err: Option<ScError> = None;
        let mut liked_err: Option<ScError> = None;

        match self
            .api_get_json::<PaginatedResponse<RawPlaylist>>(&own_url)
            .await
        {
            Ok(own_page) => {
                for raw_pl in own_page.collection {
                    if seen_ids.insert(raw_pl.id) {
                        playlists.push(raw_pl.into_playlist());
                    }
                }
            }
            Err(ScError::Unauthorized(code)) => return Err(ScError::Unauthorized(code)),
            Err(err) => {
                warn!("Failed to fetch user-created playlists: {err}");
                own_err = Some(err);
            }
        }

        match self
            .api_get_json::<PaginatedResponse<LikePlaylistItem>>(&liked_url)
            .await
        {
            Ok(liked_page) => {
                for item in liked_page.collection {
                    if let Some(raw_pl) = item.playlist {
                        if seen_ids.insert(raw_pl.id) {
                            playlists.push(raw_pl.into_playlist());
                        }
                    }
                }
            }
            Err(ScError::Unauthorized(code)) => return Err(ScError::Unauthorized(code)),
            Err(err) => {
                warn!("Failed to fetch liked playlists/albums: {err}");
                liked_err = Some(err);
            }
        }

        if let (Some(err), Some(_)) = (own_err, liked_err) {
            return Err(err);
        }

        Ok(playlists)
    }

    /// Hydrates stub tracks inside a SoundCloud playlist (where tracks beyond index 4 only carry `id`).
    pub async fn hydrate_playlist_tracks(&self, playlist: &mut Playlist) -> Result<(), ScError> {
        let stub_ids: Vec<u64> = playlist
            .tracks
            .iter()
            .filter(|t| t.title.is_empty() && t.transcodings.is_empty())
            .map(|t| t.id)
            .collect();

        if stub_ids.is_empty() {
            return Ok(());
        }

        debug!(
            "Hydrating {} stub tracks for playlist '{}'",
            stub_ids.len(),
            playlist.title
        );

        let mut hydrated_map = std::collections::HashMap::with_capacity(stub_ids.len());
        for chunk in stub_ids.chunks(50) {
            let ids_csv = chunk
                .iter()
                .map(|id| id.to_string())
                .collect::<Vec<_>>()
                .join(",");
            let url = format!("{SC_API_V2}/tracks?ids={ids_csv}");
            let raw_tracks: Vec<RawTrack> = self.api_get_json(&url).await?;
            for rt in raw_tracks {
                hydrated_map.insert(rt.id, rt.into_track(false));
            }
        }

        for slot in &mut playlist.tracks {
            if slot.title.is_empty() {
                if let Some(full) = hydrated_map.remove(&slot.id) {
                    *slot = full;
                }
            }
        }
        playlist.tracks.retain(|t| !t.title.is_empty());
        Ok(())
    }

    /// Fetches the user's personalized subscription feed (`GET /stream`).
    pub async fn get_stream_feed(&self, limit: usize) -> Result<Vec<Track>, ScError> {
        let url = format!("{SC_API_V2}/stream?limit={limit}&linked_partitioning=1");
        let page: PaginatedResponse<StreamFeedItem> = self.api_get_json(&url).await?;
        let mut tracks = Vec::new();
        let mut seen = HashSet::new();
        for item in page.collection {
            if let Some(raw_track) = item.track {
                if !raw_track.is_stub() && seen.insert(raw_track.id) {
                    tracks.push(raw_track.into_track(false));
                }
            }
        }
        Ok(tracks)
    }

    /// Searches SoundCloud tracks (`GET /search/tracks`).
    pub async fn search_tracks(&self, query: &str, limit: usize) -> Result<Vec<Track>, ScError> {
        let encoded: String = url::form_urlencoded::byte_serialize(query.as_bytes()).collect();
        let url =
            format!("{SC_API_V2}/search/tracks?q={encoded}&limit={limit}&linked_partitioning=1");
        let page: PaginatedResponse<RawTrack> = self.api_get_json(&url).await?;
        Ok(page
            .collection
            .into_iter()
            .filter(|t| !t.is_stub())
            .map(|t| t.into_track(false))
            .collect())
    }

    /// Fetches artists that the authenticated user follows on SoundCloud (`GET /users/{id}/followings`).
    pub async fn get_user_followings(
        &self,
        user_id: u64,
        max_total: usize,
    ) -> Result<Vec<FavoriteArtist>, ScError> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        let mut next_url = Some(format!(
            "{SC_API_V2}/users/{user_id}/followings?limit=100&linked_partitioning=1"
        ));

        while let Some(url) = next_url {
            if out.len() >= max_total {
                break;
            }
            let page: PaginatedResponse<RawArtistUser> = self.api_get_json(&url).await?;
            for user in page.collection {
                if user.id > 0 && seen.insert(user.id) {
                    let verified =
                        user.verified || user.badges.as_ref().is_some_and(|b| b.verified);
                    let permalink_url = if !user.permalink_url.is_empty() {
                        user.permalink_url
                    } else if !user.permalink.is_empty() {
                        format!("{SC_BASE_WEB}/{}", user.permalink)
                    } else {
                        SC_BASE_WEB.to_string()
                    };
                    out.push(FavoriteArtist {
                        id: user.id,
                        username: user.username,
                        permalink: user.permalink,
                        permalink_url,
                        avatar_url: user.avatar_url,
                        followers_count: user.followers_count,
                        verified,
                    });
                }
            }
            next_url = page.next_href.filter(|h| !h.is_empty());
        }
        Ok(out)
    }

    /// Generates a VK-Music-style personalized "My Wave" playlist by pulling related tracks
    /// from multiple liked seed tracks concurrently, deduplicating, and prioritizing fresh
    /// discoveries not yet in the user's likes.
    pub async fn generate_like_wave(
        &self,
        seed_ids: &[u64],
        exclude_ids: &HashSet<u64>,
        target_count: usize,
    ) -> Result<Vec<Track>, ScError> {
        let mut handles = Vec::new();
        for &seed_id in seed_ids.iter().take(5) {
            let sc = self.clone();
            handles.push(tokio::spawn(async move {
                sc.get_track_station(seed_id, 15).await
            }));
        }

        let mut fresh = Vec::new();
        let mut fallback = Vec::new();
        let mut seen = HashSet::new();

        for h in handles {
            if let Ok(Ok(tracks)) = h.await {
                for t in tracks {
                    if !seen.insert(t.id) {
                        continue;
                    }
                    if exclude_ids.contains(&t.id) {
                        fallback.push(t);
                    } else {
                        fresh.push(t);
                    }
                }
            }
        }

        if fresh.len() < 12 {
            fresh.extend(fallback);
        }
        fresh.truncate(target_count);
        Ok(fresh)
    }

    /// Fetches related tracks for endless SoundCloud Track Station autoplay (`GET /tracks/{id}/related`).
    pub async fn get_track_station(
        &self,
        track_id: u64,
        limit: usize,
    ) -> Result<Vec<Track>, ScError> {
        let url =
            format!("{SC_API_V2}/tracks/{track_id}/related?limit={limit}&linked_partitioning=1");
        let page: PaginatedResponse<RawTrack> = self.api_get_json(&url).await?;
        Ok(page
            .collection
            .into_iter()
            .filter(|t| !t.is_stub())
            .map(|t| t.into_track(false))
            .collect())
    }

    /// Fetches an artist's SoundCloud profile along with their popular and latest tracks.
    /// Resolves by `artist_id`, falling back to extracting the user URL from `track_permalink_url`
    /// or searching by `artist_name` so even legacy cached tracks work seamlessly.
    pub async fn get_artist_profile(
        &self,
        artist_id: Option<u64>,
        artist_name: &str,
        track_permalink_url: Option<&str>,
    ) -> Result<ArtistProfile, ScError> {
        let user: RawArtistUser = if let Some(uid) = artist_id {
            let url = format!("{SC_API_V2}/users/{uid}");
            self.api_get_json(&url).await?
        } else if let Some(profile_url) =
            track_permalink_url.and_then(extract_artist_profile_url_from_track)
        {
            let encoded: String =
                url::form_urlencoded::byte_serialize(profile_url.as_bytes()).collect();
            let resolve_url = format!("{SC_API_V2}/resolve?url={encoded}");
            match self.api_get_json::<RawArtistUser>(&resolve_url).await {
                Ok(u) if u.id > 0 => u,
                _ => self.search_artist_user_by_name(artist_name).await?,
            }
        } else {
            self.search_artist_user_by_name(artist_name).await?
        };

        let uid = user.id;
        let top_url = format!("{SC_API_V2}/users/{uid}/toptracks?limit=25&linked_partitioning=1");
        let latest_url = format!("{SC_API_V2}/users/{uid}/tracks?limit=40&linked_partitioning=1");

        let (top_res, latest_res) = tokio::join!(
            self.api_get_json::<PaginatedResponse<RawTrack>>(&top_url),
            self.api_get_json::<PaginatedResponse<RawTrack>>(&latest_url),
        );

        let mut popular_tracks: Vec<Track> = top_res
            .map(|p| {
                p.collection
                    .into_iter()
                    .filter(|t| !t.is_stub())
                    .map(|t| t.into_track(false))
                    .collect()
            })
            .unwrap_or_default();

        let latest_tracks: Vec<Track> = latest_res
            .map(|p| {
                p.collection
                    .into_iter()
                    .filter(|t| !t.is_stub())
                    .map(|t| t.into_track(false))
                    .collect()
            })
            .unwrap_or_default();

        if popular_tracks.is_empty() && !latest_tracks.is_empty() {
            let mut sorted = latest_tracks.clone();
            sorted.sort_by(|a, b| {
                b.playback_count
                    .unwrap_or(0)
                    .cmp(&a.playback_count.unwrap_or(0))
            });
            sorted.truncate(25);
            popular_tracks = sorted;
        }

        let verified = user.verified || user.badges.as_ref().is_some_and(|b| b.verified);
        let permalink_url = if !user.permalink_url.is_empty() {
            user.permalink_url
        } else if !user.permalink.is_empty() {
            format!("{SC_BASE_WEB}/{}", user.permalink)
        } else {
            SC_BASE_WEB.to_string()
        };

        Ok(ArtistProfile {
            id: user.id,
            username: if user.username.is_empty() {
                artist_name.to_string()
            } else {
                user.username
            },
            permalink: user.permalink,
            permalink_url,
            avatar_url: user.avatar_url,
            followers_count: user.followers_count,
            track_count: user.track_count,
            verified,
            city: user.city.filter(|s| !s.trim().is_empty()),
            description: user.description.filter(|s| !s.trim().is_empty()),
            popular_tracks,
            latest_tracks,
        })
    }

    async fn search_artist_user_by_name(&self, artist_name: &str) -> Result<RawArtistUser, ScError> {
        let encoded: String =
            url::form_urlencoded::byte_serialize(artist_name.trim().as_bytes()).collect();
        let url = format!("{SC_API_V2}/search/users?q={encoded}&limit=5&linked_partitioning=1");
        let page: PaginatedResponse<RawArtistUser> = self.api_get_json(&url).await?;
        let lower = artist_name.trim().to_lowercase();
        let mut iter = page.collection.into_iter();
        let first = iter
            .next()
            .ok_or_else(|| ScError::InvalidResource(format!("Artist '{artist_name}' not found")))?;
        if first.username.trim().to_lowercase() == lower {
            return Ok(first);
        }
        for candidate in iter {
            if candidate.username.trim().to_lowercase() == lower {
                return Ok(candidate);
            }
        }
        Ok(first)
    }

    /// Resolves a direct `https://soundcloud.com/...` track or playlist link (`GET /resolve`).
    pub async fn resolve_url(&self, sc_url: &str) -> Result<ResolvedResource, ScError> {
        let encoded: String =
            url::form_urlencoded::byte_serialize(sc_url.trim().as_bytes()).collect();
        let url = format!("{SC_API_V2}/resolve?url={encoded}");
        let val: serde_json::Value = self.api_get_json(&url).await?;

        let kind = val.get("kind").and_then(|k| k.as_str()).unwrap_or_default();
        match kind {
            "track" => {
                let raw: RawTrack = serde_json::from_value(val)
                    .map_err(|e| ScError::InvalidResource(e.to_string()))?;
                Ok(ResolvedResource::Track(raw.into_track(false)))
            }
            "playlist" => {
                let raw: RawPlaylist = serde_json::from_value(val)
                    .map_err(|e| ScError::InvalidResource(e.to_string()))?;
                let mut pl = raw.into_playlist();
                let _ = self.hydrate_playlist_tracks(&mut pl).await;
                Ok(ResolvedResource::Playlist(pl))
            }
            other => Err(ScError::InvalidResource(format!(
                "Unsupported SoundCloud resource kind '{other}'"
            ))),
        }
    }

    /// Likes or unlikes a track on the authenticated user's SoundCloud account.
    /// Uses SoundCloud's official public API (`api.soundcloud.com/likes/tracks/{urn}`) first,
    /// falling back to `api-v2.soundcloud.com` only if the public endpoint rejects the token.
    pub async fn set_track_like(
        &self,
        user_id: u64,
        track_id: u64,
        liked: bool,
    ) -> Result<(), ScError> {
        let token = self
            .oauth_token
            .read()
            .await
            .clone()
            .ok_or(ScError::Unauthorized(401))?;

        // 1) Official SoundCloud Public API (documented REST endpoint, not gated by web frontend WAF)
        let public_url = format!("{SC_API_PUBLIC}/likes/tracks/soundcloud:tracks:{track_id}");
        let public_req = if liked {
            self.http.post(&public_url)
        } else {
            self.http.delete(&public_url)
        }
        .header(header::AUTHORIZATION, format!("OAuth {token}"))
        .header(header::ACCEPT, "application/json; charset=utf-8")
        .header(header::CONTENT_LENGTH, "0");

        if let Ok(resp) = public_req.send().await {
            let status = resp.status().as_u16();
            if resp.status().is_success() || (!liked && status == 404) {
                info!(
                    "Synced track {track_id} like={liked} via official api.soundcloud.com (HTTP {status})"
                );
                return Ok(());
            }
            debug!(
                "Official api.soundcloud.com like returned HTTP {status}; falling back to api-v2"
            );
        }

        // 2) Fallback: api-v2 endpoint
        let cid = self.ensure_client_id().await?;
        let url = format!("{SC_API_V2}/users/{user_id}/track_likes/{track_id}?client_id={cid}");

        let mut req = if liked {
            self.http.put(&url)
        } else {
            self.http.delete(&url)
        };

        req = req
            .header(header::AUTHORIZATION, format!("OAuth {token}"))
            .header(header::CONTENT_LENGTH, "0");

        if let Some(dd) = self.datadome_cookie.read().await.as_ref() {
            req = req.header(header::COOKIE, format!("datadome={dd}"));
        }

        let resp = req.send().await?;

        if !resp.status().is_success() {
            let status = resp.status().as_u16();
            // Idempotent unlike: 404 on DELETE means the track is already not liked on SoundCloud.
            if !liked && status == 404 {
                return Ok(());
            }
            let body = resp.text().await.unwrap_or_default();
            if status == 403 && body.contains("captcha-delivery.com") {
                if let Some((captcha_url, _)) = serde_json::from_str::<serde_json::Value>(&body)
                    .ok()
                    .and_then(|v| v.get("url").and_then(|u| u.as_str()).map(|s| s.to_string()))
                    .and_then(|raw| crate::webview_auth::validate_captcha_url(&raw))
                {
                    return Err(ScError::CaptchaBlocked(captcha_url));
                }
            }
            return Err(ScError::ApiStatus { status, body });
        }
        Ok(())
    }

    /// Selects the highest-quality pure-Rust-compatible transcoding (AAC 256k -> MP3 -> AAC HLS)
    /// and resolves the signed CDN `.m3u8` or `.mp3` stream URL, with automatic fallback across
    /// transcodings, public `client_id` retry on 429, and track metadata refresh on stale tokens.
    pub async fn resolve_stream_url(&self, track: &Track) -> Result<ResolvedStream, ScError> {
        match self.try_resolve_from_track(track).await {
            Ok(resolved) => Ok(resolved),
            Err(ScError::ApiStatus { status: 404, .. })
            | Err(ScError::Unauthorized(_))
            | Err(ScError::NoCompatibleStream(_)) => {
                // Cached track_authorization or transcoding URL may have expired; fetch fresh track once
                debug!(
                    "Refreshing track {} metadata before retrying stream resolve...",
                    track.id
                );
                let fresh = self.get_track(track.id).await?;
                self.try_resolve_from_track(&fresh).await
            }
            Err(err) => Err(err),
        }
    }

    async fn try_resolve_from_track(&self, track: &Track) -> Result<ResolvedStream, ScError> {
        let candidates = ranked_transcodings(&track.transcodings);
        if candidates.is_empty() {
            return Err(ScError::NoCompatibleStream(track.title.clone()));
        }

        let mut last_err: Option<ScError> = None;
        for transcoding in candidates {
            let mut req_url = transcoding.url.clone();
            if let Some(track_auth) = &track.track_authorization {
                req_url = append_query_param(&req_url, "track_authorization", track_auth);
            }

            // Try public client_id + track_authorization first for non-HQ public streams (avoids OAuth 429 buckets),
            // or OAuth first for HQ (Go+) streams when authenticated.
            let try_oauth_first =
                should_try_oauth_first(&transcoding.quality, self.has_oauth_token().await);
            let primary = if try_oauth_first {
                self.api_get_json::<StreamUrlResponse>(&req_url).await
            } else {
                self.api_get_json_public::<StreamUrlResponse>(&req_url)
                    .await
            };

            match primary {
                Ok(resolved) => {
                    return Ok(ResolvedStream {
                        url: resolved.url,
                        protocol: transcoding.protocol.clone(),
                        mime_type: transcoding.mime_type.clone(),
                    });
                }
                Err(ScError::ApiStatus { status: 429, .. }) if try_oauth_first => {
                    warn!("Transcoding returned HTTP 429 with OAuth; retrying with public client_id...");
                    tokio::time::sleep(Duration::from_millis(350)).await;
                    match self
                        .api_get_json_public::<StreamUrlResponse>(&req_url)
                        .await
                    {
                        Ok(resolved) => {
                            return Ok(ResolvedStream {
                                url: resolved.url,
                                protocol: transcoding.protocol.clone(),
                                mime_type: transcoding.mime_type.clone(),
                            });
                        }
                        Err(e) => last_err = Some(e),
                    }
                }
                Err(e) => {
                    debug!("Transcoding '{}' failed: {e}", transcoding.preset);
                    last_err = Some(e);
                }
            }
        }

        Err(last_err.unwrap_or_else(|| ScError::NoCompatibleStream(track.title.clone())))
    }
}

/// Returns all Symphonia-compatible transcodings sorted from best to fallback.
pub fn ranked_transcodings(transcodings: &[Transcoding]) -> Vec<&Transcoding> {
    let score = |t: &Transcoding| -> i32 {
        let mime = t.mime_type.to_ascii_lowercase();
        let is_mp3 =
            mime.contains("audio/mpeg") && !mime.contains("mpegurl") || t.preset.starts_with("mp3");
        let is_aac = mime.contains("mp4a") || mime.contains("aac") || t.preset.starts_with("aac");

        if !is_mp3 && !is_aac {
            return -1;
        }

        let mut pts = 0;
        if t.quality == "hq" {
            pts += 100;
        }
        // Prefer HLS (`cf-hls-media.sndcdn.com` / `playback.media-streaming.soundcloud.cloud`)
        // over Progressive (`cf-media.sndcdn.com`, which frequently times out under DPI/Zapret),
        // and prefer 160 kbps AAC (`aac_160`) over 128 kbps MP3 (`mp3_0_1`) for cleaner highs.
        if is_aac && t.preset.contains("160") && t.protocol == StreamProtocol::Hls {
            pts += 80;
        } else if is_aac && t.preset.contains("160") {
            pts += 72;
        } else if is_aac && t.protocol == StreamProtocol::Hls {
            pts += 70;
        } else if is_mp3 && t.protocol == StreamProtocol::Hls {
            pts += 65;
        } else if is_aac && t.protocol == StreamProtocol::Progressive {
            pts += 55;
        } else if is_mp3 && t.protocol == StreamProtocol::Progressive {
            pts += 50;
        }
        pts
    };

    let mut ranked: Vec<(&Transcoding, i32)> = transcodings
        .iter()
        .map(|t| (t, score(t)))
        .filter(|(_, s)| *s >= 0)
        .collect();
    ranked.sort_by_key(|a| std::cmp::Reverse(a.1));
    ranked.into_iter().map(|(t, _)| t).collect()
}

fn append_query_param(base_url: &str, key: &str, val: &str) -> String {
    let encoded_val: String = url::form_urlencoded::byte_serialize(val.as_bytes()).collect();
    if base_url.contains('?') {
        format!("{base_url}&{key}={encoded_val}")
    } else {
        format!("{base_url}?{key}={encoded_val}")
    }
}

pub(crate) fn extract_sndcdn_script_urls(html: &str) -> Vec<String> {
    let mut urls = Vec::new();
    let needle = "https://a-v2.sndcdn.com/assets/";
    let mut rest = html;

    while let Some(start) = rest.find(needle) {
        let after = &rest[start..];
        if let Some(end) =
            after.find(|c: char| c == '"' || c == '\'' || c.is_whitespace() || c == '>')
        {
            let candidate = &after[..end];
            if candidate.ends_with(".js") {
                urls.push(candidate.to_string());
            }
            rest = &after[end..];
        } else {
            break;
        }
    }
    urls
}

pub(crate) fn extract_client_id_from_js(js: &str) -> Option<String> {
    for pattern in ["client_id:\"", "client_id:\'", "client_id=\"", "client_id,"] {
        let mut search_slice = js;
        while let Some(idx) = search_slice.find(pattern) {
            let after = &search_slice[idx + pattern.len()..];
            if pattern.ends_with('"') || pattern.ends_with('\'') {
                let candidate: String = after
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric())
                    .collect();
                if candidate.len() == 32 {
                    return Some(candidate);
                }
            }
            search_slice = after;
        }
    }
    None
}

fn is_soundcloud_api_url(raw: &str) -> bool {
    let Ok(parsed) = url::Url::parse(raw) else {
        return false;
    };
    parsed.scheme() == "https"
        && matches!(
            parsed.host_str(),
            Some("api-v2.soundcloud.com" | "api.soundcloud.com")
        )
}

fn should_try_oauth_first(quality: &str, has_oauth_token: bool) -> bool {
    quality == "hq" && has_oauth_token
}

fn extract_artist_profile_url_from_track(track_url: &str) -> Option<String> {
    let parsed = url::Url::parse(track_url).ok()?;
    let host = parsed.host_str()?;
    if !host.ends_with("soundcloud.com") {
        return None;
    }
    let artist_slug = parsed
        .path_segments()?
        .find(|seg| !seg.is_empty())?;
    Some(format!("https://soundcloud.com/{artist_slug}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_script_urls_and_client_id() {
        let sample_html = r#"
            <html><body>
            <script crossorigin src="https://a-v2.sndcdn.com/assets/0-abc123.js"></script>
            <script crossorigin src="https://a-v2.sndcdn.com/assets/49-def456.js"></script>
            </body></html>
        "#;
        let scripts = extract_sndcdn_script_urls(sample_html);
        assert_eq!(scripts.len(), 2);
        assert!(scripts[1].ends_with("49-def456.js"));

        let sample_js =
            r#"window.__sc={env:"prod",client_id:"a1B2c3D4e5F6g7H8i9J0k1L2m3N4o5P6",version:1};"#;
        assert_eq!(
            extract_client_id_from_js(sample_js).as_deref(),
            Some("a1B2c3D4e5F6g7H8i9J0k1L2m3N4o5P6")
        );
    }

    #[test]
    fn prioritizes_hq_and_mp3_over_opus() {
        let list = vec![
            Transcoding {
                url: "https://api/opus".into(),
                protocol: StreamProtocol::Hls,
                mime_type: "audio/ogg; codecs=\"opus\"".into(),
                preset: "opus_0_0".into(),
                quality: "sq".into(),
            },
            Transcoding {
                url: "https://api/mp3_hls".into(),
                protocol: StreamProtocol::Hls,
                mime_type: "audio/mpeg".into(),
                preset: "mp3_0_1".into(),
                quality: "sq".into(),
            },
        ];
        let chosen = ranked_transcodings(&list).into_iter().next().unwrap();
        assert_eq!(chosen.url, "https://api/mp3_hls");
    }

    #[test]
    fn oauth_header_allowed_only_for_https_soundcloud_api_hosts() {
        assert!(is_soundcloud_api_url("https://api-v2.soundcloud.com/me"));
        assert!(is_soundcloud_api_url("https://api.soundcloud.com/tracks/1"));
        assert!(!is_soundcloud_api_url("http://api-v2.soundcloud.com/me"));
        assert!(!is_soundcloud_api_url(
            "https://evil.example/api-v2.soundcloud.com"
        ));
        assert!(!is_soundcloud_api_url(
            "https://api-v2.soundcloud.com.evil.example/me"
        ));
    }

    #[test]
    fn try_oauth_first_only_for_hq_when_authenticated() {
        assert!(should_try_oauth_first("hq", true));
        assert!(!should_try_oauth_first("hq", false));
        assert!(!should_try_oauth_first("sq", true));
        assert!(!should_try_oauth_first("sq", false));
    }

    #[test]
    fn captcha_url_validation_accepts_only_https_captcha_delivery() {
        assert!(crate::webview_auth::validate_captcha_url(
            "https://geo.captcha-delivery.com/captcha/?t=1"
        )
        .is_some());
        assert!(crate::webview_auth::validate_captcha_url(
            "http://geo.captcha-delivery.com/captcha/"
        )
        .is_none());
        assert!(crate::webview_auth::validate_captcha_url("https://soundcloud.com").is_none());
        assert!(crate::webview_auth::validate_captcha_url(
            "https://captcha-delivery.com.evil.example/"
        )
        .is_none());
    }
}
