use crate::eq::{EqFilterBank, SharedEqParams};
use rodio::Source;
use std::io::Read;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use symphonia::core::audio::{SampleBuffer, SignalSpec};
use symphonia::core::codecs::{Decoder, DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::{MediaSourceStream, ReadOnlySource};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::Time;
use thiserror::Error;
use tokio::sync::Notify;
use tracing::{debug, warn};

#[derive(Debug, Error)]
pub enum DecodeInitError {
    #[error("Failed to probe audio stream format: {0}")]
    Probe(String),
    #[error("No supported audio track inside stream")]
    NoAudioTrack,
    #[error("Failed to initialize pure-Rust codec decoder: {0}")]
    CodecInit(String),
}

/// Pure-Rust streaming `rodio::Source` backed by `Symphonia`'s non-seekable `ReadOnlySource`.
/// Resilient to HLS segment boundaries and tracks exact playback progress in milliseconds.
pub struct SymphoniaStreamSource {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track_id: u32,
    channels: u16,
    sample_rate: u32,
    sample_buf: Option<(SignalSpec, SampleBuffer<f32>)>,
    samples: Vec<f32>,
    sample_idx: usize,
    emitted_frames: u64,
    base_offset_ms: Arc<AtomicU64>,
    position_ms: Arc<AtomicU64>,
    cancel_flag: Arc<AtomicBool>,
    finished_flag: Arc<AtomicBool>,
    finished_notify: Arc<Notify>,
    emit_telemetry: bool,
}

impl SymphoniaStreamSource {
    pub fn try_new<R>(
        reader: R,
        mime_type: &str,
        base_offset_ms: Arc<AtomicU64>,
        position_ms: Arc<AtomicU64>,
        cancel_flag: Arc<AtomicBool>,
        finished_flag: Arc<AtomicBool>,
        finished_notify: Arc<Notify>,
    ) -> Result<Self, DecodeInitError>
    where
        R: Read + Send + Sync + 'static,
    {
        let ro_source = ReadOnlySource::new(reader);
        let mss = MediaSourceStream::new(Box::new(ro_source), Default::default());
        Self::from_media_source(
            mss,
            mime_type,
            None,
            base_offset_ms,
            position_ms,
            cancel_flag,
            finished_flag,
            finished_notify,
        )
    }

    /// Creates a seekable `SymphoniaStreamSource` from a local cached file and seeks to `start_ms`.
    #[allow(clippy::too_many_arguments)]
    pub fn try_new_local_file(
        file: std::fs::File,
        mime_type: &str,
        start_ms: u64,
        base_offset_ms: Arc<AtomicU64>,
        position_ms: Arc<AtomicU64>,
        cancel_flag: Arc<AtomicBool>,
        finished_flag: Arc<AtomicBool>,
        finished_notify: Arc<Notify>,
    ) -> Result<Self, DecodeInitError> {
        let mss = MediaSourceStream::new(Box::new(file), Default::default());
        Self::from_media_source(
            mss,
            mime_type,
            Some(start_ms),
            base_offset_ms,
            position_ms,
            cancel_flag,
            finished_flag,
            finished_notify,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn from_media_source(
        mss: MediaSourceStream,
        mime_type: &str,
        seek_ms: Option<u64>,
        base_offset_ms: Arc<AtomicU64>,
        position_ms: Arc<AtomicU64>,
        cancel_flag: Arc<AtomicBool>,
        finished_flag: Arc<AtomicBool>,
        finished_notify: Arc<Notify>,
    ) -> Result<Self, DecodeInitError> {
        let mut hint = Hint::new();
        let lower_mime = mime_type.to_ascii_lowercase();
        if lower_mime.contains("audio/mpeg") {
            hint.mime_type("audio/mpeg");
            hint.with_extension("mp3");
        } else if lower_mime.contains("mp4") || lower_mime.contains("aac") {
            hint.with_extension("m4a");
        }

        let probed = symphonia::default::get_probe()
            .format(
                &hint,
                mss,
                &FormatOptions {
                    enable_gapless: true,
                    ..Default::default()
                },
                &MetadataOptions::default(),
            )
            .map_err(|e| DecodeInitError::Probe(e.to_string()))?;

        let mut format = probed.format;
        let track = format
            .tracks()
            .iter()
            .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
            .ok_or(DecodeInitError::NoAudioTrack)?;

        let track_id = track.id;
        let codec_params = track.codec_params.clone();
        let channels = codec_params.channels.map(|c| c.count() as u16).unwrap_or(2);
        let sample_rate = codec_params.sample_rate.unwrap_or(44_100);

        let mut need_manual_skip = false;
        if let Some(start_ms) = seek_ms.filter(|&ms| ms > 0) {
            let secs = start_ms / 1000;
            let frac = (start_ms % 1000) as f64 / 1000.0;
            let seek_res = format.seek(
                SeekMode::Accurate,
                SeekTo::Time {
                    time: Time::new(secs, frac),
                    track_id: Some(track_id),
                },
            );
            if seek_res.is_ok() {
                base_offset_ms.store(start_ms, Ordering::Relaxed);
                position_ms.store(start_ms, Ordering::Relaxed);
            } else {
                need_manual_skip = true;
            }
        }

        let decoder = symphonia::default::get_codecs()
            .make(&codec_params, &DecoderOptions::default())
            .map_err(|e| DecodeInitError::CodecInit(e.to_string()))?;

        let mut src = Self {
            format,
            decoder,
            track_id,
            channels,
            sample_rate,
            sample_buf: None,
            samples: Vec::with_capacity(4096),
            sample_idx: 0,
            emitted_frames: 0,
            base_offset_ms,
            position_ms,
            cancel_flag,
            finished_flag,
            finished_notify,
            emit_telemetry: true,
        };

        if let (true, Some(start_ms)) = (need_manual_skip, seek_ms) {
            src.skip_initial_ms(start_ms);
        } else {
            // Decode first packet immediately to lock in accurate sample_rate & channel count
            if !src.decode_next_packet() {
                return Err(DecodeInitError::NoAudioTrack);
            }
        }
        debug!(
            "Initialized Symphonia stream decoder: {} Hz, {} ch",
            src.sample_rate, src.channels
        );
        Ok(src)
    }

    /// Fast-forwards non-seekable streams (such as progressive HTTP or raw concatenated HLS cache)
    /// by discarding decoded packets until `target_ms` from stream start is reached.
    pub fn skip_initial_ms(&mut self, target_ms: u64) {
        self.skip_delta_ms(target_ms, 0);
    }

    /// Fast-forwards `delta_ms` from the current stream start (whose absolute track timestamp is
    /// `segment_start_ms`) by discarding decoded PCM packets. Used for sample-accurate seeking
    /// inside an HLS segment (typically 0–10s, decoded in a few milliseconds in RAM) as well as
    /// progressive streams (`segment_start_ms = 0`).
    pub fn skip_delta_ms(&mut self, delta_ms: u64, segment_start_ms: u64) {
        if delta_ms == 0 {
            self.base_offset_ms
                .store(segment_start_ms, Ordering::Relaxed);
            self.position_ms.store(segment_start_ms, Ordering::Relaxed);
            return;
        }
        let mut skipped_frames: u64 = 0;

        // Account for the initial packet already decoded during `from_media_source`
        if self.sample_idx < self.samples.len() {
            let ch = self.channels.max(1) as u64;
            let sr = self.sample_rate.max(8_000) as u64;
            let pkt_frames = ((self.samples.len() - self.sample_idx) as u64) / ch;
            let pkt_ms = (pkt_frames * 1000) / sr;
            if pkt_ms >= delta_ms {
                self.base_offset_ms
                    .store(segment_start_ms, Ordering::Relaxed);
                self.position_ms.store(segment_start_ms, Ordering::Relaxed);
                return;
            }
            skipped_frames = skipped_frames.saturating_add(pkt_frames);
            self.samples.clear();
            self.sample_idx = 0;
        }

        loop {
            if self.cancel_flag.load(Ordering::Relaxed) {
                return;
            }
            let sr = self.sample_rate.max(8_000) as u64;
            let skipped_ms = (skipped_frames * 1000) / sr;
            if skipped_ms >= delta_ms {
                let final_ms = segment_start_ms.saturating_add(skipped_ms);
                self.base_offset_ms.store(final_ms, Ordering::Relaxed);
                self.position_ms.store(final_ms, Ordering::Relaxed);
                return;
            }
            if !self.decode_next_packet() {
                return;
            }
            let ch = self.channels.max(1) as u64;
            let sr = self.sample_rate.max(8_000) as u64;
            let pkt_frames = (self.samples.len() as u64) / ch;
            let after_pkt_ms = (skipped_frames.saturating_add(pkt_frames) * 1000) / sr;
            if after_pkt_ms >= delta_ms {
                // Keep this packet so playback starts at its exact timestamp
                let final_ms = segment_start_ms.saturating_add((skipped_frames * 1000) / sr);
                self.base_offset_ms.store(final_ms, Ordering::Relaxed);
                self.position_ms.store(final_ms, Ordering::Relaxed);
                return;
            }
            skipped_frames = skipped_frames.saturating_add(pkt_frames);
            self.samples.clear();
            self.sample_idx = 0;
        }
    }

    fn decode_next_packet(&mut self) -> bool {
        loop {
            if self.cancel_flag.load(Ordering::Relaxed) {
                return false;
            }

            let packet = match self.format.next_packet() {
                Ok(pkt) => pkt,
                Err(SymphoniaError::ResetRequired) => {
                    self.decoder.reset();
                    continue;
                }
                Err(SymphoniaError::IoError(err))
                    if err.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    self.mark_finished();
                    return false;
                }
                Err(err) => {
                    warn!("Audio stream packet read error: {err}");
                    self.mark_finished();
                    return false;
                }
            };

            if packet.track_id() != self.track_id {
                continue;
            }

            match self.decoder.decode(&packet) {
                Ok(audio_buf) => {
                    let spec = *audio_buf.spec();
                    let frames = audio_buf.frames();
                    if frames == 0 {
                        continue;
                    }
                    self.channels = spec.channels.count() as u16;
                    self.sample_rate = spec.rate;

                    let needed_frames = audio_buf.capacity() as u64;
                    let needs_realloc = match &self.sample_buf {
                        Some((prev_spec, prev_buf)) => {
                            *prev_spec != spec
                                || prev_buf.capacity()
                                    < (needed_frames as usize * spec.channels.count())
                        }
                        None => true,
                    };
                    if needs_realloc {
                        self.sample_buf =
                            Some((spec, SampleBuffer::<f32>::new(needed_frames, spec)));
                    }

                    if let Some((_, sample_buf)) = self.sample_buf.as_mut() {
                        sample_buf.copy_interleaved_ref(audio_buf);
                        self.samples.clear();
                        self.samples.extend_from_slice(sample_buf.samples());
                        self.sample_idx = 0;
                        return !self.samples.is_empty();
                    }
                }
                Err(SymphoniaError::DecodeError(_)) => {
                    // Corrupt frame at HLS segment splice boundary: skip cleanly without interrupting playback!
                    continue;
                }
                Err(SymphoniaError::ResetRequired) => {
                    self.decoder.reset();
                    continue;
                }
                Err(err) => {
                    warn!("Audio stream decode error: {err}");
                    self.mark_finished();
                    return false;
                }
            }
        }
    }

    pub(crate) fn attach_telemetry(
        &mut self,
        position: Arc<AtomicU64>,
        finished: Arc<AtomicBool>,
        notify: Arc<Notify>,
    ) {
        self.position_ms = position;
        self.finished_flag = finished;
        self.finished_notify = notify;
    }

    fn mark_finished(&self) {
        if self.emit_telemetry {
            self.finished_flag.store(true, Ordering::Relaxed);
            self.finished_notify.notify_one();
        }
    }

    /// Wraps this decoder in a decoupled background producer thread with a ~3.0s PCM buffer
    /// (~1 MB RAM) and elevated Windows thread priority so the real-time WASAPI audio callback
    /// NEVER blocks or stutters during Alt+Tab focus switches or heavy game loading.
    pub fn into_buffered(
        mut self,
        shared_eq: Arc<SharedEqParams>,
        bass_level: Arc<AtomicU32>,
        is_fading_out: Arc<AtomicBool>,
    ) -> BufferedPcmSource {
        const CHUNK_SAMPLES: usize = 4096;
        const BUFFER_CHUNKS: usize = 64; // ~3.0s stereo 44.1kHz PCM in RAM (~1 MB)

        let channels = self.channels.max(1);
        let sample_rate = self.sample_rate.max(8_000);
        let base_offset_ms = self.base_offset_ms.clone();
        let position_ms = self.position_ms.clone();
        let cancel_flag = self.cancel_flag.clone();
        let finished_flag = self.finished_flag.clone();
        let finished_notify = self.finished_notify.clone();

        // Telemetry & EOF notification are owned by the WASAPI playback consumer side
        // so `position_ms` and track-end reflect what actually came out of the speakers.
        self.emit_telemetry = false;

        let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<f32>>(BUFFER_CHUNKS);
        let dec_cancel = cancel_flag.clone();

        let _ = std::thread::Builder::new()
            .name("scpulse-dec".to_string())
            .spawn(move || {
                #[cfg(windows)]
                {
                    extern "system" {
                        fn GetCurrentThread() -> isize;
                        fn SetThreadPriority(h_thread: isize, priority: i32) -> i32;
                    }
                    // SAFETY: `GetCurrentThread()` returns a valid pseudo-handle for this OS thread,
                    // and `SetThreadPriority(..., 1)` (THREAD_PRIORITY_ABOVE_NORMAL) is a safe Win32 call.
                    unsafe {
                        let _ = SetThreadPriority(GetCurrentThread(), 1);
                    }
                }
                let mut chunk = Vec::with_capacity(CHUNK_SAMPLES);
                loop {
                    if dec_cancel.load(Ordering::Relaxed) {
                        break;
                    }
                    match self.next() {
                        Some(s) => {
                            chunk.push(s);
                            if chunk.len() >= CHUNK_SAMPLES {
                                let ready = std::mem::replace(
                                    &mut chunk,
                                    Vec::with_capacity(CHUNK_SAMPLES),
                                );
                                if tx.send(ready).is_err() {
                                    break;
                                }
                            }
                        }
                        None => {
                            if !chunk.is_empty() && !dec_cancel.load(Ordering::Relaxed) {
                                let _ = tx.send(chunk);
                            }
                            break;
                        }
                    }
                }
            });

        let eq_bank = EqFilterBank::new(sample_rate);
        // 2-pole ~135 Hz low-pass coefficient for real-time kick / sub-bass envelope tracking
        let bass_alpha =
            (2.0 * std::f32::consts::PI * 135.0 / (sample_rate as f32)).clamp(0.002, 0.25);
        BufferedPcmSource {
            rx,
            chunk: Vec::new(),
            idx: 0,
            channels,
            sample_rate,
            emitted_frames: 0,
            base_offset_ms,
            position_ms,
            cancel_flag,
            finished_flag,
            finished_notify,
            finished_sent: false,
            thread_boosted: false,
            shared_eq,
            eq_bank,
            bass_level,
            is_fading_out,
            bass_alpha,
            bass_lp1: 0.0,
            bass_lp2: 0.0,
            bass_peak: 0.0,
        }
    }
}

/// Real-time-safe `rodio::Source` that reads pre-decoded PCM chunks from memory without
/// ever touching network, disk, or codec decoding on the WASAPI audio thread.
pub struct BufferedPcmSource {
    rx: std::sync::mpsc::Receiver<Vec<f32>>,
    chunk: Vec<f32>,
    idx: usize,
    channels: u16,
    sample_rate: u32,
    emitted_frames: u64,
    base_offset_ms: Arc<AtomicU64>,
    position_ms: Arc<AtomicU64>,
    cancel_flag: Arc<AtomicBool>,
    finished_flag: Arc<AtomicBool>,
    finished_notify: Arc<Notify>,
    finished_sent: bool,
    thread_boosted: bool,
    shared_eq: Arc<SharedEqParams>,
    eq_bank: EqFilterBank,
    bass_level: Arc<AtomicU32>,
    is_fading_out: Arc<AtomicBool>,
    bass_alpha: f32,
    bass_lp1: f32,
    bass_lp2: f32,
    bass_peak: f32,
}

impl Drop for BufferedPcmSource {
    fn drop(&mut self) {
        self.cancel_flag.store(true, Ordering::Relaxed);
        if !self.is_fading_out.load(Ordering::Relaxed) {
            self.bass_level.store(0, Ordering::Relaxed);
        }
    }
}

impl Iterator for BufferedPcmSource {
    type Item = f32;

    #[inline]
    fn next(&mut self) -> Option<f32> {
        if !self.thread_boosted {
            self.thread_boosted = true;
            #[cfg(windows)]
            {
                extern "system" {
                    fn GetCurrentThread() -> isize;
                    fn SetThreadPriority(h_thread: isize, priority: i32) -> i32;
                }
                // SAFETY: `GetCurrentThread()` returns a valid pseudo-handle for this WASAPI thread,
                // and `SetThreadPriority(..., 2)` (THREAD_PRIORITY_HIGHEST) is a safe Win32 call.
                unsafe {
                    let _ = SetThreadPriority(GetCurrentThread(), 2);
                }
            }
        }
        if self.cancel_flag.load(Ordering::Relaxed) {
            return None;
        }
        while self.idx >= self.chunk.len() {
            match self.rx.recv() {
                Ok(next_chunk) => {
                    self.chunk = next_chunk;
                    self.idx = 0;
                }
                Err(_) => {
                    if !self.finished_sent
                        && !self.cancel_flag.load(Ordering::Relaxed)
                        && !self.is_fading_out.load(Ordering::Relaxed)
                    {
                        self.finished_sent = true;
                        self.finished_flag.store(true, Ordering::Relaxed);
                        self.finished_notify.notify_one();
                    }
                    return None;
                }
            }
        }

        let ch = if self.channels > 1 {
            self.idx % (self.channels as usize)
        } else {
            0
        };
        if (self.idx & 0xFF) == 0 {
            self.eq_bank.sync_if_needed(&self.shared_eq);
        }
        let sample = self.eq_bank.process_sample(self.chunk[self.idx], ch);
        if ch == 0 {
            self.bass_lp1 += self.bass_alpha * (sample - self.bass_lp1);
            self.bass_lp2 += self.bass_alpha * (self.bass_lp1 - self.bass_lp2);
            self.bass_peak = self.bass_peak.max(self.bass_lp2.abs());
        }
        self.idx += 1;

        if self.channels > 0 && self.idx.is_multiple_of(self.channels as usize) {
            self.emitted_frames += 1;
            let fading_out = self.is_fading_out.load(Ordering::Relaxed);
            if !fading_out && (self.emitted_frames & 0xFF) == 0 {
                let norm = ((self.bass_peak * 2.5).clamp(0.0, 1.0) * 1000.0) as u32;
                self.bass_level.store(norm, Ordering::Relaxed);
                self.bass_peak = 0.0;
            }
            if !fading_out && (self.emitted_frames & 0x3FF) == 0 && self.sample_rate > 0 {
                let played_ms = (self.emitted_frames * 1000) / (self.sample_rate as u64);
                let base_ms = self.base_offset_ms.load(Ordering::Relaxed);
                self.position_ms
                    .store(base_ms.saturating_add(played_ms), Ordering::Relaxed);
            }
        }

        Some(sample)
    }
}

impl Source for BufferedPcmSource {
    fn current_frame_len(&self) -> Option<usize> {
        // Constant sample_rate and channels for the entire stream: returning `None` prevents
        // rodio's `UniformSourceIterator` from resetting its resampler state at every 4096-sample
        // chunk boundary (which otherwise causes periodic 21 Hz crackling/aliasing on 44.1->48 kHz).
        None
    }

    fn channels(&self) -> u16 {
        self.channels
    }

    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

impl Iterator for SymphoniaStreamSource {
    type Item = f32;

    #[inline]
    fn next(&mut self) -> Option<f32> {
        if self.cancel_flag.load(Ordering::Relaxed) {
            return None;
        }
        if self.sample_idx >= self.samples.len() && !self.decode_next_packet() {
            return None;
        }

        let sample = self.samples[self.sample_idx];
        self.sample_idx += 1;

        if self.emit_telemetry
            && self.channels > 0
            && self.sample_idx.is_multiple_of(self.channels as usize)
        {
            self.emitted_frames += 1;
            // Update atomic millisecond counter every ~1024 frames (~23ms) to avoid atomic cache contention
            if (self.emitted_frames & 0x3FF) == 0 && self.sample_rate > 0 {
                let decoded_ms = (self.emitted_frames * 1000) / (self.sample_rate as u64);
                let base_ms = self.base_offset_ms.load(Ordering::Relaxed);
                self.position_ms
                    .store(base_ms.saturating_add(decoded_ms), Ordering::Relaxed);
            }
        }

        Some(sample)
    }
}

impl Source for SymphoniaStreamSource {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> u16 {
        self.channels.max(1)
    }

    fn sample_rate(&self) -> u32 {
        self.sample_rate.max(8000)
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}
