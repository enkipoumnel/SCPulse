use iced::widget::image;
use serde::Deserialize;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct LyricLine {
    pub time_ms: u64,
    pub text: String,
}

#[derive(Debug, Clone)]
pub enum LyricsState {
    Idle,
    Loading,
    Synced(Vec<LyricLine>),
    Plain(Vec<String>),
    NotFound,
}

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

pub fn build_media_http_client(proxy_url: Option<&str>) -> reqwest::Client {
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

pub async fn fetch_artwork(client: reqwest::Client, url: String) -> Option<image::Handle> {
    let resp = client.get(&url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let bytes = resp.bytes().await.ok()?;
    if bytes.is_empty() || bytes.len() > 4 * 1024 * 1024 {
        return None;
    }
    Some(image::Handle::from_bytes(bytes))
}

pub async fn fetch_waveform(client: reqwest::Client, url: String, buckets: usize) -> Option<Vec<f32>> {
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

pub fn downsample_waveform(samples: &[f32], height_hint: f32, buckets: usize) -> Vec<f32> {
    let n = buckets.clamp(16, 128);
    if samples.is_empty() {
        return vec![0.25; n];
    }
    let max_sample = samples
        .iter()
        .copied()
        .fold(height_hint.max(1.0), f32::max)
        .max(1.0);

    let mut out = Vec::with_capacity(n);
    let len = samples.len();
    for i in 0..n {
        let start = (i * len) / n;
        let end = (((i + 1) * len) / n).max(start + 1).min(len);
        let slice = &samples[start..end];
        let peak = slice.iter().copied().fold(0.0f32, f32::max);
        let avg = slice.iter().copied().sum::<f32>() / (slice.len() as f32);
        let blended = (peak * 0.65 + avg * 0.35) / max_sample;
        out.push(blended.clamp(0.10, 1.0));
    }
    out
}

/// Fetches synced LRC (or plain) lyrics from LRCLIB (`https://lrclib.net`).
pub async fn fetch_lyrics(
    client: reqwest::Client,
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

/// Cleans SoundCloud-style titles such as `"FACE - Юморист (prod. by Tec) [Official Audio]"`.
pub fn normalize_track_query(artist: &str, title: &str) -> (String, String) {
    let mut a = artist.trim().to_string();
    let mut t = title.trim().to_string();

    // If title itself contains "Artist — Title" or "Artist - Title", split it
    for sep in [" — ", " - ", " – "] {
        if let Some((left, right)) = t.split_once(sep) {
            if !left.trim().is_empty() && !right.trim().is_empty() {
                a = left.trim().to_string();
                t = right.trim().to_string();
                break;
            }
        }
    }

    // Strip parenthetical / bracketed noise like (prod. by ...), [Official Video], (feat. ...)
    t = strip_brackets(&t, '(', ')');
    t = strip_brackets(&t, '[', ']');
    t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    a = a.split_whitespace().collect::<Vec<_>>().join(" ");

    (a, t)
}

fn strip_brackets(input: &str, open: char, close: char) -> String {
    let mut out = String::with_capacity(input.len());
    let mut depth = 0usize;
    for ch in input.chars() {
        if ch == open {
            depth += 1;
        } else if ch == close {
            depth = depth.saturating_sub(1);
        } else if depth == 0 {
            out.push(ch);
        }
    }
    out
}

/// Parses standard LRC synced lyrics (`[mm:ss.xx] text`) into sorted millisecond timestamps.
pub fn parse_lrc(lrc: &str) -> Vec<LyricLine> {
    let mut lines = Vec::new();
    for raw in lrc.lines() {
        let mut rest = raw.trim();
        let mut timestamps = Vec::new();

        while rest.starts_with('[') {
            let Some(close_idx) = rest.find(']') else {
                break;
            };
            let tag = &rest[1..close_idx];
            if let Some(ms) = parse_lrc_timestamp(tag) {
                timestamps.push(ms);
            }
            rest = rest[close_idx + 1..].trim_start();
        }

        if timestamps.is_empty() || rest.is_empty() {
            continue;
        }
        for ts in timestamps {
            lines.push(LyricLine {
                time_ms: ts,
                text: rest.to_string(),
            });
        }
    }
    lines.sort_by_key(|l| l.time_ms);
    lines
}

fn parse_lrc_timestamp(tag: &str) -> Option<u64> {
    let (mins_str, sec_part) = tag.split_once(':')?;
    let mins: u64 = mins_str.trim().parse().ok()?;
    let (secs_str, frac_str) = match sec_part.split_once('.') {
        Some((s, f)) => (s, f),
        None => (sec_part, "0"),
    };
    let secs: u64 = secs_str.trim().parse().ok()?;
    let frac_clean = frac_str.trim();
    let frac_ms: u64 = match frac_clean.len() {
        0 => 0,
        1 => frac_clean.parse::<u64>().ok()? * 100,
        2 => frac_clean.parse::<u64>().ok()? * 10,
        _ => frac_clean[..3].parse::<u64>().ok()?,
    };
    Some(mins * 60_000 + secs * 1000 + frac_ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_synced_lrc_timestamps() {
        let lrc = "[00:12.50] Somewhere in the static\n[01:02.30] Calling through the distance\n";
        let lines = parse_lrc(lrc);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].time_ms, 12_500);
        assert_eq!(lines[0].text, "Somewhere in the static");
        assert_eq!(lines[1].time_ms, 62_300);
    }

    #[test]
    fn normalizes_soundcloud_titles() {
        let (a, t) = normalize_track_query("uploader", "FACE - Юморист (prod. by Tec)");
        assert_eq!(a, "FACE");
        assert_eq!(t, "Юморист");
    }

    #[test]
    fn downsamples_soundcloud_waveform() {
        let samples = vec![10.0, 50.0, 140.0, 70.0, 20.0, 100.0, 140.0, 30.0];
        let bars = downsample_waveform(&samples, 140.0, 16);
        assert_eq!(bars.len(), 16);
        assert!(bars.iter().all(|&v| (0.10..=1.0).contains(&v)));
    }
}
