use scpulse_core::lyrics::{downsample_waveform, normalize_track_query, parse_lrc, LyricsState};
use serde::Deserialize;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;

/// Shared HTTP client type for artwork, waveform and lyrics requests.
pub type MediaHttpClient = reqwest::Client;

#[derive(Debug, Deserialize)]
struct ScWaveformJson {
    #[serde(default = "default_wf_height")]
    height: f32,
    #[serde(default)]
    samples: Vec<f32>,
}

fn default_wf_height() -> f32 {
    140.0
}

#[derive(Debug, Deserialize)]
struct LrcLibResponse {
    #[serde(rename = "syncedLyrics")]
    synced_lyrics: Option<String>,
    #[serde(rename = "plainLyrics")]
    plain_lyrics: Option<String>,
}

pub fn build_media_http_client(proxy_url: Option<&str>) -> MediaHttpClient {
    let mut builder = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .pool_max_idle_per_host(6)
        .user_agent(crate::USER_AGENT);

    if let Some(proxy) = proxy_url.filter(|p| !p.trim().is_empty()) {
        if let Ok(p) = reqwest::Proxy::all(proxy.trim()) {
            builder = builder.proxy(p);
        }
    }

    builder.build().unwrap_or_else(|_| reqwest::Client::new())
}

fn artwork_cache_dir() -> Option<&'static PathBuf> {
    static DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
    DIR.get_or_init(|| {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?;
        let dir = base.join("SCPulse").join("artwork_cache");
        std::fs::create_dir_all(&dir).ok()?;
        Some(dir)
    })
    .as_ref()
}

fn artwork_download_semaphore() -> &'static tokio::sync::Semaphore {
    static SEM: OnceLock<tokio::sync::Semaphore> = OnceLock::new();
    SEM.get_or_init(|| tokio::sync::Semaphore::new(8))
}

/// Loads artwork bytes from local disk cache first, or downloads from SoundCloud CDN with retry
/// and persists to disk so covers never disappear on transient DPI/network hiccups (max 4 MiB).
pub async fn fetch_artwork_bytes(
    client: MediaHttpClient,
    track_id: u64,
    url: String,
) -> Option<bytes::Bytes> {
    let cache_path = artwork_cache_dir().map(|d| d.join(format!("art_{track_id}.img")));

    if let Some(ref path) = cache_path {
        if let Ok(cached) = tokio::fs::read(path).await {
            if !cached.is_empty() && cached.len() <= 4 * 1024 * 1024 {
                return Some(bytes::Bytes::from(cached));
            }
        }
    }

    let _permit = artwork_download_semaphore().acquire().await.ok()?;
    for attempt in 0..3 {
        if let Ok(resp) = client.get(&url).send().await {
            if resp.status().is_success() {
                if let Ok(bytes) = resp.bytes().await {
                    if !bytes.is_empty() && bytes.len() <= 4 * 1024 * 1024 {
                        if let Some(ref path) = cache_path {
                            let _ = tokio::fs::write(path, &bytes).await;
                        }
                        return Some(bytes);
                    }
                }
            }
        }
        if attempt < 2 {
            tokio::time::sleep(Duration::from_millis(250 * (attempt as u64 + 1))).await;
        }
    }
    None
}

/// Downloads a sharp 500x500 (falling back to 300x300) HD artwork for the active track
/// and caches it locally on disk (`art_hd_<id>.img`).
pub async fn fetch_hd_artwork_bytes(
    client: MediaHttpClient,
    track_id: u64,
    base_artwork_url: String,
) -> Option<bytes::Bytes> {
    let cache_path = artwork_cache_dir().map(|d| d.join(format!("art_hd_{track_id}.img")));

    if let Some(ref path) = cache_path {
        if let Ok(cached) = tokio::fs::read(path).await {
            if !cached.is_empty() && cached.len() <= 4 * 1024 * 1024 {
                return Some(bytes::Bytes::from(cached));
            }
        }
    }

    let url_500 = base_artwork_url.replace("-large.", "-t500x500.");
    let url_300 = base_artwork_url.replace("-large.", "-t300x300.");

    for candidate in [url_500, url_300, base_artwork_url] {
        if let Ok(resp) = client.get(&candidate).send().await {
            if resp.status().is_success() {
                if let Ok(bytes) = resp.bytes().await {
                    if !bytes.is_empty() && bytes.len() <= 4 * 1024 * 1024 {
                        if let Some(ref path) = cache_path {
                            let _ = tokio::fs::write(path, &bytes).await;
                        }
                        return Some(bytes);
                    }
                }
            }
        }
    }
    None
}

pub async fn fetch_waveform(
    client: MediaHttpClient,
    url: String,
    buckets: usize,
) -> Option<Vec<f32>> {
    let resp = client.get(&url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let parsed: ScWaveformJson = resp.json().await.ok()?;
    if parsed.samples.is_empty() {
        return None;
    }
    Some(downsample_waveform(&parsed.samples, parsed.height, buckets))
}

/// Fetches synced LRC (or plain) lyrics from LRCLIB (`https://lrclib.net`).
pub async fn fetch_lyrics(
    client: MediaHttpClient,
    title: String,
    artist: String,
    duration_ms: u64,
) -> LyricsState {
    let (clean_artist, clean_title) = normalize_track_query(&artist, &title);

    // 1) Exact lookup via /api/get
    if let Ok(mut u) = url::Url::parse("https://lrclib.net/api/get") {
        {
            let mut q = u.query_pairs_mut();
            q.append_pair("track_name", &clean_title);
            q.append_pair("artist_name", &clean_artist);
            if duration_ms > 1000 {
                q.append_pair("duration", &(duration_ms / 1000).to_string());
            }
        }
        if let Ok(resp) = client.get(u).send().await {
            if resp.status().is_success() {
                if let Ok(item) = resp.json::<LrcLibResponse>().await {
                    let parsed = parse_lrclib_item(item);
                    if !matches!(parsed, LyricsState::NotFound) {
                        return parsed;
                    }
                }
            }
        }
    }

    // 2) Fallback fuzzy search via /api/search
    if let Ok(mut u) = url::Url::parse("https://lrclib.net/api/search") {
        let query = format!("{clean_artist} {clean_title}");
        u.query_pairs_mut().append_pair("q", query.trim());
        if let Ok(resp) = client.get(u).send().await {
            if resp.status().is_success() {
                if let Ok(items) = resp.json::<Vec<LrcLibResponse>>().await {
                    // Prefer synced lyrics first
                    for item in &items {
                        if let Some(synced) = &item.synced_lyrics {
                            let lines = parse_lrc(synced);
                            if !lines.is_empty() {
                                return LyricsState::Synced(lines);
                            }
                        }
                    }
                    for item in items {
                        let parsed = parse_lrclib_item(item);
                        if !matches!(parsed, LyricsState::NotFound) {
                            return parsed;
                        }
                    }
                }
            }
        }
    }

    LyricsState::NotFound
}

fn parse_lrclib_item(item: LrcLibResponse) -> LyricsState {
    if let Some(synced) = item.synced_lyrics {
        let lines = parse_lrc(&synced);
        if !lines.is_empty() {
            return LyricsState::Synced(lines);
        }
    }
    if let Some(plain) = item.plain_lyrics {
        let lines: Vec<String> = plain
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(ToString::to_string)
            .collect();
        if !lines.is_empty() {
            return LyricsState::Plain(lines);
        }
    }
    LyricsState::NotFound
}
