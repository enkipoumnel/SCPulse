use crate::decoder::{DecodeInitError, SymphoniaStreamSource};
use crate::hls::spawn_ram_stream_reader;
use rodio::{OutputStream, Sink};
use scpulse_core::StreamProtocol;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread;
use thiserror::Error;
use tokio::sync::mpsc;
use tracing::{error, info};

#[derive(Debug, Error)]
pub enum AudioError {
    #[error("Failed to open Windows WASAPI default output device: {0}")]
    DeviceError(String),
    #[error("Audio decoder error: {0}")]
    Decode(#[from] DecodeInitError),
    #[error("Audio engine worker thread disconnected")]
    WorkerDisconnected,
}

enum WorkerMsg {
    PlayStream {
        stream_url: String,
        protocol: StreamProtocol,
        mime_type: String,
        start_ms: u64,
    },
    Seek(u64),
    Pause,
    Resume,
    Stop,
    SetVolume(f32),
    Shutdown,
}

/// Shared lock-free telemetry atomics readable by UI / SMTC at zero synchronization cost.
#[derive(Clone)]
pub struct AudioTelemetry {
    pub position_ms: Arc<AtomicU64>,
    pub buffered_ms: Arc<AtomicU64>,
    pub track_finished: Arc<AtomicBool>,
}

/// Dedicated Windows WASAPI audio playback handle (`OutputStream` lives exclusively on its own OS thread).
#[derive(Clone)]
pub struct AudioEngine {
    tx: mpsc::UnboundedSender<WorkerMsg>,
    telemetry: AudioTelemetry,
}

impl AudioEngine {
    pub fn spawn(
        rt_handle: tokio::runtime::Handle,
        http: reqwest::Client,
        initial_volume: f32,
    ) -> Result<Self, AudioError> {
        let (tx, mut rx) = mpsc::unbounded_channel::<WorkerMsg>();
        let position_ms = Arc::new(AtomicU64::new(0));
        let buffered_ms = Arc::new(AtomicU64::new(0));
        let track_finished = Arc::new(AtomicBool::new(false));

        let telemetry = AudioTelemetry {
            position_ms: position_ms.clone(),
            buffered_ms: buffered_ms.clone(),
            track_finished: track_finished.clone(),
        };

        let (init_tx, init_rx) = std::sync::mpsc::sync_channel::<Result<(), String>>(1);

        thread::Builder::new()
            .name("scpulse-wasapi".into())
            .spawn(move || {
                let (_stream, stream_handle) = match OutputStream::try_default() {
                    Ok(pair) => {
                        let _ = init_tx.send(Ok(()));
                        pair
                    }
                    Err(err) => {
                        let _ = init_tx.send(Err(err.to_string()));
                        return;
                    }
                };

                info!("WASAPI Shared Mode audio thread initialized");

                let mut active_sink: Option<Sink> = None;
                let mut active_cancel: Option<Arc<AtomicBool>> = None;
                let mut current_stream: Option<(String, StreamProtocol, String)> = None;
                let mut current_linear_vol = initial_volume.clamp(0.0, 1.0);

                while let Some(msg) = rx.blocking_recv() {
                    match msg {
                        WorkerMsg::PlayStream {
                            stream_url,
                            protocol,
                            mime_type,
                            start_ms,
                        } => {
                            current_stream = Some((stream_url.clone(), protocol.clone(), mime_type.clone()));
                            if let Some(prev_cancel) = active_cancel.take() {
                                prev_cancel.store(true, Ordering::Relaxed);
                            }
                            if let Some(prev_sink) = active_sink.take() {
                                prev_sink.stop();
                            }

                            position_ms.store(start_ms, Ordering::Relaxed);
                            buffered_ms.store(start_ms, Ordering::Relaxed);
                            track_finished.store(false, Ordering::Relaxed);

                            let cancel_flag = Arc::new(AtomicBool::new(false));
                            let base_offset_ms = Arc::new(AtomicU64::new(start_ms));
                            let reader = spawn_ram_stream_reader(
                                &rt_handle,
                                http.clone(),
                                stream_url,
                                protocol,
                                start_ms,
                                cancel_flag.clone(),
                                buffered_ms.clone(),
                                base_offset_ms.clone(),
                            );

                            match SymphoniaStreamSource::try_new(
                                reader,
                                &mime_type,
                                base_offset_ms,
                                position_ms.clone(),
                                cancel_flag.clone(),
                                track_finished.clone(),
                            ) {
                                Ok(source) => match Sink::try_new(&stream_handle) {
                                    Ok(sink) => {
                                        sink.set_volume(perceptual_volume(current_linear_vol));
                                        sink.append(source);
                                        sink.play();
                                        active_sink = Some(sink);
                                        active_cancel = Some(cancel_flag);
                                    }
                                    Err(err) => {
                                        error!("Failed to create WASAPI audio sink: {err}");
                                    }
                                },
                                Err(err) => {
                                    error!("Stream decode initialization failed: {err}");
                                    cancel_flag.store(true, Ordering::Relaxed);
                                }
                            }
                        }
                        WorkerMsg::Seek(target_ms) => {
                            if let Some((stream_url, protocol, mime_type)) = current_stream.clone() {
                                let was_paused = active_sink.as_ref().is_some_and(|s| s.is_paused());
                                if let Some(prev_cancel) = active_cancel.take() {
                                    prev_cancel.store(true, Ordering::Relaxed);
                                }
                                if let Some(prev_sink) = active_sink.take() {
                                    prev_sink.stop();
                                }

                                position_ms.store(target_ms, Ordering::Relaxed);
                                buffered_ms.store(target_ms, Ordering::Relaxed);
                                track_finished.store(false, Ordering::Relaxed);

                                let cancel_flag = Arc::new(AtomicBool::new(false));
                                let base_offset_ms = Arc::new(AtomicU64::new(target_ms));
                                let reader = spawn_ram_stream_reader(
                                    &rt_handle,
                                    http.clone(),
                                    stream_url,
                                    protocol,
                                    target_ms,
                                    cancel_flag.clone(),
                                    buffered_ms.clone(),
                                    base_offset_ms.clone(),
                                );

                                match SymphoniaStreamSource::try_new(
                                    reader,
                                    &mime_type,
                                    base_offset_ms,
                                    position_ms.clone(),
                                    cancel_flag.clone(),
                                    track_finished.clone(),
                                ) {
                                    Ok(source) => {
                                        if let Ok(sink) = Sink::try_new(&stream_handle) {
                                            sink.set_volume(perceptual_volume(current_linear_vol));
                                            sink.append(source);
                                            if was_paused {
                                                sink.pause();
                                            } else {
                                                sink.play();
                                            }
                                            active_sink = Some(sink);
                                            active_cancel = Some(cancel_flag);
                                        }
                                    }
                                    Err(err) => {
                                        error!("Seek decode error: {err}");
                                        cancel_flag.store(true, Ordering::Relaxed);
                                    }
                                }
                            }
                        }
                        WorkerMsg::Pause => {
                            if let Some(sink) = &active_sink {
                                sink.pause();
                            }
                        }
                        WorkerMsg::Resume => {
                            if let Some(sink) = &active_sink {
                                sink.play();
                            }
                        }
                        WorkerMsg::Stop => {
                            if let Some(prev_cancel) = active_cancel.take() {
                                prev_cancel.store(true, Ordering::Relaxed);
                            }
                            if let Some(prev_sink) = active_sink.take() {
                                prev_sink.stop();
                            }
                            position_ms.store(0, Ordering::Relaxed);
                            buffered_ms.store(0, Ordering::Relaxed);
                            track_finished.store(false, Ordering::Relaxed);
                        }
                        WorkerMsg::SetVolume(vol) => {
                            current_linear_vol = vol.clamp(0.0, 1.0);
                            if let Some(sink) = &active_sink {
                                sink.set_volume(perceptual_volume(current_linear_vol));
                            }
                        }
                        WorkerMsg::Shutdown => {
                            if let Some(prev_cancel) = active_cancel.take() {
                                prev_cancel.store(true, Ordering::Relaxed);
                            }
                            if let Some(prev_sink) = active_sink.take() {
                                prev_sink.stop();
                            }
                            break;
                        }
                    }
                }
            })
            .map_err(|e| AudioError::DeviceError(e.to_string()))?;

        match init_rx.recv() {
            Ok(Ok(())) => Ok(Self { tx, telemetry }),
            Ok(Err(err)) => Err(AudioError::DeviceError(err)),
            Err(err) => Err(AudioError::DeviceError(err.to_string())),
        }
    }

