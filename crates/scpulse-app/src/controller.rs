use scpulse_audio::{AudioDiskCache, AudioEngine};
use scpulse_core::{
    AppConfig, CoreEvent, CredentialStore, LocalDb, PlaybackStatus, PlayerCommand, PlayerSnapshot,
    Playlist, RepeatMode, Track, UserProfile,
};
use scpulse_sc::{
    login_via_temporary_webview, solve_datadome_captcha_in_window, ResolvedResource,
    SoundCloudClient, USER_AGENT,
};
use std::collections::HashSet;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::{broadcast, mpsc, Notify};
use tracing::{error, info, warn};

pub struct CoreHandle {
    pub cmd_tx: mpsc::UnboundedSender<PlayerCommand>,
    pub event_tx: broadcast::Sender<CoreEvent>,
    pub shutdown_notify: Arc<Notify>,
}

impl CoreHandle {
    pub fn send(&self, cmd: PlayerCommand) {
        let _ = self.cmd_tx.send(cmd);
    }

    pub fn subscribe(&self) -> broadcast::Receiver<CoreEvent> {
        self.event_tx.subscribe()
    }

    pub async fn wait_for_shutdown(&self) {
        self.shutdown_notify.notified().await;
    }
}

pub struct CoreController {
    db: LocalDb,
    config: AppConfig,
    sc: SoundCloudClient,
    disk_cache: AudioDiskCache,
    audio: Option<AudioEngine>,
    profile: Option<UserProfile>,
    liked_ids: HashSet<u64>,
    liked_tracks: Vec<Track>,
    playlists: Vec<Playlist>,
    queue: Vec<Track>,
    queue_index: usize,
    status: PlaybackStatus,
    shuffle: bool,
    repeat: RepeatMode,
    consecutive_errors: u8,
    rng_seed: u64,
    cmd_rx: mpsc::UnboundedReceiver<PlayerCommand>,
    event_tx: broadcast::Sender<CoreEvent>,
    shutdown_notify: Arc<Notify>,
}

impl CoreController {
    pub fn spawn(db: LocalDb) -> anyhow::Result<CoreHandle> {
        let config = db.load_config();
        let profile = db.load_profile();
        let liked_tracks = db.load_liked_tracks();
        let liked_ids: HashSet<u64> = liked_tracks.iter().map(|t| t.id).collect();
        let playlists = db.load_playlists();
        let oauth_token = CredentialStore::load_oauth_token();

        let sc = SoundCloudClient::new(
            config.cached_client_id.clone(),
            oauth_token,
            config.proxy_url.as_deref(),
        )?;
        let rt_handle = tokio::runtime::Handle::current();
        let disk_cache = AudioDiskCache::new(db.data_dir(), config.offline_cache_max_mb);

        let audio = match AudioEngine::spawn(
            rt_handle,
            sc.http_client().clone(),
            config.volume,
            config.output_device.clone(),
            disk_cache.clone(),
        ) {
            Ok(engine) => Some(engine),
            Err(err) => {
                warn!("Audio output device unavailable at startup ({err}); running without audio sink");
                None
            }
        };

        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
        let (event_tx, _) = broadcast::channel(128);
        let shutdown_notify = Arc::new(Notify::new());

        let rng_seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos() as u64;

        let controller = Self {
            db,
            config,
            sc,
            disk_cache,
            audio,
            profile,
            liked_ids,
            liked_tracks,
            playlists,
            queue: Vec::new(),
            queue_index: 0,
            status: PlaybackStatus::Stopped,
            shuffle: false,
            repeat: RepeatMode::Off,
            consecutive_errors: 0,
            rng_seed,
            cmd_rx,
            event_tx: event_tx.clone(),
            shutdown_notify: shutdown_notify.clone(),
        };

        tokio::spawn(controller.run_loop());

        Ok(CoreHandle {
            cmd_tx,
            event_tx,
            shutdown_notify,
        })
    }

