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

    // 3) Fallback to Genius when LRCLIB does not have the track
    if let Some(lines) = fetch_genius_lyrics(&client, &clean_artist, &clean_title).await {
        return LyricsState::Plain(lines);
    }

    LyricsState::NotFound
}

#[derive(Debug, Deserialize)]
struct GeniusSearchResponse {
    response: Option<GeniusSearchBody>,
}

#[derive(Debug, Deserialize)]
struct GeniusSearchBody {
    #[serde(default)]
    sections: Vec<GeniusSection>,
}

#[derive(Debug, Deserialize)]
struct GeniusSection {
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(default)]
    hits: Vec<GeniusHit>,
}

#[derive(Debug, Deserialize)]
struct GeniusHit {
    #[serde(rename = "type", default)]
    kind: String,
    result: Option<GeniusSongResult>,
}

#[derive(Debug, Deserialize)]
struct GeniusSongResult {
    url: Option<String>,
}

async fn fetch_genius_lyrics(
    client: &MediaHttpClient,
    clean_artist: &str,
    clean_title: &str,
) -> Option<Vec<String>> {
    let mut queries = Vec::with_capacity(2);
    let combined = format!("{clean_artist} {clean_title}").trim().to_string();
    if !combined.is_empty() {
        queries.push(combined);
    }
    let title_only = clean_title.trim().to_string();
    if !title_only.is_empty() && queries.first().map(String::as_str) != Some(title_only.as_str()) {
        queries.push(title_only);
    }

    let mut song_url: Option<String> = None;
    for q in queries {
        let Ok(mut u) = url::Url::parse("https://genius.com/api/search/multi") else {
            continue;
        };
        u.query_pairs_mut().append_pair("q", &q);
        let Ok(resp) = client
            .get(u)
            .header("Accept", "application/json")
            .send()
            .await
        else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(parsed) = resp.json::<GeniusSearchResponse>().await else {
            continue;
        };
        let Some(body) = parsed.response else {
            continue;
        };
        // Prefer explicit "song" or "top_hit" song results on genius.com
        for section in body.sections {
            if section.kind != "song" && section.kind != "top_hit" {
                continue;
            }
            for hit in section.hits {
                if hit.kind == "song" || section.kind == "song" {
                    if let Some(url) = hit.result.and_then(|r| r.url) {
                        if url.starts_with("https://genius.com/") {
                            song_url = Some(url);
                            break;
                        }
                    }
                }
            }
            if song_url.is_some() {
                break;
            }
        }
        if song_url.is_some() {
            break;
        }
    }

    let url = song_url?;
    let resp = client
        .get(&url)
        .header("Accept", "text/html,application/xhtml+xml")
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let html = resp.text().await.ok()?;
    let lines = extract_genius_lyrics_from_html(&html);
    if lines.is_empty() {
        None
    } else {
        Some(lines)
    }
}

fn extract_genius_lyrics_from_html(html: &str) -> Vec<String> {
    let mut raw_text = String::new();
    let bytes = html.as_bytes();
    let mut pos = 0usize;
    let marker = "data-lyrics-container=\"true\"";

    while let Some(rel) = html[pos..].find(marker) {
        let marker_idx = pos + rel;
        // Advance to the end of the opening <div ...> tag
        let Some(tag_end_rel) = html[marker_idx..].find('>') else {
            break;
        };
        let mut cur = marker_idx + tag_end_rel + 1;
        let mut div_depth: i32 = 1;
        let mut excluded_depth: i32 = 0;

        while cur < bytes.len() && div_depth > 0 {
            if bytes[cur] == b'<' {
                let Some(close_rel) = html[cur..].find('>') else {
                    break;
                };
                let tag = &html[cur..=cur + close_rel];
                let tag_lower = tag.to_ascii_lowercase();

                if tag_lower.starts_with("<div") {
                    div_depth += 1;
                    if excluded_depth > 0
                        || tag_lower.contains("data-exclude-from-selection=\"true\"")
                    {
                        excluded_depth += 1;
                    }
                } else if tag_lower.starts_with("</div") {
                    div_depth -= 1;
                    if excluded_depth > 0 {
                        excluded_depth -= 1;
                    }
                } else if excluded_depth == 0
                    && (tag_lower.starts_with("<br") || tag_lower.starts_with("</p"))
                {
                    raw_text.push('\n');
                }
                cur += close_rel + 1;
            } else {
                let next_lt = html[cur..]
                    .find('<')
                    .map(|r| cur + r)
                    .unwrap_or(bytes.len());
                if excluded_depth == 0 {
                    raw_text.push_str(&html[cur..next_lt]);
                }
                cur = next_lt;
            }
        }
        raw_text.push('\n');
        pos = cur;
    }

    let decoded = decode_html_entities(&raw_text);
    decoded
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(ToString::to_string)
        .collect()
}

