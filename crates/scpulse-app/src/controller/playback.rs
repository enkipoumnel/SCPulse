use scpulse_core::{CoreEvent, PlaybackStatus, RepeatMode, Track};
use std::collections::HashSet;
use std::sync::atomic::Ordering;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tracing::{error, info, warn};

use super::*;

impl CoreController {
    pub(super) async fn on_track_finished(&mut self) {
        if self.status != PlaybackStatus::Playing {
            return;
        }
        let finished = self
            .audio
            .as_ref()
            .is_some_and(|a| a.telemetry().track_finished.swap(false, Ordering::Relaxed));

        if finished {
            if self.repeat == RepeatMode::One {
                self.start_current_track().await;
            } else {
                self.advance_next(false).await;
            }
        }
    }

    pub(super) async fn advance_next(&mut self, manual_skip: bool) {
        self.advance_next_with_crossfade(manual_skip, 0).await;
    }

    pub(super) async fn advance_next_with_crossfade(
        &mut self,
        manual_skip: bool,
        crossfade_ms: u32,
    ) {
        if self.queue.is_empty() {
            return;
        }

        if self.shuffle && self.queue.len() > 1 {
            self.rng_seed = self
                .rng_seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1);
            let mut next_idx = (self.rng_seed as usize) % self.queue.len();
            if next_idx == self.queue_index {
                next_idx = (next_idx + 1) % self.queue.len();
            }
            self.queue_index = next_idx;
            self.start_current_track_with_crossfade(crossfade_ms).await;
            return;
        }

        if self.queue_index + 1 < self.queue.len() {
            self.queue_index += 1;
            self.start_current_track_with_crossfade(crossfade_ms).await;
            return;
        }

        if self.repeat == RepeatMode::All {
            self.queue_index = 0;
            self.start_current_track_with_crossfade(crossfade_ms).await;
            return;
        }

        // Queue reached the end: trigger endless SoundCloud Track Station radio if enabled!
        if self.config.autoplay_station {
            if let Some(last_track) = self.queue.last().cloned() {
                info!(
                    "Queue ended; fetching SoundCloud Track Station for '{}'...",
                    last_track.title
                );
                let existing_ids: HashSet<u64> = self.queue.iter().map(|t| t.id).collect();
                if let Ok(station_tracks) = self.sc.get_track_station(last_track.id, 15).await {
                    let fresh: Vec<Track> = station_tracks
                        .into_iter()
                        .filter(|t| !existing_ids.contains(&t.id))
                        .map(|mut t| {
                            if self.liked_ids.contains(&t.id) {
                                t.liked = true;
                            }
                            t
                        })
                        .collect();
                    if !fresh.is_empty() {
                        let next_idx = self.queue.len();
                        self.queue.extend(fresh);
                        self.emit_queue();
                        self.queue_index = next_idx;
                        self.start_current_track_with_crossfade(crossfade_ms).await;
                        return;
                    }
                }
            }
        }

