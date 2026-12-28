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

/// Parameters for spawning an in-memory bounded audio stream prefetch task.
pub struct RamStreamRequest {
    pub http: reqwest::Client,
    pub stream_url: String,
    pub protocol: StreamProtocol,
    pub start_ms: u64,
    pub cancel_flag: Arc<AtomicBool>,
    pub actual_start_ms_out: Arc<AtomicU64>,
    pub cache_target: Option<CacheRecordTarget>,
}

/// Spawns a bounded RAM prefetcher (~4 HLS segments = ~640 KB max in RAM) and returns a synchronous
/// `std::io::Read` stream suitable for Symphonia's `ReadOnlySource`.
///
/// When `cache_target` is `Some(...)` (and `start_ms == 0`), downloaded bytes are simultaneously
/// recorded to a temp file and atomically committed on completion for 0-ping offline replay.
pub fn spawn_ram_stream_reader(
    rt_handle: &tokio::runtime::Handle,
    req: RamStreamRequest,
) -> RamChannelReader {
    let RamStreamRequest {
        http,
        stream_url,
        protocol,
        start_ms,
        cancel_flag,
        actual_start_ms_out,
        cache_target,
    } = req;
    let capacity = match protocol {
        StreamProtocol::Hls => 8,
        _ => 16,
    };
    let (tx, rx) = mpsc::channel::<Result<Bytes, String>>(capacity);

    let playlist_ms = Arc::new(AtomicU64::new(0));
    let duration_out = playlist_ms.clone();
    let task_cancel = cancel_flag.clone();
    let download = rt_handle.spawn(async move {
        let active_cache = if start_ms == 0 { cache_target } else { None };
        let res = match protocol {
            StreamProtocol::Hls => {
                prefetch_hls_segments(
                    &http,
                    &stream_url,
                    start_ms,
                    &tx,
                    &task_cancel,
                    &actual_start_ms_out,
                    &duration_out,
                    active_cache,
                )
                .await
            }
            StreamProtocol::Other(_) => Err("Unsupported stream protocol".into()),
            StreamProtocol::Progressive => {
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
        playlist_ms,
        abort: download.abort_handle(),
        rx,
        current_chunk: Bytes::new(),
        offset: 0,
        cancel_flag,
    }
}

#[allow(clippy::too_many_arguments)]
async fn prefetch_hls_segments(
    http: &reqwest::Client,
    m3u8_url: &str,
    start_ms: u64,
    tx: &mpsc::Sender<Result<Bytes, String>>,
    cancel_flag: &AtomicBool,
    actual_start_ms_out: &AtomicU64,
    duration_out: &AtomicU64,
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

    if has_encrypted_segments(&m3u8_text) {
        return Err("Encrypted HLS is not supported".into());
    }
    let playlist = parse_m3u8_playlist(&m3u8_text, m3u8_url);

    if m3u8_text
        .lines()
        .any(|line| line.trim() == "#EXT-X-ENDLIST")
    {
        let duration = playlist
            .segments
            .iter()
            .fold(0u64, |sum, s| sum.saturating_add(s.duration_ms));
        duration_out.store(duration, Ordering::Relaxed);
    }

    // Find segment index matching `start_ms` for instant HLS seeking
    let (start_idx, elapsed_ms) = find_hls_seek_segment(&playlist.segments, start_ms);
    actual_start_ms_out.store(elapsed_ms, Ordering::Relaxed);

    debug!(
        "Loaded HLS playlist with {} segments (init_map={}, seek_seg={} @ {}ms)",
        playlist.segments.len(),
        playlist.init_segment_url.is_some(),
        start_idx,
        elapsed_ms
    );

    let mut cache_writer = TempCacheWriter::create(cache_target).await;

    if let Some(init_url) = &playlist.init_segment_url {
        if cancel_flag.load(Ordering::Relaxed) {
            return Ok(());
        }
        let init_bytes = fetch_segment_with_retry(http, init_url, cancel_flag).await?;
        if let Some(writer) = cache_writer.as_mut() {
            writer.write(&init_bytes).await;
        }
        if tx.send(Ok(init_bytes)).await.is_err() {
            return Ok(());
        }
    }

    for seg in playlist.segments.iter().skip(start_idx) {
        if cancel_flag.load(Ordering::Relaxed) {
            return Ok(());
        }
        let data = fetch_segment_with_retry(http, &seg.url, cancel_flag).await?;

        // Deliver audio to the decoder BEFORE flushing to disk cache so disk I/O never stalls playback!
        if tx.send(Ok(data.clone())).await.is_err() {
            return Ok(());
        }
        if let Some(writer) = cache_writer.as_mut() {
            writer.write(&data).await;
        }
    }

    if let Some(writer) = cache_writer {
        writer.commit().await;
    }

    Ok(())
}

/// RAII writer for offline audio cache temp files.
/// Closes the file handle before removing `.tmp` (required on Windows),
/// cleans up automatically on early return/error/cancellation,
/// and refuses to commit if any write or flush failed.
struct TempCacheWriter {
    file: Option<tokio::fs::File>,
    target: CacheRecordTarget,
    write_failed: bool,
    committed: bool,
}

impl TempCacheWriter {
    async fn create(target: Option<CacheRecordTarget>) -> Option<Self> {
        let target = target?;
        match tokio::fs::File::create(&target.tmp_path).await {
            Ok(file) => Some(Self {
                file: Some(file),
                target,
                write_failed: false,
                committed: false,
            }),
            Err(err) => {
                warn!(
                    "Failed to create temp audio cache file {}: {err}",
                    target.tmp_path.display()
                );
                None
            }
        }
    }

    async fn write(&mut self, data: &[u8]) {
        if self.write_failed {
            return;
        }
        if let Some(file) = self.file.as_mut() {
            if let Err(err) = file.write_all(data).await {
                warn!(
                    "Failed to write temp audio cache file {}: {err}",
                    self.target.tmp_path.display()
                );
                self.write_failed = true;
                self.file = None;
            }
        }
    }

    async fn commit(mut self) {
        if self.write_failed {
            return;
        }
        if let Some(mut file) = self.file.take() {
            if let Err(err) = file.flush().await {
                warn!(
                    "Failed to flush temp audio cache file {}: {err}",
                    self.target.tmp_path.display()
                );
                self.write_failed = true;
                return;
            }
            drop(file);
            self.target
                .cache
                .commit_temp(&self.target.tmp_path, &self.target.final_path);
            self.committed = true;
        }
    }
}

impl Drop for TempCacheWriter {
    fn drop(&mut self) {
        if !self.committed {
            // Explicitly close file handle before unlinking (Windows sharing violation otherwise)
            self.file.take();
            let _ = std::fs::remove_file(&self.target.tmp_path);
        }
    }
}

fn has_encrypted_segments(manifest: &str) -> bool {
    manifest.lines().any(|line| {
        line.trim()
            .strip_prefix("#EXT-X-KEY:")
            .is_some_and(|attrs| attrs.trim() != "METHOD=NONE")
    })
}

fn find_hls_seek_segment(segments: &[HlsSegment], start_ms: u64) -> (usize, u64) {
    if start_ms == 0 || segments.is_empty() {
        return (0, 0);
    }
    let mut elapsed_ms = 0u64;
    for (idx, seg) in segments.iter().enumerate() {
        if elapsed_ms.saturating_add(seg.duration_ms) > start_ms || idx + 1 == segments.len() {
            return (idx, elapsed_ms);
        }
        elapsed_ms = elapsed_ms.saturating_add(seg.duration_ms);
    }
    (0, 0)
}

async fn fetch_segment_with_retry(
    http: &reqwest::Client,
    url: &str,
    cancel_flag: &AtomicBool,
) -> Result<Bytes, String> {
    let mut last_err = String::new();
    for attempt in 0..3 {
        if cancel_flag.load(Ordering::Relaxed) {
            return Err("Segment download cancelled".to_string());
        }
        match http
            .get(url)
            .timeout(std::time::Duration::from_secs(7))
            .send()
            .await
        {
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
            let backoff_ms = 250 * (attempt + 1);
            let mut waited = 0u64;
            while waited < backoff_ms {
                if cancel_flag.load(Ordering::Relaxed) {
                    return Err("Segment download cancelled".to_string());
                }
                let step = (backoff_ms - waited).min(50);
                tokio::time::sleep(std::time::Duration::from_millis(step)).await;
                waited += step;
            }
        }
    }
    Err(format!(
        "Segment download failed after 3 attempts: {last_err}"
    ))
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

    let mut cache_writer = TempCacheWriter::create(cache_target).await;

    let mut byte_stream = resp.bytes_stream();
    while let Some(item) = byte_stream.next().await {
        if cancel_flag.load(Ordering::Relaxed) {
            return Ok(());
        }
        let chunk = item.map_err(|e| e.to_string())?;
        if !chunk.is_empty() {
            if let Some(writer) = cache_writer.as_mut() {
                writer.write(&chunk).await;
            }
            if tx.send(Ok(chunk)).await.is_err() {
                return Ok(());
            }
        }
    }

    if let Some(writer) = cache_writer {
        writer.commit().await;
    }
    Ok(())
}

/// Synchronous `std::io::Read` bridge consumed by Symphonia on the dedicated audio decoding thread.
pub struct RamChannelReader {
    pub(crate) playlist_ms: Arc<AtomicU64>,
    pub(crate) abort: tokio::task::AbortHandle,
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
                    return Err(io::Error::other(err_msg));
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
    fn rejects_encrypted_hls_before_fetching_segments() {
        assert!(has_encrypted_segments(
            "#EXTM3U\n#EXT-X-KEY:METHOD=SAMPLE-AES-CTR,URI=\"test\""
        ));
        assert!(!has_encrypted_segments("#EXTM3U\n#EXT-X-KEY:METHOD=NONE"));
    }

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

    #[tokio::test]
    async fn temp_cache_writer_removes_tmp_on_drop_without_commit() {
        let dir = std::env::temp_dir().join(format!(
            "scpulse-hls-drop-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let cache = AudioDiskCache::new(&dir, 10);
        let (tmp_path, final_path) = cache.paths_for_recording(42, "audio/mpeg");
        {
            let mut writer = TempCacheWriter::create(Some(CacheRecordTarget {
                cache: cache.clone(),
                tmp_path: tmp_path.clone(),
                final_path: final_path.clone(),
            }))
            .await
            .expect("temp file created");
            writer.write(b"partial-audio").await;
            assert!(tmp_path.exists());
        }
        assert!(!tmp_path.exists(), "tmp file must be deleted on Drop");
        assert!(!final_path.exists(), "final file must not exist");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn temp_cache_writer_refuses_commit_after_write_failure() {
        let dir = std::env::temp_dir().join(format!(
            "scpulse-hls-fail-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let cache = AudioDiskCache::new(&dir, 10);
        let (tmp_path, final_path) = cache.paths_for_recording(43, "audio/mpeg");
        let mut writer = TempCacheWriter::create(Some(CacheRecordTarget {
            cache: cache.clone(),
            tmp_path: tmp_path.clone(),
            final_path: final_path.clone(),
        }))
        .await
        .expect("temp file created");
        writer.write(b"ok-prefix").await;
        writer.write_failed = true;
        writer.commit().await;

        assert!(
            !tmp_path.exists(),
            "tmp file must be removed after failed commit"
        );
        assert!(!final_path.exists(), "corrupted file must not be committed");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