    async fn run_loop(mut self) {
        // Emit cached library state immediately (<5ms cold start)
        if let Some(prof) = &self.profile {
            let _ = self.event_tx.send(CoreEvent::AuthStatusChanged {
                authenticated: self.sc.has_oauth_token().await,
                username: Some(prof.username.clone()),
            });
        }
        if !self.liked_tracks.is_empty() {
            let _ = self
                .event_tx
                .send(CoreEvent::LikesUpdated(self.liked_tracks.clone()));
        }
        if !self.playlists.is_empty() {
            let _ = self
                .event_tx
                .send(CoreEvent::PlaylistsUpdated(self.playlists.clone()));
        }

        let mut ticker = tokio::time::interval(Duration::from_millis(250));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

        loop {
            tokio::select! {
                Some(cmd) = self.cmd_rx.recv() => {
                    if self.handle_command(cmd).await {
                        break;
                    }
                }
                _ = ticker.tick() => {
                    self.on_tick().await;
                }
            }
        }

        if let Some(audio) = &self.audio {
            audio.shutdown();
        }
        self.shutdown_notify.notify_waiters();
        info!("CoreController shut down cleanly");
    }

    /// Returns `true` when `Shutdown` was requested.
    async fn handle_command(&mut self, cmd: PlayerCommand) -> bool {
        match cmd {
            PlayerCommand::PlayTrack(mut track) => {
                track.liked = self.liked_ids.contains(&track.id) || track.liked;
                self.queue = vec![*track];
                self.queue_index = 0;
                self.start_current_track().await;
            }
            PlayerCommand::PlayQueue {
                mut tracks,
                start_index,
            } => {
                if tracks.is_empty() {
                    return false;
                }
                for t in &mut tracks {
                    if self.liked_ids.contains(&t.id) {
                        t.liked = true;
                    }
                }
                self.queue = tracks;
                self.queue_index = start_index.min(self.queue.len() - 1);
                self.start_current_track().await;
            }
            PlayerCommand::TogglePlayPause => match self.status {
                PlaybackStatus::Playing => {
                    if let Some(a) = &self.audio {
                        a.pause();
                    }
                    self.status = PlaybackStatus::Paused;
                    self.emit_snapshot();
                }
                PlaybackStatus::Paused => {
                    if let Some(a) = &self.audio {
                        a.resume();
                    }
                    self.status = PlaybackStatus::Playing;
                self.consecutive_errors = 0;
                    self.emit_snapshot();
                }
                PlaybackStatus::Stopped if !self.queue.is_empty() => {
                    self.start_current_track().await;
                }
                _ => {}
            },
            PlayerCommand::Pause => {
                if self.status == PlaybackStatus::Playing {
                    if let Some(a) = &self.audio {
                        a.pause();
                    }
                    self.status = PlaybackStatus::Paused;
                    self.emit_snapshot();
                }
            }
            PlayerCommand::Resume => {
                if self.status == PlaybackStatus::Paused {
                    if let Some(a) = &self.audio {
                        a.resume();
                    }
                    self.status = PlaybackStatus::Playing;
                self.consecutive_errors = 0;
                    self.emit_snapshot();
                }
            }
            PlayerCommand::Stop => {
                if let Some(a) = &self.audio {
                    a.stop();
                }
                self.status = PlaybackStatus::Stopped;
                self.emit_snapshot();
            }
            PlayerCommand::Next => {
                self.advance_next(true).await;
            }
            PlayerCommand::Previous => {
                let pos_ms = self
                    .audio
                    .as_ref()
                    .map(|a| a.telemetry().position_ms.load(Ordering::Relaxed))
                    .unwrap_or(0);
                if pos_ms > 3_500 {
                    // Restart current track if >3.5s into it
                    self.start_current_track().await;
                } else if self.queue_index > 0 {
                    self.queue_index -= 1;
                    self.start_current_track().await;
                } else if self.repeat == RepeatMode::All && !self.queue.is_empty() {
                    self.queue_index = self.queue.len() - 1;
                    self.start_current_track().await;
                }
            }
            PlayerCommand::Seek(target_ms) => {
                if let Some(audio) = &self.audio {
                    audio.seek(target_ms);
                    audio
                        .telemetry()
                        .position_ms
                        .store(target_ms, Ordering::Relaxed);
                }
                self.emit_snapshot();
            }
            PlayerCommand::SetVolume(vol) => {
                self.apply_volume(vol);
            }
            PlayerCommand::AdjustVolume(delta) => {
                self.apply_volume(self.config.volume + delta);
            }
            PlayerCommand::SetShuffle(enabled) => {
                self.shuffle = enabled;
                self.emit_snapshot();
            }
            PlayerCommand::SetRepeat(mode) => {
                self.repeat = mode;
                self.emit_snapshot();
            }
            PlayerCommand::ToggleLikeCurrent => {
                self.toggle_like_current_track().await;
            }
            PlayerCommand::ToggleLikeTrack(track) => {
                self.toggle_like_track(*track).await;
            }
            PlayerCommand::SolveCaptcha { url, retry_like } => {
                match solve_datadome_captcha_in_window(
                    &url,
                    USER_AGENT,
                    self.config.proxy_url.as_deref(),
                )
                .await
                {
                    Ok(cookie) => {
                        self.sc.set_datadome_cookie(Some(cookie)).await;
                        if let (Some((track_id, target_liked)), Some(profile)) =
                            (retry_like, &self.profile)
                        {
                            match self.sc.set_track_like(profile.id, track_id, target_liked).await {
                                Ok(()) => {
                                    let _ = self.event_tx.send(CoreEvent::Error(
                                        "Лайк синхронизирован с аккаунтом SoundCloud.".into(),
                                    ));
                                }
                                Err(scpulse_sc::ScError::CaptchaBlocked(_)) => {
                                    let _ = self.event_tx.send(CoreEvent::Error(
                                        "Лайк сохранён локально в SCPulse. Антибот SoundCloud блокирует удалённую запись лайков из сторонних клиентов — при необходимости поставьте лайк на сайте SoundCloud.".into(),
                                    ));
                                }
                                Err(err) => {
                                    let _ = self.event_tx.send(CoreEvent::Error(format!(
                                        "Лайк сохранён локально (ошибка синхронизации с SoundCloud: {err})"
                                    )));
                                }
                            }
                        }
                    }
                    Err(err) => {
                        let _ = self
                            .event_tx
                            .send(CoreEvent::Error(format!("CAPTCHA window: {err}")));
                    }
                }
            }
            PlayerCommand::LoginWithWebView => {
                match login_via_temporary_webview(self.config.proxy_url.as_deref()).await {
                    Ok(token) => {
                        if let Err(err) = CredentialStore::save_oauth_token(&token) {
                            warn!("Could not persist token in Credential Manager: {err}");
                        }
                        self.sc.set_oauth_token(Some(token)).await;
                        self.sync_account().await;
                    }
                    Err(err) => {
                        let _ = self.event_tx.send(CoreEvent::Error(err.to_string()));
                    }
                }
            }
            PlayerCommand::SetOAuthToken(token) => {
                if let Err(err) = CredentialStore::save_oauth_token(&token) {
                    warn!("Could not persist token in Credential Manager: {err}");
                }
                self.sc.set_oauth_token(Some(token)).await;
                self.sync_account().await;
            }
            PlayerCommand::Logout => {
                let _ = CredentialStore::delete_oauth_token();
                self.sc.set_oauth_token(None).await;
                let _ = self.db.clear_account_cache();
                self.profile = None;
                self.liked_tracks.clear();
                self.liked_ids.clear();
                self.playlists.clear();
                let _ = self.event_tx.send(CoreEvent::AuthStatusChanged {
                    authenticated: false,
                    username: None,
                });
            }
            PlayerCommand::SyncAccount => {
                self.sync_account().await;
            }
            PlayerCommand::Search(query) => {
                match self.sc.search_tracks(&query, 30).await {
                    Ok(mut tracks) => {
                        self.persist_client_id_if_changed().await;
                        for t in &mut tracks {
                            if self.liked_ids.contains(&t.id) {
                                t.liked = true;
                            }
                        }
                        let _ = self
                            .event_tx
                            .send(CoreEvent::SearchResults { query, tracks });
                    }
                    Err(err) => {
                        let _ = self
                            .event_tx
                            .send(CoreEvent::Error(format!("Search error: {err}")));
                    }
                }
            }
            PlayerCommand::ResolveUrl(url) => match self.sc.resolve_url(&url).await {
                Ok(ResolvedResource::Track(mut track)) => {
                    self.persist_client_id_if_changed().await;
                    track.liked = self.liked_ids.contains(&track.id);
                    self.queue = vec![track];
                    self.queue_index = 0;
                    self.start_current_track().await;
                }
                Ok(ResolvedResource::Playlist(mut pl)) => {
                    self.persist_client_id_if_changed().await;
                    for t in &mut pl.tracks {
                        if self.liked_ids.contains(&t.id) {
                            t.liked = true;
                        }
                    }
                    if !pl.tracks.is_empty() {
                        self.queue = pl.tracks;
                        self.queue_index = 0;
                        self.start_current_track().await;
                    }
                }
                Err(err) => {
                    let _ = self
                        .event_tx
                        .send(CoreEvent::Error(format!("URL resolve error: {err}")));
                }
            },
            PlayerCommand::SetOutputDevice(dev) => {
                self.config.output_device = dev.clone();
                let _ = self.db.save_config(&self.config);
                if let Some(audio) = &self.audio {
                    audio.set_output_device(dev);
                }
            }
            PlayerCommand::SetAutostart(enabled) => {
                self.config.autostart_minimized = enabled;
                let _ = self.db.save_config(&self.config);
                if let Err(err) = scpulse_os::autostart::set_autostart_enabled(enabled) {
                    let _ = self
                        .event_tx
                        .send(CoreEvent::Error(format!("Autostart error: {err}")));
                }
            }
            PlayerCommand::ClearAudioCache => {
                let _ = self.disk_cache.clear_all();
                let _ = self.event_tx.send(CoreEvent::AudioCacheSizeUpdated(0));
            }
            PlayerCommand::Shutdown => return true,
        }
        false
    }

