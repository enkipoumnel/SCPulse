use scpulse_core::lyrics::{downsample_waveform, normalize_track_query, parse_lrc, LyricsState};
use serde::Deserialize;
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
        .timeout(Duration::from_secs(8))
        .user_agent("SCPulse/0.1 (https://github.com/enkipoumnel/SCPulse)");

    if let Some(proxy) = proxy_url.filter(|p| !p.trim().is_empty()) {
        if let Ok(p) = reqwest::Proxy::all(proxy.trim()) {
            builder = builder.proxy(p);
        }
    }

    builder.build().unwrap_or_else(|_| reqwest::Client::new())
}

/// Downloads raw artwork bytes (max 4 MiB).
pub async fn fetch_artwork_bytes(client: MediaHttpClient, url: String) -> Option<bytes::Bytes> {
    let resp = client.get(&url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let bytes = resp.bytes().await.ok()?;
    if bytes.is_empty() || bytes.len() > 4 * 1024 * 1024 {
        return None;
    }
    Some(bytes)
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