        if !manual_skip {
            self.status = PlaybackStatus::Stopped;
            self.emit_snapshot();
        }
    }

    pub(super) async fn start_current_track(&mut self) {
        self.start_current_track_with_crossfade(0).await;
    }

    pub(super) async fn start_current_track_with_crossfade(&mut self, crossfade_ms: u32) {
        self.playback_gen = self.playback_gen.wrapping_add(1);
        let current_gen = self.playback_gen;
        let Some(track) = self.queue.get(self.queue_index).cloned() else {
            return;
        };

        if crossfade_ms == 0 {
            self.status = PlaybackStatus::Buffering;
            self.emit_snapshot();
        }

        // 1) Zero-Ping Offline Cache fast path: instant playback from disk with 0 network requests!
        if self.config.offline_cache_enabled {
            if let Some((cached_path, cached_mime)) = self.disk_cache.lookup(track.id) {
                info!("Playing '{}' from local zero-ping audio cache", track.title);
                if let Some(audio) = &self.audio {
                    if audio
                        .play_local_file(cached_path, cached_mime.to_string(), crossfade_ms)
                        .is_ok()
                    {
                        self.on_track_playback_started(&track);
                        return;
                    }
                }
            }
        }

        // 2) Live SoundCloud HLS stream path (simultaneously caches to disk if enabled)
        match self.sc.resolve_stream_url(&track).await {
            Ok(resolved) => {
                self.persist_client_id_if_changed().await;
                if let Some(audio) = &self.audio {
                    if let Err(err) = audio.play_stream(
                        track.id,
                        resolved.url,
                        resolved.protocol,
                        resolved.mime_type,
                        self.config.offline_cache_enabled,
                        crossfade_ms,
                    ) {
                        error!("Audio playback error: {err}");
                        let _ = self.event_tx.send(CoreEvent::Error(err.to_string()));
                        self.status = PlaybackStatus::Stopped;
                        self.emit_snapshot();
                        return;
                    }
                }
                self.on_track_playback_started(&track);
                let _ = self.event_tx.send(CoreEvent::AudioCacheSizeUpdated(
                    self.disk_cache.total_size_bytes(),
                ));
            }
            Err(err) => {
                let is_rate_limited =
                    matches!(err, scpulse_sc::ScError::ApiStatus { status: 429, .. });
                if is_rate_limited {
                    warn!("SoundCloud rate-limited stream request (HTTP 429); pausing auto-skip to avoid flood");
                    let _ = self.event_tx.send(CoreEvent::Error(
                        "SoundCloud returned HTTP 429 (rate limit). Wait a moment or press [n] to retry.".into(),
                    ));
                    self.status = PlaybackStatus::Stopped;
                    self.emit_snapshot();
                    return;
                }

                self.consecutive_errors = self.consecutive_errors.saturating_add(1);
                let is_network = matches!(err, scpulse_sc::ScError::Http(_));
                warn!(
                    "Could not resolve stream for '{}' ({err}); skip {}/5...",
                    track.title, self.consecutive_errors
                );
                let _ = self.event_tx.send(CoreEvent::Error(if is_network {
                    format!(
                        "Кратковременный обрыв сети при загрузке «{}» — пробуем продолжить…",
                        track.title
                    )
                } else {
                    err.to_string()
                }));
                if self.consecutive_errors < 5 && self.queue_index + 1 < self.queue.len() {
                    let bg_tx = self.bg_tx.clone();
                    let delay_ms = if is_network { 1200 } else { 400 };
                    tokio::spawn(async move {
                        tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                        let _ = bg_tx.send(BgResult::RetrySkipTrack {
                            generation: current_gen,
                        });
                    });
                } else {
                    self.consecutive_errors = 0;
                    self.status = PlaybackStatus::Stopped;
                    self.emit_snapshot();
                }
            }
        }
    }

    pub(super) fn on_track_playback_started(&mut self, track: &Track) {
        self.status = PlaybackStatus::Playing;
        self.consecutive_errors = 0;
        self.track_started_at = Instant::now();
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        let _ = self.db.record_history(track, now_ms);

        let _ = self
            .event_tx
            .send(CoreEvent::TrackStarted(Box::new(track.clone())));

        if self.config.osd_enabled {
            let _ = self.event_tx.send(CoreEvent::ShowOsdToast {
                title: track.title.clone(),
                subtitle: track.artist.clone(),
                liked: track.liked,
            });
        }

        self.emit_snapshot();
    }

    pub(super) fn apply_volume(&mut self, vol: f32) {
        let clamped = vol.clamp(0.0, 1.0);
        self.config.volume = clamped;
        if let Some(audio) = &self.audio {
            audio.set_volume(clamped);
        }
        let _ = self.db.save_config(&self.config);
        if self.config.osd_enabled {
            let pct = (clamped * 100.0).round() as u32;
            let subtitle = self
                .queue
                .get(self.queue_index)
                .map(|t| format!("{} — {}", t.artist, t.title))
                .unwrap_or_else(|| "SCPulse Audio".into());
            let liked = self.queue.get(self.queue_index).is_some_and(|t| t.liked);
            let _ = self.event_tx.send(CoreEvent::ShowOsdToast {
                title: format!("🔊 Volume: {pct}%"),
                subtitle,
                liked,
            });
        }
        self.emit_snapshot();
    }
}
