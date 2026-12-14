use crate::cache::AudioDiskCache;
use crate::decoder::SymphoniaStreamSource;
use crate::eq::SharedEqParams;
use crate::hls::{spawn_ram_stream_reader, CacheRecordTarget, RamStreamRequest};
use rodio::cpal::traits::{DeviceTrait, HostTrait};
use rodio::{OutputStream, OutputStreamHandle, Sink};
use scpulse_core::{EqSettings, StreamProtocol};
use std::fs::File;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread;
use thiserror::Error;
use tokio::sync::{mpsc, Notify};
use tracing::{error, info, warn};

#[derive(Debug, Error)]
pub enum AudioError {
    #[error("Failed to open default audio output device: {0}")]
    DeviceError(String),
    #[error("Audio engine worker thread disconnected")]
    WorkerDisconnected,
}

enum WorkerMsg {
    PlayStream {
        track_id: u64,
        stream_url: String,
        protocol: StreamProtocol,
        mime_type: String,
        start_ms: u64,
        record_to_cache: bool,
    },
    PlayLocalFile {
        path: PathBuf,
        mime_type: String,
    },
    Seek(u64),
    SetOutputDevice(Option<String>),
    Pause,
    Resume,
    Stop,
    SetVolume(f32),
    Shutdown,
}

/// Enumerates all available Windows WASAPI audio output devices (headphones, speakers, OBS virtual cables).
pub fn list_output_devices() -> Vec<String> {
    let host = rodio::cpal::default_host();
    let Ok(devices) = host.output_devices() else {
        return Vec::new();
    };
    devices.filter_map(|d| d.name().ok()).collect()
}

fn default_output_device_name() -> Option<String> {
    rodio::cpal::default_host()
        .default_output_device()
        .and_then(|d| d.name().ok())
}

fn open_output_stream(
    preferred_name: Option<&str>,
) -> Result<(OutputStream, OutputStreamHandle), String> {
    if let Some(target_name) = preferred_name.filter(|s| !s.trim().is_empty()) {
        let host = rodio::cpal::default_host();
        if let Ok(devices) = host.output_devices() {
            for dev in devices {
                if dev.name().ok().as_deref() == Some(target_name) {
                    match OutputStream::try_from_device(&dev) {
                        Ok(pair) => {
                            info!("Opened selected WASAPI output device: {target_name}");
                            return Ok(pair);
                        }
                        Err(err) => {
                            warn!("Could not open device '{target_name}' ({err}); falling back to default");
                        }
                    }
                }
            }
        }
    }
    OutputStream::try_default().map_err(|e| e.to_string())
}

/// Shared lock-free telemetry atomics readable by UI / SMTC at zero synchronization cost.
#[derive(Clone)]
pub struct AudioTelemetry {
    pub position_ms: Arc<AtomicU64>,
    pub track_finished: Arc<AtomicBool>,
    pub track_finished_notify: Arc<Notify>,
    /// Live sub-bass / kick envelope (`0..=1000`, representing `0.0..=1.0`) updated every ~6 ms.
    pub bass_level: Arc<AtomicU32>,
}

/// Dedicated Windows WASAPI audio playback handle (`OutputStream` lives exclusively on its own OS thread).
#[derive(Clone)]
pub struct AudioEngine {
    tx: mpsc::UnboundedSender<WorkerMsg>,
    telemetry: AudioTelemetry,
    shared_eq: Arc<SharedEqParams>,
}