    async fn on_tick(&mut self) {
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

    async fn advance_next(&mut self, manual_skip: bool) {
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
            self.start_current_track().await;
            return;
        }

        if self.queue_index + 1 < self.queue.len() {
            self.queue_index += 1;
            self.start_current_track().await;
            return;
        }

        if self.repeat == RepeatMode::All {
            self.queue_index = 0;
            self.start_current_track().await;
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
                        self.queue_index = next_idx;
                        self.start_current_track().await;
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

    async fn start_current_track(&mut self) {
        let Some(track) = self.queue.get(self.queue_index).cloned() else {
            return;
        };

        self.status = PlaybackStatus::Buffering;
        self.emit_snapshot();

        // Reload latest toggle values from DB in case user toggled cache/autoplay in UI Settings
        let fresh_cfg = self.db.load_config();
        self.config.offline_cache_enabled = fresh_cfg.offline_cache_enabled;
        self.config.autoplay_station = fresh_cfg.autoplay_station;
        self.config.osd_enabled = fresh_cfg.osd_enabled;

        // 1) Zero-Ping Offline Cache fast path: instant playback from disk with 0 network requests!
        if self.config.offline_cache_enabled {
            if let Some((cached_path, cached_mime)) = self.disk_cache.lookup(track.id) {
                info!(
                    "Playing '{}' from local zero-ping audio cache",
                    track.title
                );
                if let Some(audio) = &self.audio {
                    if audio
                        .play_local_file(cached_path, cached_mime.to_string())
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
                    ) {
                        error!("Audio playback error: {err}");
                        let _ = self.event_tx.send(CoreEvent::Error(err.to_string()));
                        self.status = PlaybackStatus::Stopped;
                        self.emit_snapshot();
                        return;
                    }
                }
                self.on_track_playback_started(&track);
                let _ = self
                    .event_tx
                    .send(CoreEvent::AudioCacheSizeUpdated(self.disk_cache.total_size_bytes()));
            }
            Err(err) => {
                let is_rate_limited = matches!(err, scpulse_sc::ScError::ApiStatus { status: 429, .. });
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
                warn!(
                    "Could not resolve stream for '{}' ({err}); skip {}/3...",
                    track.title, self.consecutive_errors
                );
                let _ = self.event_tx.send(CoreEvent::Error(err.to_string()));
                if self.consecutive_errors < 3 && self.queue_index + 1 < self.queue.len() {
                    tokio::time::sleep(Duration::from_millis(350)).await;
                    self.queue_index += 1;
                    Box::pin(self.start_current_track()).await;
                } else {
                    self.consecutive_errors = 0;
                    self.status = PlaybackStatus::Stopped;
                    self.emit_snapshot();
                }
            }
        }
    }

    fn on_track_playback_started(&mut self, track: &Track) {
        self.status = PlaybackStatus::Playing;
        self.consecutive_errors = 0;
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
                artwork_url: track.artwork_small(),
                liked: track.liked,
            });
        }

        self.emit_snapshot();
    }

    fn apply_volume(&mut self, vol: f32) {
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
            let liked = self
                .queue
                .get(self.queue_index)
                .is_some_and(|t| t.liked);
            let _ = self.event_tx.send(CoreEvent::ShowOsdToast {
                title: format!("🔊 Volume: {pct}%"),
                subtitle,
                artwork_url: None,
                liked,
            });
        }
        self.emit_snapshot();
    }

    async fn toggle_like_current_track(&mut self) {
        let Some(track) = self.queue.get(self.queue_index).cloned() else {
            return;
        };
        self.toggle_like_track(track).await;
    }

    async fn toggle_like_track(&mut self, track: Track) {
        let Some(profile) = &self.profile else {
            let _ = self.event_tx.send(CoreEvent::Error(
                "Войдите в SoundCloud, чтобы сохранять лайки.".into(),
            ));
            return;
        };

        let currently_liked = self.liked_ids.contains(&track.id) || track.liked;
        let target_liked = !currently_liked;
        let track_id = track.id;
        let track_title = track.title.clone();
        let track_artist = track.artist.clone();
        let track_art = track.artwork_small();
        let track_clone = track;

        let remote_res = self.sc.set_track_like(profile.id, track_id, target_liked).await;

        match remote_res {
            Ok(()) => {
                self.apply_local_like_state(
                    track_id,
                    track_title,
                    track_artist,
                    track_art,
                    track_clone,
                    target_liked,
                );
            }
            Err(scpulse_sc::ScError::CaptchaBlocked(captcha_url)) => {
                self.apply_local_like_state(
                    track_id,
                    track_title,
                    track_artist,
                    track_art,
                    track_clone,
                    target_liked,
                );
                let _ = self.event_tx.send(CoreEvent::CaptchaRequired {
                    url: captcha_url,
                    track_id,
                    target_liked,
                });
            }
            Err(err) => {
                if !target_liked {
                    // Never trap a local like in an unremovable state if remote delete fails
                    self.apply_local_like_state(
                        track_id,
                        track_title,
                        track_artist,
                        track_art,
                        track_clone,
                        false,
                    );
                }
                let _ = self.event_tx.send(CoreEvent::Error(
                    if matches!(err, scpulse_sc::ScError::Unauthorized(_)) {
                        "Сессия SoundCloud истекла (401) — войдите снова, чтобы синхронизировать лайки.".into()
                    } else {
                        format!("Не удалось синхронизировать лайк с SoundCloud: {err}")
                    },
                ));
            }
        }
    }

    fn apply_local_like_state(
        &mut self,
        track_id: u64,
        track_title: String,
        track_artist: String,
        track_art: Option<String>,
        track_clone: Track,
        target_liked: bool,
    ) {
        for q_track in &mut self.queue {
            if q_track.id == track_id {
                q_track.liked = target_liked;
            }
        }
        if target_liked {
            self.liked_ids.insert(track_id);
            let mut liked_copy = track_clone;
            liked_copy.liked = true;
            self.liked_tracks.insert(0, liked_copy);
        } else {
            self.liked_ids.remove(&track_id);
            self.liked_tracks.retain(|t| t.id != track_id);
        }
        let _ = self.db.save_liked_tracks(&self.liked_tracks);
        let _ = self.event_tx.send(CoreEvent::LikeToggled {
            track_id,
            title: track_title.clone(),
            liked: target_liked,
        });
        let _ = self
            .event_tx
            .send(CoreEvent::LikesUpdated(self.liked_tracks.clone()));

        if self.config.osd_enabled {
            let prefix = if target_liked { "♥ Liked" } else { "♡ Unliked" };
            let _ = self.event_tx.send(CoreEvent::ShowOsdToast {
                title: format!("{prefix}: {track_title}"),
                subtitle: track_artist,
                artwork_url: track_art,
                liked: target_liked,
            });
        }
        self.emit_snapshot();
    }

    async fn sync_account(&mut self) {
        info!("Syncing personal SoundCloud account...");
        let profile = match self.sc.get_me().await {
            Ok(p) => p,
            Err(scpulse_sc::ScError::Unauthorized(_)) => {
                let _ = self.event_tx.send(CoreEvent::Error(
                    "Сессия SoundCloud истекла (401) — нажмите «Войти снова» для повторной авторизации.".into(),
                ));
                return;
            }
            Err(err) => {
                let _ = self.event_tx.send(CoreEvent::Error(format!(
                    "Ошибка синхронизации аккаунта SoundCloud: {err}"
                )));
                return;
            }
        };

        self.persist_client_id_if_changed().await;
        let _ = self.db.save_profile(&profile);
        let user_id = profile.id;
        let username = profile.username.clone();
        self.profile = Some(profile.clone());

        let _ = self.event_tx.send(CoreEvent::AuthStatusChanged {
            authenticated: true,
            username: Some(username),
        });
        let _ = self.event_tx.send(CoreEvent::AccountSynced(profile));

        // Sync up to 2,000 liked tracks
        if let Ok(likes) = self.sc.get_liked_tracks(user_id, 2_000).await {
            self.liked_ids = likes.iter().map(|t| t.id).collect();
            self.liked_tracks = likes;
            let _ = self.db.save_liked_tracks(&self.liked_tracks);
            let _ = self
                .event_tx
                .send(CoreEvent::LikesUpdated(self.liked_tracks.clone()));
            info!("Cached {} SoundCloud liked tracks locally", self.liked_tracks.len());
        }

        if let Ok(playlists) = self.sc.get_user_playlists(user_id).await {
            self.playlists = playlists;
            let _ = self.db.save_playlists(&self.playlists);
            let _ = self
                .event_tx
                .send(CoreEvent::PlaylistsUpdated(self.playlists.clone()));
            info!("Cached {} SoundCloud playlists locally", self.playlists.len());
        }

        if let Ok(feed) = self.sc.get_stream_feed(40).await {
            let _ = self.event_tx.send(CoreEvent::StreamFeedUpdated(feed));
        }
    }

    async fn persist_client_id_if_changed(&mut self) {
        if let Some(cid) = self.sc.current_client_id().await {
            if self.config.cached_client_id.as_deref() != Some(cid.as_str()) {
                self.config.cached_client_id = Some(cid);
                let _ = self.db.save_config(&self.config);
            }
        }
    }

    fn emit_snapshot(&self) {
        let (position_ms, buffered_ms) = self
            .audio
            .as_ref()
            .map(|a| {
                (
                    a.telemetry().position_ms.load(Ordering::Relaxed),
                    a.telemetry().buffered_ms.load(Ordering::Relaxed),
                )
            })
            .unwrap_or((0, 0));

        let snapshot = PlayerSnapshot {
            status: self.status,
            current_track: self.queue.get(self.queue_index).cloned(),
            position_ms,
            buffered_ms,
            volume: self.config.volume,
            shuffle: self.shuffle,
            repeat: self.repeat,
            queue_len: self.queue.len(),
            queue_index: self.queue_index,
        };
        let _ = self.event_tx.send(CoreEvent::StateChanged(snapshot));
    }
}
