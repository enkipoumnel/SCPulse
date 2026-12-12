use rodio::Source;
use std::io::Read;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{Decoder, DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::{FormatOptions, FormatReader};
use symphonia::core::io::{MediaSourceStream, ReadOnlySource};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use thiserror::Error;
use tracing::debug;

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
    samples: Vec<f32>,
    sample_idx: usize,
    emitted_frames: u64,
    base_offset_ms: Arc<AtomicU64>,
    position_ms: Arc<AtomicU64>,
    cancel_flag: Arc<AtomicBool>,
    finished_flag: Arc<AtomicBool>,
}

impl SymphoniaStreamSource {
    pub fn try_new<R>(
        reader: R,
        mime_type: &str,
        base_offset_ms: Arc<AtomicU64>,
        position_ms: Arc<AtomicU64>,
        cancel_flag: Arc<AtomicBool>,
        finished_flag: Arc<AtomicBool>,
    ) -> Result<Self, DecodeInitError>
    where
        R: Read + Send + Sync + 'static,
    {
        let ro_source = ReadOnlySource::new(reader);
        let mss = MediaSourceStream::new(Box::new(ro_source), Default::default());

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

        let format = probed.format;
        let track = format
            .tracks()
            .iter()
            .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
            .ok_or(DecodeInitError::NoAudioTrack)?;

        let track_id = track.id;
        let codec_params = track.codec_params.clone();
        let mut channels = codec_params
            .channels
            .map(|c| c.count() as u16)
            .unwrap_or(2);
        let mut sample_rate = codec_params.sample_rate.unwrap_or(44_100);

        let decoder = symphonia::default::get_codecs()
            .make(&codec_params, &DecoderOptions::default())
            .map_err(|e| DecodeInitError::CodecInit(e.to_string()))?;

        let mut src = Self {
            format,
            decoder,
            track_id,
            channels,
            sample_rate,
            samples: Vec::with_capacity(4096),
            sample_idx: 0,
            emitted_frames: 0,
            base_offset_ms,
            position_ms,
            cancel_flag,
            finished_flag,
        };

        // Decode first packet immediately to lock in accurate sample_rate & channel count before WASAPI sink attaches
        if src.decode_next_packet() {
            channels = src.channels;
            sample_rate = src.sample_rate;
        }
        debug!("Initialized Symphonia stream decoder: {sample_rate} Hz, {channels} ch");
        Ok(src)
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
                    self.finished_flag.store(true, Ordering::Relaxed);
                    return false;
                }
                Err(_) => {
                    self.finished_flag.store(true, Ordering::Relaxed);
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

                    let mut sample_buf = SampleBuffer::<f32>::new(audio_buf.capacity() as u64, spec);
                    sample_buf.copy_interleaved_ref(audio_buf);

                    self.samples.clear();
                    self.samples.extend_from_slice(sample_buf.samples());
                    self.sample_idx = 0;
                    return !self.samples.is_empty();
                }
                Err(SymphoniaError::DecodeError(_)) => {
                    // Corrupt frame at HLS segment splice boundary: skip cleanly without interrupting playback!
                    continue;
                }
                Err(SymphoniaError::ResetRequired) => {
                    self.decoder.reset();
                    continue;
                }
                Err(_) => {
                    self.finished_flag.store(true, Ordering::Relaxed);
                    return false;
                }
            }
        }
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

        if self.channels > 0 && (self.sample_idx % (self.channels as usize) == 0) {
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
        let remaining = self.samples.len().saturating_sub(self.sample_idx);
        if remaining > 0 {
            Some(remaining)
        } else {
            None
        }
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