impl AudioEngine {
    pub fn spawn(
        rt_handle: tokio::runtime::Handle,
        http: reqwest::Client,
        initial_volume: f32,
        preferred_device: Option<String>,
        disk_cache: AudioDiskCache,
        initial_eq: EqSettings,
    ) -> Result<Self, AudioError> {
        let (tx, mut rx) = mpsc::unbounded_channel::<WorkerMsg>();
        let position_ms = Arc::new(AtomicU64::new(0));
        let track_finished = Arc::new(AtomicBool::new(false));
        let track_finished_notify = Arc::new(Notify::new());
        let bass_level = Arc::new(AtomicU32::new(0));
        let shared_eq = Arc::new(SharedEqParams::from_settings(&initial_eq));
        let worker_eq = shared_eq.clone();

        let telemetry = AudioTelemetry {
            position_ms: position_ms.clone(),
            track_finished: track_finished.clone(),
            track_finished_notify: track_finished_notify.clone(),
            bass_level: bass_level.clone(),
        };

        let (init_tx, init_rx) = std::sync::mpsc::sync_channel::<Result<(), String>>(1);

        thread::Builder::new()
            .name("scpulse-wasapi".into())
            .spawn(move || {
                struct WorkerState {
                    _stream: OutputStream,
                    stream_handle: OutputStreamHandle,
                    preferred_device: Option<String>,
                    opened_device_name: Option<String>,
                    active_sink: Option<Sink>,
                    active_cancel: Option<Arc<AtomicBool>>,
                    current_stream: Option<(String, StreamProtocol, String)>,
                    current_local_file: Option<(PathBuf, String)>,
                    current_linear_vol: f32,
                    shared_eq: Arc<SharedEqParams>,
                    bass_level: Arc<AtomicU32>,
                }

                impl WorkerState {
                    fn ensure_output_device_fresh(&mut self) {
                        // When using System Default (`preferred_device == None`), automatically
                        // reopen WASAPI OutputStream if Windows switched default headphones/speakers
                        // (otherwise rodio's old OutputStream silently stops pulling samples -> 00:00 loop!).
                        if self.preferred_device.is_none() {
                            let cur_default = default_output_device_name();
                            if cur_default.is_some() && cur_default != self.opened_device_name {
                                if let Ok((new_stream, new_handle)) = open_output_stream(None) {
                                    info!(
                                        "Default audio output changed ({:?} -> {:?}); reopened audio stream",
                                        self.opened_device_name, cur_default
                                    );
                                    self._stream = new_stream;
                                    self.stream_handle = new_handle;
                                    self.opened_device_name = cur_default;
                                }
                            }
                        }
                    }

                    fn stop_active(&mut self) {
                        if let Some(prev_cancel) = self.active_cancel.take() {
                            prev_cancel.store(true, Ordering::Relaxed);
                        }
                        if let Some(prev_sink) = self.active_sink.take() {
                            prev_sink.stop();
                        }
                        self.bass_level.store(0, Ordering::Relaxed);
                    }

                    fn attach_sink(
                        &mut self,
                        source: SymphoniaStreamSource,
                        cancel_flag: Arc<AtomicBool>,
                        start_paused: bool,
                    ) {
                        self.ensure_output_device_fresh();
                        let sink_res = Sink::try_new(&self.stream_handle).or_else(|first_err| {
                            warn!("WASAPI sink creation failed ({first_err}); reopening output stream");
                            if let Ok((new_stream, new_handle)) =
                                open_output_stream(self.preferred_device.as_deref())
                            {
                                self._stream = new_stream;
                                self.stream_handle = new_handle;
                                self.opened_device_name = self
                                    .preferred_device
                                    .clone()
                                    .or_else(default_output_device_name);
                                Sink::try_new(&self.stream_handle)
                            } else {
                                Err(first_err)
                            }
                        });
                        match sink_res {
                            Ok(sink) => {
                                sink.set_volume(perceptual_volume(self.current_linear_vol));
                                sink.append(
                                    source.into_buffered(
                                        self.shared_eq.clone(),
                                        self.bass_level.clone(),
                                    ),
                                );
                                if start_paused {
                                    sink.pause();
                                } else {
                                    sink.play();
                                }
                                self.active_sink = Some(sink);
                                self.active_cancel = Some(cancel_flag);
                            }
                            Err(err) => {
                                error!("Failed to create audio sink: {err}");
                                cancel_flag.store(true, Ordering::Relaxed);
                            }
                        }
                    }
                }

                let initial_opened_name = preferred_device
                    .clone()
                    .or_else(default_output_device_name);
                let (stream, stream_handle) = match open_output_stream(preferred_device.as_deref())
                {
                    Ok(pair) => {
                        let _ = init_tx.send(Ok(()));
                        pair
                    }
                    Err(err) => {
                        let _ = init_tx.send(Err(err));
                        return;
                    }
                };

                info!("WASAPI Shared Mode audio thread initialized");

                let mut state = WorkerState {
                    _stream: stream,
                    stream_handle,
                    preferred_device,
                    opened_device_name: initial_opened_name,
                    active_sink: None,
                    active_cancel: None,
                    current_stream: None,
                    current_local_file: None,
                    current_linear_vol: initial_volume.clamp(0.0, 1.0),
                    shared_eq: worker_eq,
                    bass_level,
                };

                while let Some(msg) = rx.blocking_recv() {
                    match msg {
                        WorkerMsg::PlayStream {
                            track_id,
                            stream_url,
                            protocol,
                            mime_type,
                            start_ms,
                            record_to_cache,
                        } => {
                            state.current_local_file = None;
                            state.current_stream =
                                Some((stream_url.clone(), protocol.clone(), mime_type.clone()));
                            state.stop_active();

                            position_ms.store(start_ms, Ordering::Relaxed);
                            track_finished.store(false, Ordering::Relaxed);

                            let cancel_flag = Arc::new(AtomicBool::new(false));
                            let base_offset_ms = Arc::new(AtomicU64::new(start_ms));
                            let cache_target = if record_to_cache && start_ms == 0 {
                                let (tmp_path, final_path) =
                                    disk_cache.paths_for_recording(track_id, &mime_type);
                                Some(CacheRecordTarget {
                                    cache: disk_cache.clone(),
                                    tmp_path,
                                    final_path,
                                })
                            } else {
                                None
                            };

                            let reader = spawn_ram_stream_reader(
                                &rt_handle,
                                RamStreamRequest {
                                    http: http.clone(),
                                    stream_url,
                                    protocol,
                                    start_ms,
                                    cancel_flag: cancel_flag.clone(),
                                    actual_start_ms_out: base_offset_ms.clone(),
                                    cache_target,
                                },
                            );

                            match SymphoniaStreamSource::try_new(
                                reader,
                                &mime_type,
                                base_offset_ms,
                                position_ms.clone(),
                                cancel_flag.clone(),
                                track_finished.clone(),
                                track_finished_notify.clone(),
                            ) {
                                Ok(source) => state.attach_sink(source, cancel_flag, false),
                                Err(err) => {
                                    error!("Stream decode initialization failed: {err}");
                                    cancel_flag.store(true, Ordering::Relaxed);
                                    track_finished.store(true, Ordering::Relaxed);
                                    track_finished_notify.notify_one();
                                }
                            }
                        }
                        WorkerMsg::PlayLocalFile { path, mime_type } => {
                            state.current_stream = None;
                            state.current_local_file = Some((path.clone(), mime_type.clone()));
                            state.stop_active();

                            position_ms.store(0, Ordering::Relaxed);
                            track_finished.store(false, Ordering::Relaxed);

                            let cancel_flag = Arc::new(AtomicBool::new(false));
                            let base_offset_ms = Arc::new(AtomicU64::new(0));
                            match File::open(&path) {
                                Ok(file) => {
                                    match SymphoniaStreamSource::try_new_local_file(
                                        file,
                                        &mime_type,
                                        0,
                                        base_offset_ms,
                                        position_ms.clone(),
                                        cancel_flag.clone(),
                                        track_finished.clone(),
                                        track_finished_notify.clone(),
                                    ) {
                                        Ok(source) => state.attach_sink(source, cancel_flag, false),
                                        Err(err) => {
                                            error!(
                                                "Cached file decode failed ({}): {err}",
                                                path.display()
                                            );
                                            let _ = std::fs::remove_file(&path);
                                        }
                                    }
                                }
                                Err(err) => {
                                    error!("Failed to open cached track {}: {err}", path.display());
                                }
                            }
                        }
                        WorkerMsg::SetOutputDevice(device_name) => {
                            state.stop_active();
                            state.preferred_device = device_name.clone();
                            match open_output_stream(device_name.as_deref()) {
                                Ok((new_stream, new_handle)) => {
                                    state._stream = new_stream;
                                    state.stream_handle = new_handle;
                                    state.opened_device_name =
                                        device_name.clone().or_else(default_output_device_name);
                                    info!(
                                        "Switched WASAPI output device to: {}",
                                        device_name.as_deref().unwrap_or("Default System Device")
                                    );
                                }
                                Err(err) => {
                                    error!("Failed to switch WASAPI output device: {err}");
                                }
                            }
                        }
                        WorkerMsg::Seek(target_ms) => {
                            let was_paused =
                                state.active_sink.as_ref().is_some_and(|s| s.is_paused());
                            if let Some((path, mime_type)) = state.current_local_file.clone() {
                                state.stop_active();
                                position_ms.store(target_ms, Ordering::Relaxed);
                                track_finished.store(false, Ordering::Relaxed);

                                let cancel_flag = Arc::new(AtomicBool::new(false));
                                let base_offset_ms = Arc::new(AtomicU64::new(target_ms));
                                if let Ok(file) = File::open(&path) {
                                    match SymphoniaStreamSource::try_new_local_file(
                                        file,
                                        &mime_type,
                                        target_ms,
                                        base_offset_ms,
                                        position_ms.clone(),
                                        cancel_flag.clone(),
                                        track_finished.clone(),
                                        track_finished_notify.clone(),
                                    ) {
                                        Ok(source) => {
                                            state.attach_sink(source, cancel_flag, was_paused)
                                        }
                                        Err(err) => {
                                            error!("Local cache seek decode error: {err}");
                                            cancel_flag.store(true, Ordering::Relaxed);
                                        }
                                    }
                                }
                            } else if let Some((stream_url, protocol, mime_type)) =
                                state.current_stream.clone()
                            {
                                state.stop_active();
                                position_ms.store(target_ms, Ordering::Relaxed);
                                track_finished.store(false, Ordering::Relaxed);

                                let cancel_flag = Arc::new(AtomicBool::new(false));
                                let base_offset_ms = Arc::new(AtomicU64::new(target_ms));
                                let is_progressive =
                                    matches!(protocol, StreamProtocol::Progressive);
                                let reader = spawn_ram_stream_reader(
                                    &rt_handle,
                                    RamStreamRequest {
                                        http: http.clone(),
                                        stream_url,
                                        protocol,
                                        start_ms: target_ms,
                                        cancel_flag: cancel_flag.clone(),
                                        actual_start_ms_out: base_offset_ms.clone(),
                                        cache_target: None,
                                    },
                                );

                                match SymphoniaStreamSource::try_new(
                                    reader,
                                    &mime_type,
                                    base_offset_ms.clone(),
                                    position_ms.clone(),
                                    cancel_flag.clone(),
                                    track_finished.clone(),
                                    track_finished_notify.clone(),
                                ) {
                                    Ok(mut source) => {
                                        if is_progressive && target_ms > 0 {
                                            source.skip_initial_ms(target_ms);
                                        } else if !is_progressive && target_ms > 0 {
                                            // HLS jumped to the nearest segment boundary `seg_start_ms <= target_ms`;
                                            // discard the intra-segment remainder so playback & progress bar land
                                            // on the exact requested second without jumping backward!
                                            let seg_start_ms =
                                                base_offset_ms.load(Ordering::Relaxed);
                                            if target_ms > seg_start_ms {
                                                source.skip_delta_ms(
                                                    target_ms - seg_start_ms,
                                                    seg_start_ms,
                                                );
                                            }
                                        }
                                        state.attach_sink(source, cancel_flag, was_paused);
                                    }
                                    Err(err) => {
                                        error!("Seek decode error: {err}");
                                        cancel_flag.store(true, Ordering::Relaxed);
                                    }
                                }
                            }
                        }
                        WorkerMsg::Pause => {
                            if let Some(sink) = &state.active_sink {
                                sink.pause();
                            }
                        }
                        WorkerMsg::Resume => {
                            if let Some(sink) = &state.active_sink {
                                sink.play();
                            }
                        }
                        WorkerMsg::Stop => {
                            state.stop_active();
                            position_ms.store(0, Ordering::Relaxed);
                            track_finished.store(false, Ordering::Relaxed);
                        }
                        WorkerMsg::SetVolume(vol) => {
                            state.current_linear_vol = vol.clamp(0.0, 1.0);
                            if let Some(sink) = &state.active_sink {
                                sink.set_volume(perceptual_volume(state.current_linear_vol));
                            }
                        }
                        WorkerMsg::Shutdown => {
                            state.stop_active();
                            break;
                        }
                    }
                }
            })
            .map_err(|e| AudioError::DeviceError(e.to_string()))?;

        match init_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                tx,
                telemetry,
                shared_eq,
            }),
            Ok(Err(err)) => Err(AudioError::DeviceError(err)),
            Err(err) => Err(AudioError::DeviceError(err.to_string())),
        }
    }

    pub fn set_equalizer(&self, settings: &EqSettings) {
        self.shared_eq.update(settings);
    }

    pub fn telemetry(&self) -> &AudioTelemetry {
        &self.telemetry
    }

    pub fn play_stream(
        &self,
        track_id: u64,
        stream_url: String,
        protocol: StreamProtocol,
        mime_type: String,
        record_to_cache: bool,
    ) -> Result<(), AudioError> {
        self.tx
            .send(WorkerMsg::PlayStream {
                track_id,
                stream_url,
                protocol,
                mime_type,
                start_ms: 0,
                record_to_cache,
            })
            .map_err(|_| AudioError::WorkerDisconnected)
    }

    pub fn play_local_file(&self, path: PathBuf, mime_type: String) -> Result<(), AudioError> {
        self.tx
            .send(WorkerMsg::PlayLocalFile { path, mime_type })
            .map_err(|_| AudioError::WorkerDisconnected)
    }

    pub fn set_output_device(&self, device_name: Option<String>) {
        let _ = self.tx.send(WorkerMsg::SetOutputDevice(device_name));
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