    pub fn telemetry(&self) -> &AudioTelemetry {
        &self.telemetry
    }

    pub fn play_stream(
        &self,
        stream_url: String,
        protocol: StreamProtocol,
        mime_type: String,
    ) -> Result<(), AudioError> {
        self.tx
            .send(WorkerMsg::PlayStream {
                stream_url,
                protocol,
                mime_type,
                start_ms: 0,
            })
            .map_err(|_| AudioError::WorkerDisconnected)
    }

    pub fn seek(&self, target_ms: u64) {
        let _ = self.tx.send(WorkerMsg::Seek(target_ms));
    }

    pub fn pause(&self) {
        let _ = self.tx.send(WorkerMsg::Pause);
    }

    pub fn resume(&self) {
        let _ = self.tx.send(WorkerMsg::Resume);
    }

    pub fn stop(&self) {
        let _ = self.tx.send(WorkerMsg::Stop);
    }

    pub fn set_volume(&self, linear_vol: f32) {
        let _ = self.tx.send(WorkerMsg::SetVolume(linear_vol));
    }

    pub fn shutdown(&self) {
        let _ = self.tx.send(WorkerMsg::Shutdown);
    }
}

/// Maps UI slider [0.0..=1.0] to a quadratic perceptual loudness curve for fine low-volume control in games.
#[inline]
pub fn perceptual_volume(linear: f32) -> f32 {
    let clamped = linear.clamp(0.0, 1.0);
    clamped * clamped
}
