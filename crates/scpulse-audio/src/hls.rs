use crate::cache::AudioDiskCache;
use bytes::Bytes;
use futures_util::StreamExt;
use scpulse_core::StreamProtocol;
use std::io::{self, Read};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use tokio::io::AsyncWriteExt;
use tokio::sync::mpsc;
use tracing::{debug, warn};

/// Parsed HLS playlist segments (optional `#EXT-X-MAP` initialization segment + media segments).
#[derive(Debug, Clone, Default)]
pub struct HlsPlaylist {
    pub init_segment_url: Option<String>,
    pub segments: Vec<HlsSegment>,
}

#[derive(Debug, Clone)]
pub struct HlsSegment {
    pub url: String,
    pub duration_ms: u64,
}

/// Parses an `.m3u8` media playlist from SoundCloud CDN.
pub fn parse_m3u8_playlist(m3u8_text: &str, base_url: &str) -> HlsPlaylist {
    let mut playlist = HlsPlaylist::default();
    let mut pending_duration_ms: u64 = 0;

    for raw_line in m3u8_text.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }

        if let Some(rest) = line.strip_prefix("#EXT-X-MAP:") {
            if let Some(uri) = extract_quoted_uri(rest) {
                playlist.init_segment_url = Some(resolve_relative_url(base_url, &uri));
            }
            continue;
        }

        if let Some(rest) = line.strip_prefix("#EXTINF:") {
            let dur_str = rest.split(',').next().unwrap_or("0").trim();
            if let Ok(secs) = dur_str.parse::<f64>() {
                pending_duration_ms = (secs * 1000.0).round() as u64;
            }
            continue;
        }

        if line.starts_with('#') {
            continue;
        }

        playlist.segments.push(HlsSegment {
            url: resolve_relative_url(base_url, line),
            duration_ms: pending_duration_ms,
        });
        pending_duration_ms = 0;
    }

    playlist
}

fn extract_quoted_uri(attrs: &str) -> Option<String> {
    let idx = attrs.find("URI=\"")?;
    let after = &attrs[idx + 5..];
    let end = after.find('"')?;
    Some(after[..end].to_string())
}

fn resolve_relative_url(base_url: &str, target: &str) -> String {
    if target.starts_with("http://") || target.starts_with("https://") {
        return target.to_string();
    }
    if let Ok(base) = reqwest::Url::parse(base_url) {
        if let Ok(joined) = base.join(target) {
            return joined.to_string();
        }
    }
    target.to_string()
}

pub struct CacheRecordTarget {
    pub cache: AudioDiskCache,
    pub tmp_path: PathBuf,
    pub final_path: PathBuf,
}

/// Spawns a bounded RAM prefetcher (~4 HLS segments = ~640 KB max in RAM) and returns a synchronous
/// `std::io::Read` stream suitable for Symphonia's `ReadOnlySource`.
///
/// When `cache_target` is `Some(...)` (and `start_ms == 0`), downloaded bytes are simultaneously
/// recorded to a temp file and atomically committed on completion for 0-ping offline replay.
pub fn spawn_ram_stream_reader(
    rt_handle: &tokio::runtime::Handle,
    http: reqwest::Client,
    stream_url: String,
    protocol: StreamProtocol,
    start_ms: u64,
    cancel_flag: Arc<AtomicBool>,
    buffered_ms: Arc<AtomicU64>,
    actual_start_ms_out: Arc<AtomicU64>,
    cache_target: Option<CacheRecordTarget>,
) -> RamChannelReader {
    let capacity = match protocol {
        StreamProtocol::Hls => 4,
        _ => 12,
    };
    let (tx, rx) = mpsc::channel::<Result<Bytes, String>>(capacity);

    let task_cancel = cancel_flag.clone();
    rt_handle.spawn(async move {
        let active_cache = if start_ms == 0 { cache_target } else { None };
        let res = match protocol {
            StreamProtocol::Hls => {
                prefetch_hls_segments(
                    &http,
                    &stream_url,
                    start_ms,
                    &tx,
                    &task_cancel,
                    &buffered_ms,
                    &actual_start_ms_out,
                    active_cache,
                )
                .await
            }
            _ => {
                actual_start_ms_out.store(0, Ordering::Relaxed);
                prefetch_progressive(&http, &stream_url, &tx, &task_cancel, active_cache).await
            }
        };

        if let Err(err) = res {
            if !task_cancel.load(Ordering::Relaxed) {
                warn!("Audio stream prefetch error: {err}");
                let _ = tx.send(Err(err)).await;
            }
        }
    });

    RamChannelReader {
        rx,
        current_chunk: Bytes::new(),
        offset: 0,
        cancel_flag,
    }
}

