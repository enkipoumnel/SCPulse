use super::*;
use scpulse_audio::PreparedTrack;
use scpulse_sc::ScError;
use tokio::sync::oneshot;

pub(super) enum PreparationError {
    RateLimited,
    Unsupported(String),
    Other(String),
}
pub(super) type Prepared = Result<(Box<PreparedTrack>, Option<u64>), PreparationError>;
pub(super) struct Preload {
    index: usize,
    rx: oneshot::Receiver<Prepared>,
    received: Option<Prepared>,
}

impl Preload {
    // A failed probe must not shorten the track that is still audible.
    pub(super) fn ready(&mut self) -> bool {
        if self.received.is_none() {
            self.received = self.rx.try_recv().ok();
        }
        matches!(self.received, Some(Ok(_)))
    }

    async fn take(self) -> Prepared {
        if let Some(result) = self.received {
            return result;
        }
        self.rx
            .await
            .unwrap_or_else(|_| Err(PreparationError::Other("Подготовка трека прервана".into())))
    }
}

fn next_index(index: usize, len: usize, repeat: RepeatMode, manual: bool) -> Option<usize> {
    if len == 0 {
        return None;
    }
    if !manual && repeat == RepeatMode::One {
        return Some(index);
    }
    if index + 1 < len {
        Some(index + 1)
    } else if repeat == RepeatMode::All {
        Some(0)
    } else {
        None
    }
}

