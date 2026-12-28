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
    #[error("Track '{0}' has no compatible pure-Rust stream (MP3/AAC) or is geo-blocked")]
    NoCompatibleStream(String),
    #[error("Invalid URL or resource type: {0}")]
    InvalidResource(String),
}

#[derive(Debug, Clone)]
pub struct ResolvedStream {
    pub preview_ms: Option<u64>,
    pub source_url: String,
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
    proxy_url: Option<String>,
    recovery: Arc<tokio::sync::Mutex<Option<std::time::Instant>>>,
    account_id: Arc<RwLock<Option<u64>>>,
    http: reqwest::Client,
    client_id: Arc<RwLock<Option<String>>>,
    oauth_token: Arc<RwLock<Option<String>>>,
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
            // A progressive response may last the entire song. Limit stalls,
            // not the total lifetime of a stream that is still delivering data.
            .connect_timeout(Duration::from_secs(8))
            .read_timeout(Duration::from_secs(15));

        if let Some(proxy_str) = proxy_url.filter(|s| !s.trim().is_empty()) {
            info!("Using dedicated SoundCloud proxy");
            builder = builder.proxy(reqwest::Proxy::all(proxy_str.trim())?);
        }

        let http = builder.build()?;

        Ok(Self {
            http,
            proxy_url: proxy_url.map(str::to_owned),
            recovery: Default::default(),
            account_id: Default::default(),
            client_id: Arc::new(RwLock::new(cached_client_id)),
            oauth_token: Arc::new(RwLock::new(oauth_token)),
        })
    }

    /// Do not let jobs spawned before logout use the next account's credentials.
    pub fn signed_out(&self) -> Self {
        Self {
            account_id: Default::default(),
            oauth_token: Default::default(),
            recovery: Default::default(),
            ..self.clone()
        }
    }

    pub fn with_proxy(&self, proxy: Option<&str>) -> Result<Self, ScError> {
        let updated = Self::new(None, None, proxy)?;
        Ok(Self {
            http: updated.http,
            proxy_url: updated.proxy_url,
            ..self.clone()
        })
    }

    pub async fn bind_account(&self, id: Option<u64>) {
        *self.account_id.write().await = id;
    }

    // Validate a candidate in isolation. Never replace a working credential on a
    // transient failure or accept a different user's session during silent recovery.
    pub async fn validate_login(&self, token: &str) -> Result<UserProfile, ScError> {
        let probe = Self {
            oauth_token: Arc::new(RwLock::new(Some(token.to_owned()))),
            ..self.clone()
        };
        probe.profile_without_recovery().await
    }

    async fn profile_without_recovery(&self) -> Result<UserProfile, ScError> {
        let raw: RawUser = self
            .api_get_json_inner("https://api-v2.soundcloud.com/me", true)
            .await?;
        Ok(raw.into())
    }

    async fn recover_session(&self, old: Option<&str>, me_failed: bool) -> Result<bool, ScError> {
        let mut last = self.recovery.lock().await;
        let current = self.oauth_token.read().await.clone();
        if current.as_deref() != old {
            return Ok(current.is_some());
        }
        // A 401 on a particular track is not proof of an expired login.
        if !me_failed {
            match self.profile_without_recovery().await {
                Err(ScError::Unauthorized(401)) => {}
                Ok(_) => return Ok(false),
                Err(err) => return Err(err),
            }
        }
        if last.is_some_and(|t| t.elapsed() < Duration::from_secs(60)) {
            return Ok(false);
        }
        let Some(expected) = *self.account_id.read().await else {
            return Ok(false);
        };
        let Some(token) = crate::refresh_oauth_token_silently(self.proxy_url.as_deref(), old).await
        else {
            *last = Some(std::time::Instant::now());
            return Ok(false);
        };
        *last = Some(std::time::Instant::now());
        let profile = self.validate_login(&token).await?;
        if profile.id != expected || *self.account_id.read().await != Some(expected) {
            return Ok(false);
        }
        let mut active = self.oauth_token.write().await;
        if active.as_deref() != old {
            return Ok(false);
        }
        if let Err(e) = scpulse_core::CredentialStore::save_oauth_token(&token) {
            warn!("Could not persist renewed session: {e}");
        }
        *active = Some(token);
        *last = None;
        Ok(true)
    }

    pub fn http_client(&self) -> &reqwest::Client {
        &self.http
    }

    pub async fn current_token(&self) -> Option<String> {
        self.oauth_token.read().await.clone()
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
        let before = self.oauth_token.read().await.clone();
        let res = self.api_get_json_inner(url, true).await;
        if matches!(res, Err(ScError::Unauthorized(401))) && is_soundcloud_api_url(url) {
            if let Some(old) = before {
                if self
                    .recover_session(Some(&old), url == "https://api-v2.soundcloud.com/me")
                    .await?
                {
                    return self.api_get_json_inner(url, true).await;
                }
            }
        }
        res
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
                    return Err(err);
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
            Err(ScError::ClientIdNotFound)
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
        if !self.has_oauth_token().await && !self.recover_session(None, true).await? {
            return Err(ScError::Unauthorized(401));
        }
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
        self.sync_playlists(user_id, Vec::new()).await
    }

    pub async fn sync_playlists(
        &self,
        user_id: u64,
        cached: Vec<Playlist>,
    ) -> Result<Vec<Playlist>, ScError> {
        let mut cached: std::collections::HashMap<_, _> =
            cached.into_iter().map(|p| (p.id, p)).collect();
        let own_url = format!(
            "{SC_API_V2}/users/{user_id}/playlists_without_albums?limit=50&linked_partitioning=1"
        );
        let liked_url =
            format!("{SC_API_V2}/users/{user_id}/playlist_likes?limit=50&linked_partitioning=1");

        let mut playlists = Vec::new();
        let mut seen_ids = HashSet::new();
        let mut visited = HashSet::new();
        for (first, liked) in [(own_url, false), (liked_url, true)] {
            let mut next = Some(first);
            while let Some(url) = next.take() {
                if !visited.insert(url.clone()) {
                    return Err(ScError::InvalidResource(
                        "Повтор страницы плейлистов".into(),
                    ));
                }
                let (items, href) = if liked {
                    let page: PaginatedResponse<LikePlaylistItem> = self.api_get_json(&url).await?;
                    (
                        page.collection
                            .into_iter()
                            .filter_map(|item| item.playlist)
                            .collect::<Vec<_>>(),
                        page.next_href,
                    )
                } else {
                    let page: PaginatedResponse<RawPlaylist> = self.api_get_json(&url).await?;
                    (page.collection, page.next_href)
                };
                for raw in items {
                    if seen_ids.insert(raw.id) {
                        playlists.push(raw.into_playlist());
                    }
                }
                next = href.filter(|s| !s.is_empty());
            }
        }
        // playlist_likes contains summaries only. Keep the order of the library
        // and avoid requesting unchanged playlists again at every startup.
        let mut pending = Vec::new();
        for (index, pl) in playlists.iter_mut().enumerate() {
            if !pl.tracks.is_empty() || pl.track_count == 0 {
                continue;
            }
            if let Some(old) = cached.remove(&pl.id) {
                if can_reuse_tracks(pl, &old) {
                    pl.tracks = old.tracks;
                    continue;
                }
                cached.insert(old.id, old);
            }
            pending.push((index, pl.id));
        }
        let mut unavailable = HashSet::new();
        for batch in pending.chunks(4) {
            let mut requests = tokio::task::JoinSet::new();
            for &(index, id) in batch {
                let client = self.clone();
                requests.spawn(async move {
                    let url = format!("{SC_API_V2}/playlists/{id}");
                    (index, id, client.api_get_json::<RawPlaylist>(&url).await)
                });
            }
            while let Some(result) = requests.join_next().await {
                let (index, id, response) =
                    result.map_err(|e| ScError::InvalidResource(e.to_string()))?;
                match response {
                    Ok(raw) if raw.id == id => playlists[index] = raw.into_playlist(),
                    Ok(_) => return Err(ScError::InvalidResource("Неверный ID плейлиста".into())),
                    Err(ScError::ApiStatus { status: 404, .. }) => {
                        warn!("Playlist {id} unavailable during sync");
                        if let Some(old) = cached.remove(&id) {
                            playlists[index] = old;
                        } else {
                            unavailable.insert(id);
                        }
                    }
                    Err(e) => return Err(e),
                }
            }
        }
        playlists.retain(|p| !unavailable.contains(&p.id));
        self.fill_missing_tracks(&mut playlists).await?;
        Ok(playlists)
    }

    async fn fill_missing_tracks(&self, playlists: &mut [Playlist]) -> Result<(), ScError> {
        let stub_ids: HashSet<_> = playlists
            .iter()
            .flat_map(|p| &p.tracks)
            .filter(|t| t.title.is_empty())
            .map(|t| t.id)
            .collect();
        let stub_ids: Vec<_> = stub_ids.into_iter().collect();
        let mut hydrated_map = std::collections::HashMap::new();
        for chunk in stub_ids.chunks(50) {
            let csv = chunk
                .iter()
                .map(u64::to_string)
                .collect::<Vec<_>>()
                .join(",");
            let url = format!("{SC_API_V2}/tracks?ids={csv}");
            let tracks: Vec<RawTrack> = self.api_get_json(&url).await?;
            for track in tracks {
                hydrated_map.insert(track.id, track.into_track(false));
            }
        }
        for playlist in playlists {
            for t in &mut playlist.tracks {
                if t.title.is_empty() {
                    if let Some(full) = hydrated_map.get(&t.id) {
                        *t = full.clone();
                    }
                }
            }
            playlist.tracks.retain(|t| !t.title.is_empty());
        }
        Ok(())
    }

    /// Hydrates stub tracks inside a SoundCloud playlist (where tracks beyond index 4 only carry `id`).
    pub async fn hydrate_playlist_tracks(&self, playlist: &mut Playlist) -> Result<(), ScError> {
        self.fill_missing_tracks(std::slice::from_mut(playlist))
            .await
    }

    /// Fetches the user's personalized subscription feed (`GET /stream`).
    pub async fn get_stream_feed(&self, limit: usize) -> Result<Vec<Track>, ScError> {
        let url = format!("{SC_API_V2}/stream?limit={limit}&linked_partitioning=1");
        let page: PaginatedResponse<StreamFeedItem> = self.api_get_json(&url).await?;
        let mut tracks = Vec::new();
        let mut seen = HashSet::new();
        for item in page.collection {
            if let Some(track) = item.track.and_then(discovery_track) {
                if seen.insert(track.id) {
                    tracks.push(track);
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
            .filter_map(discovery_track)
            .collect())
    }

    pub async fn genre_mix(&self, query: &str) -> Result<Vec<Track>, ScError> {
        let tracks = self.search_tracks(query, 30).await?;
        if tracks.is_empty() {
            if let Some((word, _)) = query.split_once(' ') {
                return self.search_tracks(word, 30).await;
            }
        }
        Ok(tracks)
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
            .filter_map(discovery_track)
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

    async fn search_artist_user_by_name(
        &self,
        artist_name: &str,
    ) -> Result<RawArtistUser, ScError> {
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
                self.hydrate_playlist_tracks(&mut pl).await?;
                Ok(ResolvedResource::Playlist(pl))
            }
            other => Err(ScError::InvalidResource(format!(
                "Unsupported SoundCloud resource kind '{other}'"
            ))),
        }
    }

    /// Selects the highest-quality pure-Rust-compatible transcoding (AAC 256k -> MP3 -> AAC HLS)
    /// and resolves the signed CDN `.m3u8` or `.mp3` stream URL, with automatic fallback across
    /// transcodings, public `client_id` retry on 429, and track metadata refresh on stale tokens.
    pub async fn resolve_stream_url(&self, track: &Track) -> Result<ResolvedStream, ScError> {
        // Old library entries lack the preview flag. Refresh preview-only choices
        // with the signed-in account before settling for a snippet.
        if ranked_transcodings(&track.transcodings)
            .first()
            .is_some_and(|t| {
                t.preview_ms.is_some()
                    || t.url.contains("/preview/")
                    || (track.duration_ms > 33_000 && t.mime_type.starts_with("audio/mpeg"))
            })
        {
            match self.get_track(track.id).await {
                Ok(fresh) => return self.try_resolve_from_track(&fresh).await,
                Err(e @ ScError::ApiStatus { status: 429, .. }) => return Err(e),
                Err(_) => {}
            }
        }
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
                        preview_ms: transcoding.preview_ms,
                        source_url: transcoding.url.clone(),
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
                                preview_ms: transcoding.preview_ms,
                                source_url: transcoding.url.clone(),
                                url: resolved.url,
                                protocol: transcoding.protocol.clone(),
                                mime_type: transcoding.mime_type.clone(),
                            });
                        }
                        Err(e @ ScError::ApiStatus { status: 429, .. }) => return Err(e),
                        Err(e) => last_err = Some(e),
                    }
                }
                Err(e @ ScError::ApiStatus { status: 429, .. }) => return Err(e),
                Err(e) => {
                    debug!("Transcoding '{}' failed: {e}", transcoding.preset);
                    last_err = Some(e);
                }
            }
        }

        Err(last_err.unwrap_or_else(|| ScError::NoCompatibleStream(track.title.clone())))
    }
}