async fn prefetch_hls_segments(
    http: &reqwest::Client,
    m3u8_url: &str,
    start_ms: u64,
    tx: &mpsc::Sender<Result<Bytes, String>>,
    cancel_flag: &AtomicBool,
    buffered_ms: &AtomicU64,
    actual_start_ms_out: &AtomicU64,
    cache_target: Option<CacheRecordTarget>,
) -> Result<(), String> {
    let m3u8_text = http
        .get(m3u8_url)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?
        .text()
        .await
        .map_err(|e| e.to_string())?;

    let playlist = parse_m3u8_playlist(&m3u8_text, m3u8_url);

    // Find segment index matching `start_ms` for instant HLS seeking
    let mut start_idx = 0usize;
    let mut elapsed_ms = 0u64;
    if start_ms > 0 {
        for (idx, seg) in playlist.segments.iter().enumerate() {
            if elapsed_ms + seg.duration_ms > start_ms {
                start_idx = idx;
                break;
            }
            elapsed_ms = elapsed_ms.saturating_add(seg.duration_ms);
            start_idx = idx;
        }
    }
    actual_start_ms_out.store(elapsed_ms, Ordering::Relaxed);

    debug!(
        "Loaded HLS playlist with {} segments (init_map={}, seek_seg={} @ {}ms)",
        playlist.segments.len(),
        playlist.init_segment_url.is_some(),
        start_idx,
        elapsed_ms
    );

    let mut cache_file = match &cache_target {
        Some(target) => tokio::fs::File::create(&target.tmp_path).await.ok(),
        None => None,
    };

    if let Some(init_url) = &playlist.init_segment_url {
        if cancel_flag.load(Ordering::Relaxed) {
            cleanup_temp_cache(&cache_target);
            return Ok(());
        }
        let init_bytes = fetch_segment_with_retry(http, init_url).await?;
        if let Some(f) = cache_file.as_mut() {
            let _ = f.write_all(&init_bytes).await;
        }
        if tx.send(Ok(init_bytes)).await.is_err() {
            cleanup_temp_cache(&cache_target);
            return Ok(());
        }
    }

    let mut total_buffered_ms = elapsed_ms;
    for seg in playlist.segments.iter().skip(start_idx) {
        if cancel_flag.load(Ordering::Relaxed) {
            cleanup_temp_cache(&cache_target);
            return Ok(());
        }
        let data = fetch_segment_with_retry(http, &seg.url).await?;
        if let Some(f) = cache_file.as_mut() {
            let _ = f.write_all(&data).await;
        }
        total_buffered_ms = total_buffered_ms.saturating_add(seg.duration_ms);
        buffered_ms.store(total_buffered_ms, Ordering::Relaxed);

        // Backpressures automatically when 4 segments are queued in RAM!
        if tx.send(Ok(data)).await.is_err() {
            cleanup_temp_cache(&cache_target);
            return Ok(());
        }
    }

    if let (Some(mut f), Some(target)) = (cache_file, cache_target) {
        let _ = f.flush().await;
        drop(f);
        target.cache.commit_temp(&target.tmp_path, &target.final_path);
    }

    Ok(())
}

fn cleanup_temp_cache(target: &Option<CacheRecordTarget>) {
    if let Some(t) = target {
        let _ = std::fs::remove_file(&t.tmp_path);
    }
}

