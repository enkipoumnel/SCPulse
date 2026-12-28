#[derive(Debug, Clone)]
pub struct LyricLine {
    pub time_ms: u64,
    pub text: String,
    pub words: Vec<(u64, String)>,
}

#[derive(Debug, Clone)]
pub enum LyricsState {
    Idle,
    Loading,
    Synced(Vec<LyricLine>),
    Plain(Vec<String>),
    NotFound,
}

/// Downsamples SoundCloud waveform samples into `buckets` normalized bars.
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
        let first = timestamps[0];
        let mut words = Vec::new();
        let mut start = first;
        let mut remaining = rest;
        let mut offset = 0;
        while let Some(open) = remaining[offset..].find('<').map(|x| x + offset) {
            let Some(end) = remaining[open..].find('>').map(|x| x + open) else {
                break;
            };
            let Some(ms) = parse_lrc_timestamp(&remaining[open + 1..end]) else {
                offset = open + 1;
                continue;
            };
            if open > 0 {
                words.push((start, remaining[..open].to_owned()));
            }
            start = ms;
            remaining = &remaining[end + 1..];
            offset = 0;
        }
        let text = if remaining.len() != rest.len() {
            words.push((start, remaining.to_owned()));
            words
                .iter()
                .map(|(_, word)| word.as_str())
                .collect::<String>()
        } else {
            rest.to_owned()
        };
        if text.is_empty() {
            continue;
        }
        for ts in timestamps {
            lines.push(LyricLine {
                time_ms: ts,
                text: text.clone(),
                words: words
                    .iter()
                    .map(|(time, s)| (ts.saturating_add(time.saturating_sub(first)), s.clone()))
                    .collect(),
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
        _ => frac_clean.get(..3)?.parse::<u64>().ok()?,
    };
    mins.checked_mul(60_000)?
        .checked_add(secs.checked_mul(1000)?)?
        .checked_add(frac_ms)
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
    fn enhanced_words_keep_spacing() {
        let lines = parse_lrc("[00:01.00]<00:01.05>один <00:01.50>два<00:02.00>");
        assert_eq!(lines[0].text, "один два");
        assert_eq!(lines[0].words[1], (1500, "два".into()));
        assert!(parse_lrc("[00:03.00]три")[0].words.is_empty());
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