/// Discovery and playback use the same protocol and codec checks.
pub fn has_supported_stream(track: &Track) -> bool {
    track.transcodings.iter().any(|t| stream_score(t) >= 0)
}

fn discovery_track(raw: RawTrack) -> Option<Track> {
    if raw.is_stub() || raw.policy.as_deref() == Some("BLOCK") {
        return None;
    }
    let track = raw.into_track(false);
    has_supported_stream(&track).then_some(track)
}

fn stream_score(t: &Transcoding) -> i32 {
    // A protected HLS variant can advertise the same AAC preset as plain HLS.
    // Filter before applying quality bonuses.
    if t.url.trim().is_empty()
        || !matches!(
            t.protocol,
            StreamProtocol::Hls | StreamProtocol::Progressive
        )
    {
        return -1;
    }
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
}

/// Returns all Symphonia-compatible transcodings sorted from best to fallback.
pub fn ranked_transcodings(transcodings: &[Transcoding]) -> Vec<&Transcoding> {
    let mut ranked: Vec<(&Transcoding, i32)> = transcodings
        .iter()
        .map(|t| (t, stream_score(t)))
        .filter(|(_, s)| *s >= 0)
        .collect();
    ranked.sort_by_key(|(t, score)| (t.preview_ms.is_some(), std::cmp::Reverse(*score)));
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
    let artist_slug = parsed.path_segments()?.find(|seg| !seg.is_empty())?;
    Some(format!("https://soundcloud.com/{artist_slug}"))
}