fn decode_html_entities(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.char_indices().peekable();
    while let Some((idx, ch)) = chars.next() {
        if ch == '&' {
            if let Some(semi_rel) = input[idx..].find(';') {
                if semi_rel <= 10 {
                    let entity = &input[idx + 1..idx + semi_rel];
                    let replacement: Option<char> = match entity {
                        "amp" => Some('&'),
                        "lt" => Some('<'),
                        "gt" => Some('>'),
                        "quot" => Some('"'),
                        "apos" | "#39" | "#x27" | "#X27" => Some('\''),
                        "nbsp" => Some(' '),
                        s if s.starts_with("#x") || s.starts_with("#X") => {
                            u32::from_str_radix(&s[2..], 16)
                                .ok()
                                .and_then(char::from_u32)
                        }
                        s if s.starts_with('#') => {
                            s[1..].parse::<u32>().ok().and_then(char::from_u32)
                        }
                        _ => None,
                    };
                    if let Some(c) = replacement {
                        out.push(c);
                        let target = idx + semi_rel;
                        while let Some(&(next_idx, _)) = chars.peek() {
                            chars.next();
                            if next_idx >= target {
                                break;
                            }
                        }
                        continue;
                    }
                }
            }
        }
        out.push(ch);
    }
    out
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

#[derive(Debug, Deserialize)]
struct GithubReleaseResponse {
    name: Option<String>,
    tag_name: Option<String>,
    html_url: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
}

/// Silently queries GitHub Releases for the latest published SCPulse version.
/// Returns `Some((tag_name, html_url))` on success, or `None` when offline / rate-limited.
pub async fn fetch_latest_github_release(client: MediaHttpClient) -> Option<(String, String)> {
    let resp = client
        .get("https://api.github.com/repos/enkipoumnel/SCPulse/releases/latest")
        .header("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(6))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let parsed = resp.json::<GithubReleaseResponse>().await.ok()?;
    if parsed.draft || parsed.prerelease {
        return None;
    }
    let tag = parsed.tag_name?.trim().to_string();
    let url = parsed.html_url?.trim().to_string();
    if tag.is_empty() || !url.starts_with("https://github.com/") {
        return None;
    }
    if tag == "latest" {
        let number = parsed
            .name?
            .strip_prefix("SCPulse Rolling #")?
            .split_whitespace()
            .next()?
            .parse::<u64>()
            .ok()?;
        return Some((format!("Rolling #{number}"), url));
    }
    Some((tag, url))
}

/// Returns `true` when `latest_tag` (e.g. `"v0.3.0"`) is strictly newer than `current_ver` (e.g. `"0.2.0"`).
pub fn is_newer_version(latest_tag: &str, current_ver: &str) -> bool {
    if let Some(number) = latest_tag.strip_prefix("Rolling #") {
        return newer_build(number, option_env!("SCPULSE_BUILD_NUMBER"));
    }
    let parse_triple = |raw: &str| -> Option<(u32, u32, u32)> {
        let clean = raw
            .trim()
            .trim_start_matches('v')
            .trim_start_matches('V')
            .split('-')
            .next()?;
        let mut parts = clean.split('.');
        let major = parts.next()?.parse::<u32>().ok()?;
        let minor = parts.next().unwrap_or("0").parse::<u32>().ok()?;
        let patch = parts.next().unwrap_or("0").parse::<u32>().ok()?;
        Some((major, minor, patch))
    };
    match (parse_triple(latest_tag), parse_triple(current_ver)) {
        (Some(latest), Some(cur)) => latest > cur,
        _ => false,
    }
}

fn newer_build(latest: &str, installed: Option<&str>) -> bool {
    matches!((latest.parse::<u64>(),installed.and_then(|n|n.parse::<u64>().ok())),(Ok(new),Some(current)) if new>current)
}

#[cfg(test)]
mod genius_tests {
    use super::*;

    #[test]
    fn rolling_updates_compare_build_numbers() {
        assert!(super::newer_build("101", Some("99")));
        assert!(!super::newer_build("99", Some("99")));
        assert!(!super::newer_build("99", None));
    }
    #[test]
    fn compares_semver_release_tags_correctly() {
        assert!(is_newer_version("v0.2.1", "0.2.0"));
        assert!(is_newer_version("v1.0.0", "0.9.9"));
        assert!(!is_newer_version("v0.2.0", "0.2.0"));
        assert!(!is_newer_version("v0.1.9", "0.2.0"));
    }

    #[test]
    fn extracts_genius_lyrics_html_cleanly() {
        let html = r#"
        <html><body>
          <div data-lyrics-container="true" class="Lyrics__Container">
            <div data-exclude-from-selection="true">12 Contributors<span>Lyrics</span></div>
            [Verse 1]<br/>Hello &amp; welcome<br>It&#x27;s &quot;SCPulse&quot;
          </div>
          <div data-lyrics-container="true">
            Line two<br />Line three&#39;s vibe
          </div>
        </body></html>"#;
        let lines = extract_genius_lyrics_from_html(html);
        assert_eq!(
            lines,
            vec![
                "[Verse 1]",
                "Hello & welcome",
                "It's \"SCPulse\"",
                "Line two",
                "Line three's vibe",
            ]
        );
    }
}