async fn prepare(
    sc: SoundCloudClient,
    cache: Option<AudioDiskCache>,
    track: Track,
    start_ms: u64,
) -> Prepared {
    if let Some((path, mime)) = cache.as_ref().and_then(|c| c.lookup(track.id)) {
        match PreparedTrack::local(path.clone(), mime.to_owned()).await {
            Ok(track) => return Ok((track, None)),
            Err(err) => warn!("Cached track unavailable, retrying online: {err}"),
        }
    }
    let mut track = track;
    // The first URL can resolve successfully while its CDN or codec fails.
    // Retry once, preferring a different source if SoundCloud offers one.
    let mut reason = String::new();
    for seconds in [8, 12] {
        let mut failed_url = None;
        let attempt = async {
            let stream = sc.resolve_stream_url(&track).await.map_err(|e| match e {
                ScError::ApiStatus { status: 429, .. } => PreparationError::RateLimited,
                ScError::NoCompatibleStream(title) => PreparationError::Unsupported(title),
                ScError::Unauthorized(status) | ScError::ApiStatus { status, .. } => {
                    PreparationError::Other(format!("SoundCloud вернул HTTP {status}."))
                }
                _ => PreparationError::Other("Не удалось получить ссылку на поток.".into()),
            })?;
            failed_url = Some(stream.source_url);
            let preview = stream.preview_ms;
            let audio = PreparedTrack::stream_at(
                sc.http_client().clone(),
                stream.url,
                stream.protocol,
                stream.mime_type,
                cache
                    .clone()
                    .filter(|_| preview.is_none())
                    .map(|c| (c, track.id)),
                start_ms,
            )
            .await
            // Decoder errors can contain signed CDN URLs. Keep them out of the banner.
            .map_err(|_| PreparationError::Other("Не удалось открыть аудиопоток.".into()))?;
            let preview = preview_duration(track.duration_ms, preview, audio.playlist_ms);
            Ok((audio, preview))
        };
        match tokio::time::timeout(Duration::from_secs(seconds), attempt).await {
            Ok(Ok(audio)) => return Ok(audio),
            Ok(Err(PreparationError::RateLimited)) => return Err(PreparationError::RateLimited),
            // The resolver already refreshed stale metadata.
            Ok(Err(e @ PreparationError::Unsupported(_))) => return Err(e),
            Ok(Err(PreparationError::Other(message))) => reason = message,
            Err(_) => reason = format!("Время ожидания истекло ({seconds} с)."),
        }
        warn!("Track {}: {reason}", track.id);
        if seconds == 8 {
            if let Some(url) = failed_url {
                if track.transcodings.iter().any(|t| t.url != url) {
                    track.transcodings.retain(|t| t.url != url);
                }
            }
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
    }
    Err(PreparationError::Other(format!(
        "Не удалось загрузить «{}». {reason} Нажмите ▶ для повтора.",
        track.title
    )))
}

fn preview_duration(full: u64, declared: Option<u64>, playlist: u64) -> Option<u64> {
    // Older library records omit snipped. Only infer a preview from a complete
    // 30-second playlist, never from an interrupted download.
    if (29_000..=31_000).contains(&playlist) && full > playlist + 3000 {
        Some(playlist)
    } else {
        declared.filter(|&ms| ms > 0 && ms < full)
    }
}

fn premature_end(position_ms: u64, duration_ms: u64) -> bool {
    // Allow for codec padding and small differences in SoundCloud metadata.
    duration_ms.saturating_sub(position_ms) > 3000
}

fn shuffle_indices(indices: &mut [usize], seed: &mut u64) {
    for i in (1..indices.len()).rev() {
        let mut x = (*seed).max(1);
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        *seed = x;
        indices.swap(i, (x as usize) % (i + 1));
    }
}

impl CoreController {
    pub(super) fn replace_queue(&mut self, mut tracks: Vec<Track>, start: usize) {
        self.preload = None;
        for t in &mut tracks {
            t.liked = self.liked_ids.contains(&t.id);
        }
        self.capture_time(true);
        self.manual_count = tracks.len();
        self.queue = tracks;
        self.queue_index = start.min(self.queue.len().saturating_sub(1));
        self.original_order = (0..self.queue.len()).collect();
        if self.shuffle {
            self.reorder_queue(true);
        }
        self.emit_queue();
    }

    pub(super) fn change_shuffle(&mut self, enabled: bool) {
        if enabled == self.shuffle {
            return;
        }
        self.shuffle = enabled;
        self.reorder_queue(enabled);
        self.emit_queue();
    }

    // Keep the selected track and its original index even for duplicate IDs.
    fn reorder_queue(&mut self, enabled: bool) {
        if self.queue.is_empty() {
            return;
        }
        let current = self.original_order[self.queue_index];
        let mut order: Vec<_> = (0..self.queue.len()).collect();
        if enabled {
            order.swap(0, self.queue_index);
            shuffle_indices(&mut order[1..], &mut self.rng_seed);
            self.queue_index = 0;
        } else {
            order.sort_unstable_by_key(|&idx| self.original_order[idx]);
            self.queue_index = current;
        }
        let mut slots: Vec<_> = self.queue.drain(..).map(Some).collect();
        self.original_order = order.iter().map(|&i| self.original_order[i]).collect();
        self.queue
            .extend(order.into_iter().map(|i| slots[i].take().unwrap()));
    }

    fn plan_next(&mut self, manual: bool) -> Option<usize> {
        next_index(self.queue_index, self.queue.len(), self.repeat, manual)
    }

    fn prepare_index(&self, index: usize) -> Preload {
        let sc = self.sc.clone();
        let retry = self.retry_position_ms.filter(|_| index == self.queue_index);
        let cache = self
            .config
            .offline_cache_enabled
            .then_some(())
            .filter(|_| retry.is_none())
            .map(|_| self.disk_cache.clone());
        let track = self.queue[index].clone();
        let (mut tx, rx) = oneshot::channel();
        tokio::spawn(async move {
            tokio::select! {
                _=tx.closed()=>{},
                result=prepare(sc,cache,track,retry.unwrap_or(0))=>{let _=tx.send(result);}
            }
        });
        Preload {
            index,
            rx,
            received: None,
        }
    }

    pub(super) fn preload_next(&mut self) {
        if self.preload.is_some() || self.station_pending || self.station_attempted {
            return;
        }
        if let Some(next) = self.plan_next(false) {
            self.preload = Some(self.prepare_index(next));
        } else if self.config.autoplay_station {
            self.fetch_station(false);
        }
    }

    fn fetch_station(&mut self, advance: bool) {
        if self.station_pending {
            return;
        }
        let Some(last) = self.queue.last() else {
            return;
        };
        let id = last.id;
        self.station_pending = true;
        self.station_attempted = true;
        let sc = self.sc.clone();
        let tx = self.bg_tx.clone();
        let generation = self.playback_gen;
        tokio::spawn(async move {
            let tracks = sc.get_track_station(id, 15).await.unwrap_or_default();
            let _ = tx.send(BgResult::Station {
                generation,
                tracks,
                advance,
            });
        });
    }

    pub(super) async fn station_ready(&mut self, tracks: Vec<Track>, advance: bool) {
        self.station_pending = false;
        if !self.config.autoplay_station {
            if self.status == PlaybackStatus::Buffering {
                self.stop_playback();
            }
            return;
        }
        let mut ids: HashSet<_> = self.queue.iter().map(|t| t.id).collect();
        let old_len = self.queue.len();
        for mut track in tracks {
            if self.prefs.allows(&track) && ids.insert(track.id) {
                track.liked = self.liked_ids.contains(&track.id);
                self.original_order.push(self.queue.len());
                self.queue.push(track);
            }
        }
        if old_len == self.queue.len() {
            if self.status == PlaybackStatus::Buffering {
                self.stop_playback();
            }
            return;
        }
        self.station_attempted = false;
        self.emit_queue();
        if advance || self.status == PlaybackStatus::Buffering {
            self.queue_index = old_len;
            self.start_current_track().await;
        } else {
            self.preload_next();
        }
    }

    pub(super) async fn on_track_finished(&mut self) {
        if self.status == PlaybackStatus::Playing
            && self
                .audio
                .as_ref()
                .is_some_and(|a| a.telemetry().track_finished.swap(false, Ordering::Relaxed))
        {
            let position = self
                .audio
                .as_ref()
                .map_or(0, |a| a.telemetry().position_ms.load(Ordering::Relaxed));
            if premature_end(position, self.playback_duration_ms()) {
                warn!(
                    "Premature audio EOF at {position} ms for queue index {}",
                    self.queue_index
                );
                if self.retry_position_ms.is_some() {
                    self.stop_playback();
                    let _ = self.event_tx.send(CoreEvent::Error(
                        "Не удалось восстановить аудиопоток. Нажмите ▶, чтобы повторить.".into(),
                    ));
                } else {
                    self.preload = None;
                    self.retry_position_ms = Some(position);
                    self.start_current_track_with_crossfade(0).await;
                }
                return;
            }
            self.advance_next(false).await;
        }
    }

    pub(super) async fn advance_next(&mut self, manual: bool) {
        self.advance_next_with_crossfade(manual, 0).await;
    }

    pub(super) async fn advance_next_with_crossfade(&mut self, manual: bool, fade: u32) {
        if self.queue.is_empty() {
            return;
        }
        self.capture_time(true);
        let planned = self
            .preload
            .as_ref()
            .map(|p| p.index)
            .filter(|_| !manual || self.repeat != RepeatMode::One);
        if let Some(next) = planned.or_else(|| self.plan_next(manual)) {
            self.retry_position_ms = None;
            self.queue_index = next;
            self.start_current_track_with_crossfade(fade).await;
        } else if fade == 0 {
            if self.config.autoplay_station
                && (!self.station_attempted || self.station_pending || manual)
            {
                if !manual || self.station_pending {
                    self.status = PlaybackStatus::Buffering;
                    self.emit_snapshot();
                }
                self.fetch_station(true);
            } else if !manual {
                self.stop_playback();
            }
        }
    }

    pub(super) fn stop_playback(&mut self) {
        if let Some(task) = self.preparing.take() {
            task.abort();
        }
        self.playback_gen = self.playback_gen.wrapping_add(1);
        self.preview_ms = None;
        self.preload = None;
        self.station_pending = false;
        self.station_attempted = false;
        self.pause_when_ready = false;
        if let Some(a) = &self.audio {
            a.stop();
        }
        self.status = PlaybackStatus::Stopped;
        self.emit_snapshot();
    }

    pub(super) async fn start_current_track(&mut self) {
        self.retry_position_ms = None;
        self.start_current_track_with_crossfade(0).await;
    }

    pub(super) async fn start_current_track_with_crossfade(&mut self, fade: u32) {
        if self.queue_index >= self.queue.len() {
            return;
        }
        if self.audio.is_none() {
            self.stop_playback();
            let _ = self.event_tx.send(CoreEvent::Error(
                "Нет устройства вывода звука. Подключите устройство и выберите его в настройках."
                    .into(),
            ));
            return;
        }
        if let Some(task) = self.preparing.take() {
            task.abort();
        }
        self.playback_gen = self.playback_gen.wrapping_add(1);
        self.pause_when_ready = false;
        self.station_pending = false;
        self.station_attempted = false;
        self.preview_ms = None;
        self.last_seek_at = None;
        let generation = self.playback_gen;
        let prepared = self
            .preload
            .take()
            .filter(|p| p.index == self.queue_index)
            .unwrap_or_else(|| self.prepare_index(self.queue_index));
        self.status = PlaybackStatus::Buffering;
        if fade == 0 {
            if let Some(a) = &self.audio {
                a.stop();
            }
            self.emit_snapshot();
        }
        let tx = self.bg_tx.clone();
        self.preparing = Some(tokio::spawn(async move {
            let result = prepared.take().await;
            let _ = tx.send(BgResult::Prepared {
                generation,
                fade,
                result,
            });
        }));
    }

    pub(super) fn play_ready(&mut self, generation: u64, fade: u32, result: Prepared) {
        if self.playback_gen != generation {
            return;
        }
        let (ready, preview) = match result {
            Ok(ready) => ready,
            Err(e) => {
                let e = match e {
                    PreparationError::RateLimited => {
                        "SoundCloud временно ограничил запросы (429). Повторите позже.".to_owned()
                    }
                    PreparationError::Unsupported(title) => format!(
                        "«{title}» — нет совместимого потока. Попробуйте открыть трек в SoundCloud (↗)."
                    ),
                    PreparationError::Other(msg) => msg,
                };
                let _ = self.event_tx.send(CoreEvent::Error(e));
                self.stop_playback();
                return;
            }
        };
        let Some(audio) = &self.audio else {
            self.stop_playback();
            return;
        };
        self.preview_ms = preview;
        if let Some(ms) = preview {
            let _ = self.event_tx.send(CoreEvent::Notice(format!(
                "SoundCloud предоставил только фрагмент трека ({} с).",
                (ms + 500) / 1000
            )));
        }
        let reply = audio.play_prepared(ready, fade);
        if self.pause_when_ready {
            audio.pause();
        }
        let tx = self.bg_tx.clone();
        tokio::spawn(async move {
            let result = reply
                .await
                .unwrap_or_else(|_| Err("Аудиодвижок недоступен".into()));
            let _ = tx.send(BgResult::AudioStarted { generation, result });
        });
    }

    pub(super) fn audio_started(&mut self, generation: u64, result: Result<(), String>) {
        if self.playback_gen != generation {
            return;
        }
        if let Err(e) = result {
            self.stop_playback();
            let _ = self.event_tx.send(CoreEvent::Error(e));
            return;
        }
        if let Some(track) = self.queue.get(self.queue_index).cloned() {
            self.on_track_playback_started(&track);
            let _ = self.event_tx.send(CoreEvent::AudioCacheSizeUpdated(
                self.disk_cache.total_size_bytes(),
            ));
        }
    }

    pub(super) fn on_track_playback_started(&mut self, track: &Track) {
        self.status = if self.pause_when_ready {
            PlaybackStatus::Paused
        } else {
            PlaybackStatus::Playing
        };
        self.track_started_at = Instant::now();
        self.meter = super::personal::Meter {
            position: self.retry_position_ms.unwrap_or(0),
            day: scpulse_core::today(),
            started: self.retry_position_ms.is_none(),
            pending: 0,
        };
        if let Some(position) = self.retry_position_ms {
            self.emit_snapshot();
            let _ = self.event_tx.send(CoreEvent::PositionSync(position));
            return;
        }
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
            audio.set_volume(self.effective_volume());
        }
        self.config_dirty = true;
        if self.config.osd_enabled {
            let pct = (clamped * 100.0).round() as u32;
            let subtitle = self
                .queue
                .get(self.queue_index)
                .map(|t| format!("{} — {}", t.artist, t.title))
                .unwrap_or_else(|| "SCPulse Audio".into());
            let liked = self.queue.get(self.queue_index).is_some_and(|t| t.liked);
            let _ = self.event_tx.send(CoreEvent::ShowOsdToast {
                title: format!("🔊 Громкость: {pct}%"),
                subtitle,
                liked,
            });
        }
        self.emit_snapshot();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn failed_prefetch_does_not_trigger_crossfade() {
        let (tx, rx) = oneshot::channel();
        let mut next = Preload {
            index: 1,
            rx,
            received: None,
        };
        assert!(!next.ready());
        assert!(tx.send(Err(PreparationError::RateLimited)).is_ok());
        assert!(!next.ready());
        assert!(matches!(
            next.take().await,
            Err(PreparationError::RateLimited)
        ));
    }

    #[test]
    fn repeat_one_only_on_automatic_transition() {
        assert_eq!(next_index(0, 2, RepeatMode::One, false), Some(0));
        assert_eq!(next_index(0, 2, RepeatMode::One, true), Some(1));
    }
    #[test]
    fn preview_ends_normally_but_a_five_second_dropout_still_retries() {
        let duration = preview_duration(207426, None, 29754).unwrap();
        assert!(!premature_end(29730, duration));
        assert!(premature_end(5000, duration));
        assert_eq!(preview_duration(207426, Some(30000), 0), Some(30000));
        assert_eq!(preview_duration(207426, None, 0), None);
        assert_eq!(preview_duration(30000, None, 30000), None);
    }

    #[test]
    fn premature_eof_is_not_a_queue_transition() {
        assert!(premature_end(5_000, 207_000));
        assert!(premature_end(105_000, 207_000));
        assert!(!premature_end(204_000, 207_000));
        assert!(!premature_end(207_100, 207_000));
        assert!(!premature_end(5000, 0));
    }

    #[test]
    fn early_eof_respects_short_tracks() {
        assert!(premature_end(0, 180_000));
        assert!(premature_end(1700, 180_000));
        assert!(!premature_end(0, 1200));
        assert!(!premature_end(179_900, 180_000));
    }

    #[test]
    fn shuffle_visits_every_index_once() {
        for n in 2..100 {
            let mut ids: Vec<_> = (0..n).collect();
            shuffle_indices(&mut ids[1..], &mut 42);
            assert_eq!(ids[0], 0);
            ids.sort_unstable();
            assert_eq!(ids, (0..n).collect::<Vec<_>>());
        }
    }

    #[test]
    fn queue_boundaries() {
        assert_eq!(next_index(1, 2, RepeatMode::Off, false), None);
        assert_eq!(next_index(1, 2, RepeatMode::All, false), Some(0));
        assert_eq!(next_index(0, 0, RepeatMode::All, false), None);
    }
}