fn can_reuse_tracks(summary: &Playlist, cached: &Playlist) -> bool {
    summary.id == cached.id
        && summary
            .last_modified
            .as_ref()
            .is_some_and(|s| !s.is_empty())
        && summary.last_modified == cached.last_modified
        && summary.track_count == cached.track_count
        && !cached.tracks.is_empty()
}

#[cfg(test)]
mod tests {
    #[test]
    fn liked_playlist_summary_requires_details_unless_revision_matches() {
        let page: PaginatedResponse<LikePlaylistItem> = serde_json::from_str(
            r#"{"collection":[{"playlist":{"id":12,"track_count":1,"last_modified":"v1"}}]}"#,
        )
        .unwrap();
        let mut summary = page
            .collection
            .into_iter()
            .next()
            .unwrap()
            .playlist
            .unwrap()
            .into_playlist();
        assert!(summary.tracks.is_empty());
        let details:RawPlaylist=serde_json::from_str(r#"{"id":12,"track_count":1,"last_modified":"v1","tracks":[{"id":7,"title":"Example"}]}"#).unwrap();
        let mut cached = details.into_playlist();
        assert!(can_reuse_tracks(&summary, &cached));
        summary.last_modified = Some("v2".into());
        assert!(!can_reuse_tracks(&summary, &cached));
        summary.last_modified = None;
        cached.last_modified = None;
        assert!(!can_reuse_tracks(&summary, &cached));
    }

    use super::*;

    #[tokio::test]
    async fn stream_request_is_independent_of_title_and_artist() {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("http://{}/stream", listener.local_addr().unwrap());
        let mut client = SoundCloudClient::new(Some("test".into()), None, None).unwrap();
        client.http = reqwest::Client::builder().no_proxy().build().unwrap();
        let mut track: Track = serde_json::from_value(serde_json::json!({
            "id": 42, "title": "Song", "artist": "Artist", "duration_ms": 1000,
            "permalink_url": "", "liked": false, "track_authorization": "test-auth",
            "transcodings": [{"url": endpoint, "protocol": "Hls",
                "mime_type": "audio/mpeg", "preset": "mp3", "quality": "sq"}]
        }))
        .unwrap();
        let server = tokio::spawn(async move {
            let mut requests = Vec::new();
            for _ in 0..2 {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut lines = BufReader::new(&mut socket).lines();
                requests.push(lines.next_line().await.unwrap().unwrap());
                while let Some(line) = lines.next_line().await.unwrap() {
                    if line.is_empty() {
                        break;
                    }
                }
                socket
                    .write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{\"url\":\"mock\"}")
                    .await
                    .unwrap();
            }
            requests
        });
        client.resolve_stream_url(&track).await.unwrap();
        track.title = "夜空中的星星".into();
        track.artist = "音乐家".into();
        client.resolve_stream_url(&track).await.unwrap();
        let requests = server.await.unwrap();
        assert!(requests[0].contains("track_authorization=test-auth"));
        assert_eq!(requests[0], requests[1]);
    }

    #[test]
    fn logged_out_client_does_not_share_session_locks() {
        let original = SoundCloudClient::new(None, Some("old".into()), None).unwrap();
        let other = original.signed_out();
        assert!(other.oauth_token.try_read().unwrap().is_none());
        assert!(!Arc::ptr_eq(&original.oauth_token, &other.oauth_token));
        assert!(Arc::ptr_eq(&original.client_id, &other.client_id));
    }

    #[tokio::test]
    async fn concurrent_unauthorized_requests_reuse_renewed_session() {
        let client = SoundCloudClient::new(None, Some("fresh".into()), None).unwrap();
        assert!(client.recover_session(Some("expired"), true).await.unwrap());
        client.set_oauth_token(None).await;
        assert!(!client.recover_session(Some("expired"), true).await.unwrap());
        assert!(!client.recover_session(None, true).await.unwrap());
    }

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
    fn full_audio_ranks_before_high_quality_snippet() {
        let raw: RawTrack = serde_json::from_value(serde_json::json!({
            "id": 42, "title": "Test", "duration": 30000, "full_duration": 207426,
            "media":{"transcodings":[
                {"url":"short", "snipped":true, "quality":"hq", "preset":"aac_160", "format":{"protocol":"hls"}},
                {"url":"full", "preset":"mp3", "format":{"protocol":"progressive"}}
            ]}
        })).unwrap();
        let track = raw.into_track(false);
        let ranked = ranked_transcodings(&track.transcodings);
        assert_eq!(ranked[0].url, "full");
        assert_eq!(ranked[1].preview_ms, Some(30000));
        assert_eq!(track.duration_ms, 207426);
    }

    #[test]
    fn prioritizes_hq_and_mp3_over_opus() {
        let list = vec![
            Transcoding {
                preview_ms: None,
                url: "https://api/opus".into(),
                protocol: StreamProtocol::Hls,
                mime_type: "audio/ogg; codecs=\"opus\"".into(),
                preset: "opus_0_0".into(),
                quality: "sq".into(),
            },
            Transcoding {
                preview_ms: None,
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
    fn discovery_keeps_mixed_formats_and_skips_blocked_or_missing_audio() {
        let raw =
            |protocols: &[&str], policy: &str| {
                let streams: Vec<_> = protocols.iter().map(|protocol| serde_json::json!({
                "url": "https://example.test/stream", "preset":"aac_160", "quality":"sq",
                "format":{"protocol":protocol, "mime_type":"audio/mp4"}
            })).collect();
                serde_json::from_value(serde_json::json!({
                    "id":12, "title":"翼痕の少女", "policy":policy, "media":{"transcodings":streams}
                }))
                .unwrap()
            };
        assert!(discovery_track(raw(&[], "ALLOW")).is_none());
        assert!(discovery_track(raw(&["ctr-encrypted-hls"], "ALLOW")).is_none());
        assert!(discovery_track(raw(&["hls"], "BLOCK")).is_none());
        assert!(discovery_track(raw(&["ctr-encrypted-hls", "hls"], "ALLOW")).is_some());
    }

    #[test]
    fn unsupported_hq_cannot_displace_playable_audio() {
        let protected = Transcoding {
            preview_ms: None,
            protocol: StreamProtocol::Other("ctr-encrypted-hls".into()),
            preset: "aac_160".into(),
            quality: "hq".into(),
            mime_type: "audio/mp4".into(),
            url: "protected".into(),
        };
        assert!(ranked_transcodings(std::slice::from_ref(&protected)).is_empty());
        let plain = Transcoding {
            protocol: StreamProtocol::Progressive,
            quality: "sq".into(),
            url: "plain".into(),
            ..protected.clone()
        };
        let list = [protected, plain];
        let ranked = ranked_transcodings(&list);
        assert_eq!(ranked.len(), 1);
        assert_eq!(ranked[0].url, "plain");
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