async fn fetch_segment_with_retry(http: &reqwest::Client, url: &str) -> Result<Bytes, String> {
    let mut last_err = String::new();
    for attempt in 0..3 {
        match http.get(url).send().await {
            Ok(resp) => match resp.error_for_status() {
                Ok(ok_resp) => match ok_resp.bytes().await {
                    Ok(bytes) => return Ok(bytes),
                    Err(e) => last_err = e.to_string(),
                },
                Err(e) => last_err = e.to_string(),
            },
            Err(e) => last_err = e.to_string(),
        }
        if attempt < 2 {
            tokio::time::sleep(std::time::Duration::from_millis(250 * (attempt + 1))).await;
        }
    }
    Err(format!("Segment download failed after 3 attempts: {last_err}"))
}

async fn prefetch_progressive(
    http: &reqwest::Client,
    stream_url: &str,
    tx: &mpsc::Sender<Result<Bytes, String>>,
    cancel_flag: &AtomicBool,
    cache_target: Option<CacheRecordTarget>,
) -> Result<(), String> {
    let resp = http
        .get(stream_url)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?;

    let mut cache_file = match &cache_target {
        Some(target) => tokio::fs::File::create(&target.tmp_path).await.ok(),
        None => None,
    };

    let mut byte_stream = resp.bytes_stream();
    while let Some(item) = byte_stream.next().await {
        if cancel_flag.load(Ordering::Relaxed) {
            cleanup_temp_cache(&cache_target);
            return Ok(());
        }
        let chunk = item.map_err(|e| e.to_string())?;
        if !chunk.is_empty() {
            if let Some(f) = cache_file.as_mut() {
                let _ = f.write_all(&chunk).await;
            }
            if tx.send(Ok(chunk)).await.is_err() {
                cleanup_temp_cache(&cache_target);
                return Ok(());
            }
        }
    }

    if let (Some(mut f), Some(target)) = (cache_file, cache_target) {
        let _ = f.flush().await;
        drop(f);
        target.cache.commit_temp(&target.tmp_path, &target.final_path);
    }
    Ok(())
}

/// Synchronous `std::io::Read` bridge consumed by Symphonia on the dedicated audio decoding thread.
pub struct RamChannelReader {
    rx: mpsc::Receiver<Result<Bytes, String>>,
    current_chunk: Bytes,
    offset: usize,
    cancel_flag: Arc<AtomicBool>,
}

impl Read for RamChannelReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() || self.cancel_flag.load(Ordering::Relaxed) {
            return Ok(0);
        }

        while self.offset >= self.current_chunk.len() {
            match self.rx.blocking_recv() {
                Some(Ok(next_bytes)) => {
                    self.current_chunk = next_bytes;
                    self.offset = 0;
                }
                Some(Err(err_msg)) => {
                    return Err(io::Error::new(io::ErrorKind::Other, err_msg));
                }
                None => {
                    // Clean EOF
                    return Ok(0);
                }
            }
            if self.cancel_flag.load(Ordering::Relaxed) {
                return Ok(0);
            }
        }

        let available = &self.current_chunk[self.offset..];
        let to_copy = available.len().min(buf.len());
        buf[..to_copy].copy_from_slice(&available[..to_copy]);
        self.offset += to_copy;
        Ok(to_copy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_m3u8_with_init_map_and_segments() {
        let sample = r#"
#EXTM3U
#EXT-X-VERSION:6
#EXT-X-TARGETDURATION:10
#EXT-X-MAP:URI="https://cf-hls-media.sndcdn.com/init.mp4"
#EXTINF:9.984,
https://cf-hls-media.sndcdn.com/seg0.m4s
#EXTINF:10.012,
seg1.m4s
#EXT-X-ENDLIST
"#;
        let parsed = parse_m3u8_playlist(sample, "https://cf-hls-media.sndcdn.com/playlist.m3u8");
        assert_eq!(
            parsed.init_segment_url.as_deref(),
            Some("https://cf-hls-media.sndcdn.com/init.mp4")
        );
        assert_eq!(parsed.segments.len(), 2);
        assert_eq!(parsed.segments[0].duration_ms, 9984);
        assert_eq!(
            parsed.segments[1].url,
            "https://cf-hls-media.sndcdn.com/seg1.m4s"
        );
    }
}
