use scpulse_audio::{AudioDiskCache, AudioEngine};
use scpulse_core::{
    AppConfig, ArtistProfile, CoreEvent, CredentialStore, FavoriteArtist, LocalDb, PlaybackStatus,
    PlayerCommand, PlayerSnapshot, Playlist, RepeatMode, Track, UserProfile,
};
use scpulse_sc::{
    clear_persistent_auth_profile, login_via_temporary_webview, refresh_oauth_token_silently,
    ResolvedResource, SoundCloudClient,
};
use std::collections::HashSet;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::{broadcast, mpsc, Notify};
use tracing::{info, warn};

mod likes;
mod personal;
mod playback;
mod session;
mod sync;

/// User-facing (Russian) text for sign-in window failures; `scpulse-sc` keeps its errors language-neutral.
fn describe_webview_error(err: &scpulse_sc::WebViewAuthError) -> String {
    use scpulse_sc::WebViewAuthError as E;
    match err {
        E::OpenedInDefaultBrowser => "Открыто окно входа в браузере по умолчанию. Автозахват токена доступен для Chromium-браузеров; для Firefox/других браузеров скопируйте cookie `oauth_token` и вставьте в Настройках.".into(),
        E::BrowserNotFound(e) => format!("Не удалось открыть браузер по умолчанию: {e}. Вы можете вставить oauth_token вручную в Настройках."),
        E::CancelledByUser => "Окно входа было закрыто до завершения авторизации".into(),
        E::TimedOut => "Время ожидания входа истекло (5 минут)".into(),
        E::ProcessError(e) => format!("Не удалось запустить окно входа: {e}"),
    }
}

pub struct CoreHandle {
    pub cmd_tx: mpsc::UnboundedSender<PlayerCommand>,
    pub event_tx: broadcast::Sender<CoreEvent>,
    pub shutdown_notify: Arc<Notify>,
    pub bass_level: Arc<AtomicU32>,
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

enum BgResult {
    Report(
        u64,
        scpulse_core::Period,
        Result<Box<scpulse_core::Report>, String>,
    ),
    Station {
        generation: u64,
        tracks: Vec<Track>,
        advance: bool,
    },
    Prepared {
        generation: u64,
        fade: u32,
        result: playback::Prepared,
    },
    AudioStarted {
        generation: u64,
        result: Result<(), String>,
    },
    LoginFinished(Result<(String, UserProfile), String>),
    SessionChecked(Result<UserProfile, scpulse_sc::ScError>),
    SyncCompleted {
        profile: Result<UserProfile, scpulse_sc::ScError>,
        likes: Option<Result<Vec<Track>, scpulse_sc::ScError>>,
        playlists: Option<Result<Vec<Playlist>, scpulse_sc::ScError>>,
        stream_feed: Option<Result<Vec<Track>, scpulse_sc::ScError>>,
        followings: Option<Result<Vec<FavoriteArtist>, scpulse_sc::ScError>>,
        client_id: Option<String>,
    },
    WaveGenerated {
        intent: u64,
        res: Result<Vec<Track>, scpulse_sc::ScError>,
        auto_start: bool,
        client_id: Option<String>,
    },
    SearchFinished {
        intent: u64,
        search_id: u64,
        query: String,
        res: Result<Vec<Track>, scpulse_sc::ScError>,
        client_id: Option<String>,
        auto_play: bool,
        first_id: Option<u64>,
    },
    ResolveUrlFinished {
        intent: u64,
        res: Result<ResolvedResource, scpulse_sc::ScError>,
        client_id: Option<String>,
    },
    ArtistLoaded {
        artist_request: u64,
        res: Result<ArtistProfile, scpulse_sc::ScError>,
        client_id: Option<String>,
    },
}

pub struct CoreController {
    db: LocalDb,
    config: AppConfig,
    sc: SoundCloudClient,
    disk_cache: AudioDiskCache,
    audio: Option<AudioEngine>,
    profile: Option<UserProfile>,
    syncing: bool,
    signing_in: bool,
    checking: bool,
    intent: u64,
    search_id: u64,
    artist_request: u64,
    original_order: Vec<usize>,
    prefs: scpulse_core::Preferences,
    meter: personal::Meter,
    manual_count: usize,
    #[cfg(windows)]
    monitor: Option<scpulse_os::duck::Monitor>,
    discord_active: bool,
    manual_duck: bool,
    config_dirty: bool,
    liked_ids: HashSet<u64>,
    liked_tracks: Vec<Track>,
    local_only_likes: Vec<Track>,
    local_removed_like_ids: HashSet<u64>,
    playlists: Vec<Playlist>,
    favorite_artists: Vec<FavoriteArtist>,
    wave_tracks: Vec<Track>,
    queue: Vec<Track>,
    queue_index: usize,
    status: PlaybackStatus,
    shuffle: bool,
    repeat: RepeatMode,
    preview_ms: Option<u64>,
    retry_position_ms: Option<u64>,
    playback_gen: u64,
    preparing: Option<tokio::task::JoinHandle<()>>,
    preload: Option<playback::Preload>,
    station_pending: bool,
    station_attempted: bool,
    pause_when_ready: bool,
    crossfade_triggered_gen: u64,
    track_started_at: Instant,
    last_seek_at: Option<Instant>,
    rng_seed: u64,
    cmd_rx: mpsc::UnboundedReceiver<PlayerCommand>,
    bg_tx: mpsc::UnboundedSender<BgResult>,
    bg_rx: mpsc::UnboundedReceiver<BgResult>,
    event_tx: broadcast::Sender<CoreEvent>,
    shutdown_notify: Arc<Notify>,
}

impl CoreController {
    pub fn spawn(db: LocalDb) -> anyhow::Result<CoreHandle> {
        let config = db.load_config();
        let profile = db.load_profile();
        let liked_tracks = db.load_liked_tracks();
        let playlists = db.load_playlists();
        let disk_cache = AudioDiskCache::new(db.data_dir(), config.offline_cache_max_mb);
        Self::spawn_with_state(db, config, profile, liked_tracks, playlists, disk_cache)
    }

    pub fn spawn_with_state(
        db: LocalDb,
        config: AppConfig,
        profile: Option<UserProfile>,
        liked_tracks: Vec<Track>,
        playlists: Vec<Playlist>,
        disk_cache: AudioDiskCache,
    ) -> anyhow::Result<CoreHandle> {
        let oauth_token = CredentialStore::load_oauth_token();

        let sc = SoundCloudClient::new(
            config.cached_client_id.clone(),
            oauth_token,
            config.proxy_url.as_deref(),
        )?;
        let rt_handle = tokio::runtime::Handle::current();

        let audio = match AudioEngine::spawn(
            rt_handle,
            sc.http_client().clone(),
            config.volume,
            config.output_device.clone(),
            config.equalizer.clone(),
        ) {
            Ok(engine) => Some(engine),
            Err(err) => {
                warn!("Audio output device unavailable at startup ({err}); running without audio sink");
                None
            }
        };

        let (controller, handle) = Self::new(
            db,
            config,
            profile,
            liked_tracks,
            playlists,
            disk_cache,
            (sc, audio),
        );
        tokio::spawn(controller.run_loop());
        Ok(handle)
    }

    fn new(
        db: LocalDb,
        config: AppConfig,
        profile: Option<UserProfile>,
        liked_tracks: Vec<Track>,
        playlists: Vec<Playlist>,
        disk_cache: AudioDiskCache,
        services: (SoundCloudClient, Option<AudioEngine>),
    ) -> (Self, CoreHandle) {
        let (sc, audio) = services;
        let liked_ids = liked_tracks.iter().map(|t| t.id).collect();
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
        let (bg_tx, bg_rx) = mpsc::unbounded_channel();
        let (event_tx, _) = broadcast::channel(128);
        let shutdown_notify = Arc::new(Notify::new());

        let rng_seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos() as u64;

        let favorite_artists = db.load_favorite_artists();
        let local_only_likes = db.load_local_only_likes();
        let local_removed_like_ids: HashSet<u64> =
            db.load_local_removed_like_ids().into_iter().collect();

        let bass_level = audio
            .as_ref()
            .map(|a| a.telemetry().bass_level.clone())
            .unwrap_or_else(|| Arc::new(AtomicU32::new(0)));

        let prefs = db.preferences(profile.as_ref().map_or(0, |p| p.id));
        let mut playlists = playlists;
        for p in &mut playlists {
            prefs.apply_order(p);
        }
        let controller = Self {
            #[cfg(windows)]
            monitor: None,
            prefs,
            meter: Default::default(),
            manual_count: 0,
            discord_active: false,
            manual_duck: false,
            db,
            config,
            sc,
            disk_cache,
            audio,
            profile,
            syncing: false,
            signing_in: false,
            checking: false,
            intent: 0,
            search_id: 0,
            artist_request: 0,
            original_order: Vec::new(),
            config_dirty: false,
            liked_ids,
            liked_tracks,
            local_only_likes,
            local_removed_like_ids,
            playlists,
            favorite_artists,
            wave_tracks: Vec::new(),
            queue: Vec::new(),
            queue_index: 0,
            status: PlaybackStatus::Stopped,
            shuffle: false,
            repeat: RepeatMode::Off,
            preview_ms: None,
            retry_position_ms: None,
            playback_gen: 0,
            preparing: None,
            preload: None,
            station_pending: false,
            station_attempted: false,
            pause_when_ready: false,
            crossfade_triggered_gen: 0,
            track_started_at: Instant::now(),
            last_seek_at: None,
            rng_seed,
            cmd_rx,
            bg_tx,
            bg_rx,
            event_tx: event_tx.clone(),
            shutdown_notify: shutdown_notify.clone(),
        };

        (
            controller,
            CoreHandle {
                cmd_tx,
                event_tx,
                shutdown_notify,
                bass_level,
            },
        )
    }

    async fn run_loop(mut self) {
        self.sc
            .bind_account(self.profile.as_ref().map(|p| p.id))
            .await;
        let mut check_session = tokio::time::interval_at(
            tokio::time::Instant::now() + Duration::from_secs(3 * 3600),
            Duration::from_secs(3 * 3600),
        );
        check_session.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut flush = tokio::time::interval(Duration::from_millis(400));
        let mut pos_sync_tick = tokio::time::interval(Duration::from_millis(500));
        pos_sync_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

        loop {
            let finished_notify = self
                .audio
                .as_ref()
                .map(|a| a.telemetry().track_finished_notify.clone())
                .unwrap_or_default();
            tokio::select! {
                _ = flush.tick() => self.maintain_audio_settings(),
                _=check_session.tick(), if self.profile.is_some() && !self.syncing && !self.signing_in && !self.checking => {
                    let sc=self.sc.clone();
                    let tx=self.bg_tx.clone();
                    self.checking=true;
                    tokio::spawn(async move {
                        let _=tx.send(BgResult::SessionChecked(sc.get_me().await));
                    });
                }
                Some(cmd) = self.cmd_rx.recv() => {
                    if self.handle_command(cmd).await {
                        break;
                    }
                }
                Some(bg) = self.bg_rx.recv() => {
                    self.handle_bg_result(bg).await;
                }
                _ = finished_notify.notified() => {
                    self.capture_time(true);
                    self.handle_audio_notification().await;
                }
                _ = pos_sync_tick.tick(), if self.status == PlaybackStatus::Playing => {
                    self.capture_time(false);
                    let recently_seeked = self
                        .last_seek_at
                        .is_some_and(|t| t.elapsed() < Duration::from_millis(450));
                    if !recently_seeked {
                        if let Some(audio) = &self.audio {
                            let real_ms = audio.telemetry().position_ms.load(Ordering::Relaxed);
                            let _ = self.event_tx.send(CoreEvent::PositionSync(real_ms));

                            let cf_ms=u64::from(self.config.crossfade_secs.min(5))*1000;
                            let duration=self.playback_duration_ms();
                            let remaining=duration.saturating_sub(real_ms);
                            if duration>cf_ms+4000 && real_ms>2000 && remaining<=cf_ms+10_000 {
                                self.preload_next();
                                if cf_ms>0 && self.crossfade_triggered_gen!=self.playback_gen
                                    && self.track_started_at.elapsed()>=Duration::from_secs(5)
                                    && remaining<=cf_ms && self.preload.as_mut().is_some_and(|p|p.ready()){
                                    self.crossfade_triggered_gen=self.playback_gen;
                                    self.advance_next_with_crossfade(false,remaining as u32).await;
                                }
                            }
                        }
                    }
                }
            }
        }

        if let Some(audio) = &self.audio {
            audio.shutdown();
        }
        self.flush_settings();
        self.shutdown_notify.notify_one();
        info!("CoreController shut down cleanly");
    }

    fn maintain_audio_settings(&mut self) {
        #[cfg(windows)]
        {
            let active = if self.config.discord_duck && self.status == PlaybackStatus::Playing {
                self.monitor
                    .get_or_insert_with(scpulse_os::duck::Monitor::start)
                    .active()
            } else {
                self.monitor = None;
                false
            };
            if active != self.discord_active {
                self.discord_active = active;
                self.update_duck();
            }
        }
        self.flush_settings();
        if self
            .audio
            .as_ref()
            .is_some_and(|a| a.telemetry().device_fallback.swap(false, Ordering::AcqRel))
        {
            let _ = self.event_tx.send(CoreEvent::Notice(
                "Выбранное устройство недоступно. Проверьте системный аудиовыход.".into(),
            ));
        }
    }

    async fn handle_audio_notification(&mut self) {
        if matches!(
            self.status,
            PlaybackStatus::Playing | PlaybackStatus::Paused
        ) && self
            .audio
            .as_ref()
            .is_some_and(|a| a.telemetry().seek_failed.swap(false, Ordering::AcqRel))
        {
            self.stop_playback();
            let _=self.event_tx.send(CoreEvent::Error("Не удалось продолжить воспроизведение после перемотки. Нажмите ▶ для повторного запуска.".into()));
        } else {
            self.on_track_finished().await;
        }
    }

    fn flush_settings(&mut self) {
        if self.config_dirty {
            if let Err(e) = self.db.save_config(&self.config) {
                warn!("Settings: {e}");
            }
            self.config_dirty = false;
        }
    }

    /// Returns `true` when `Shutdown` was requested.
    async fn handle_command(&mut self, cmd: PlayerCommand) -> bool {
        self.capture_time(matches!(
            &cmd,
            PlayerCommand::Pause
                | PlayerCommand::TogglePlayPause
                | PlayerCommand::Report(_)
                | PlayerCommand::Shutdown
                | PlayerCommand::Logout
                | PlayerCommand::Stop
                | PlayerCommand::Previous
                | PlayerCommand::Next
                | PlayerCommand::PlayQueue { .. }
                | PlayerCommand::JumpTo(_)
        ));
        if matches!(
            &cmd,
            PlayerCommand::PlayQueue { .. }
                | PlayerCommand::JumpTo(_)
                | PlayerCommand::Stop
                | PlayerCommand::Next
                | PlayerCommand::Previous
                | PlayerCommand::StartMyWave { .. }
                | PlayerCommand::PlayGenreMix { .. }
                | PlayerCommand::Similar { .. }
                | PlayerCommand::ResolveUrl(_)
        ) {
            self.intent = self.intent.wrapping_add(1);
        }
        let intent = self.intent;
        match cmd {
            PlayerCommand::LoadPreferences => self.announce_preferences(),
            PlayerCommand::Report(period) => self.request_report(period),
            PlayerCommand::ToggleBlockTrack(id, name) => self.change_block(Some(id), None, name),
            PlayerCommand::ToggleBlockArtist(id, name) => self.change_block(None, id, name),
            PlayerCommand::MoveTrack {
                playlist,
                from,
                to,
                id,
            } => self.move_track(playlist, from, to, id),
            PlayerCommand::Similar {
                seeds,
                artist,
                title,
            } => self.similar(seeds, artist, title),
            PlayerCommand::ToggleDuck => {
                self.manual_duck = !self.manual_duck;
                self.update_duck();
                let _ = self.event_tx.send(CoreEvent::Notice(format!(
                    "Громкость · {:.0}%",
                    self.effective_volume() * 100.
                )));
            }

            PlayerCommand::JumpTo(index) => {
                if index < self.queue.len() {
                    self.queue_index = index;
                    self.start_current_track().await;
                }
            }
            PlayerCommand::PlayQueue {
                tracks,
                start_index,
            } => {
                if tracks.is_empty() {
                    return false;
                }
                self.replace_queue(tracks, start_index);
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
                    self.emit_snapshot();
                }
                PlaybackStatus::Buffering => {
                    self.pause_when_ready = !self.pause_when_ready;
                    if let Some(a) = &self.audio {
                        if self.pause_when_ready {
                            a.pause()
                        } else {
                            a.resume()
                        }
                    }
                }
                PlaybackStatus::Stopped if !self.queue.is_empty() => {
                    self.start_current_track().await;
                }
                _ => {}
            },
            PlayerCommand::Pause => {
                if self.status == PlaybackStatus::Buffering {
                    self.pause_when_ready = true;
                    if let Some(a) = &self.audio {
                        a.pause();
                    }
                }
                if self.status == PlaybackStatus::Playing {
                    if let Some(a) = &self.audio {
                        a.pause();
                    }
                    self.status = PlaybackStatus::Paused;
                    self.emit_snapshot();
                }
            }
            PlayerCommand::Resume => {
                if self.status == PlaybackStatus::Buffering {
                    self.pause_when_ready = false;
                    if let Some(a) = &self.audio {
                        a.resume();
                    }
                }
                if self.status == PlaybackStatus::Paused {
                    if let Some(a) = &self.audio {
                        a.resume();
                    }
                    self.status = PlaybackStatus::Playing;
                    self.emit_snapshot();
                }
            }
            PlayerCommand::Stop => self.stop_playback(),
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
                    self.queue_index = self.queue.len().saturating_sub(1);
                    self.start_current_track().await;
                }
            }
            PlayerCommand::Seek(target_ms) => {
                if !matches!(
                    self.status,
                    PlaybackStatus::Playing | PlaybackStatus::Paused
                ) {
                    return false;
                }
                self.preload = None;
                self.last_seek_at = Some(Instant::now());
                self.meter.position = target_ms;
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
            PlayerCommand::SetEqualizer(eq) => {
                self.config.equalizer = eq;
                if let Some(audio) = &self.audio {
                    audio.set_equalizer(&self.config.equalizer);
                }
                self.config_dirty = true;
                let _ = self
                    .event_tx
                    .send(CoreEvent::ConfigUpdated(Box::new(self.config.clone())));
            }
            PlayerCommand::SetShuffle(enabled) => {
                self.preload = None;
                self.change_shuffle(enabled);
                self.emit_snapshot();
            }
            PlayerCommand::SetRepeat(mode) => {
                self.preload = None;
                self.repeat = mode;
                self.emit_snapshot();
            }
            PlayerCommand::ToggleLikeCurrent => {
                self.toggle_like_current_track().await;
            }
            PlayerCommand::ToggleLikeTrack(track) => {
                self.toggle_like_track(*track).await;
            }
            PlayerCommand::LoginWithWebView => self.begin_login(None),
            PlayerCommand::SetOAuthToken(token) => self.begin_login(Some(token)),
            PlayerCommand::Logout => self.logout().await,
            PlayerCommand::SyncAccount => {
                self.spawn_sync_account();
            }
            PlayerCommand::Search(query) => {
                self.search_id += 1;
                let search_id = self.search_id;
                let sc = self.sc.clone();
                let bg_tx = self.bg_tx.clone();
                tokio::spawn(async move {
                    let res = sc.search_tracks(&query, 30).await;
                    let client_id = sc.current_client_id().await;
                    let _ = bg_tx.send(BgResult::SearchFinished {
                        intent,
                        search_id,
                        query,
                        res,
                        client_id,
                        auto_play: false,
                        first_id: None,
                    });
                });
            }
            PlayerCommand::PreviewMixes(queries) => {
                let sc = self.sc.clone();
                let events = self.event_tx.clone();
                let prefs = Arc::new(scpulse_core::Preferences {
                    tracks: self.prefs.tracks.clone(),
                    artists: self.prefs.artists.clone(),
                    names: self.prefs.names.clone(),
                    ..Default::default()
                });
                tokio::spawn(async move {
                    // Limit background lookups so interactive searches stay responsive.
                    for batch in queries.chunks(3) {
                        let mut requests = tokio::task::JoinSet::new();
                        for query in batch.iter().cloned() {
                            let sc = sc.clone();
                            let events = events.clone();
                            let prefs = prefs.clone();
                            requests.spawn(async move {
                                let cover = sc.genre_mix(&query).await.ok().and_then(|tracks| {
                                    tracks
                                        .into_iter()
                                        .filter(|t| prefs.allows(t))
                                        .find_map(|t| t.artwork_url.map(|url| (t.id, url)))
                                });
                                let _ = events.send(CoreEvent::MixPreview { query, cover });
                            });
                        }
                        while requests.join_next().await.is_some() {}
                    }
                });
            }
            PlayerCommand::PlayGenreMix {
                title,
                query,
                first_id,
            } => {
                self.search_id += 1;
                let search_id = self.search_id;
                let sc = self.sc.clone();
                let bg_tx = self.bg_tx.clone();
                tokio::spawn(async move {
                    let res = sc.genre_mix(&query).await;
                    let client_id = sc.current_client_id().await;
                    let _ = bg_tx.send(BgResult::SearchFinished {
                        intent,
                        search_id,
                        query: title,
                        res,
                        client_id,
                        auto_play: true,
                        first_id,
                    });
                });
            }
            PlayerCommand::ResolveUrl(url) => {
                let sc = self.sc.clone();
                let bg_tx = self.bg_tx.clone();
                tokio::spawn(async move {
                    let res = sc.resolve_url(&url).await;
                    let client_id = sc.current_client_id().await;
                    let _ = bg_tx.send(BgResult::ResolveUrlFinished {
                        intent,
                        res,
                        client_id,
                    });
                });
            }
            PlayerCommand::OpenArtist {
                artist_id,
                artist_name,
                track_permalink_url,
            } => {
                self.artist_request += 1;
                let artist_request = self.artist_request;
                let sc = self.sc.clone();
                let bg_tx = self.bg_tx.clone();
                tokio::spawn(async move {
                    let res = sc
                        .get_artist_profile(artist_id, &artist_name, track_permalink_url.as_deref())
                        .await;
                    let client_id = sc.current_client_id().await;
                    let _ = bg_tx.send(BgResult::ArtistLoaded {
                        artist_request,
                        res,
                        client_id,
                    });
                });
            }
            PlayerCommand::ToggleFavoriteArtist(artist) => {
                let artist = *artist;
                if let Some(pos) = self.favorite_artists.iter().position(|a| a.id == artist.id) {
                    let removed = self.favorite_artists.remove(pos);
                    let _ = self.db.save_favorite_artists(&self.favorite_artists);
                    let _ = self.event_tx.send(CoreEvent::FavoriteArtistsUpdated(
                        self.favorite_artists.clone(),
                    ));
                    let _ = self.event_tx.send(CoreEvent::Notice(format!(
                        "{} удалён из избранных артистов",
                        removed.username
                    )));
                } else {
                    let name = artist.username.clone();
                    self.favorite_artists.insert(0, artist);
                    let _ = self.db.save_favorite_artists(&self.favorite_artists);
                    let _ = self.event_tx.send(CoreEvent::FavoriteArtistsUpdated(
                        self.favorite_artists.clone(),
                    ));
                    let _ = self.event_tx.send(CoreEvent::Notice(format!(
                        "{name} добавлен в избранные артисты"
                    )));
                }
            }
            PlayerCommand::StartMyWave { refresh } => {
                if !refresh && !self.wave_tracks.is_empty() {
                    self.replace_queue(self.wave_tracks.clone(), 0);
                    self.manual_count = 0;
                    self.start_current_track().await;
                } else {
                    self.spawn_generate_wave(true);
                }
            }
            PlayerCommand::SetOutputDevice(dev) => {
                self.config.output_device = dev.clone();
                let _ = self.db.save_config(&self.config);
                if let Some(audio) = &self.audio {
                    audio.set_output_device(dev);
                } else {
                    self.audio = AudioEngine::spawn(
                        tokio::runtime::Handle::current(),
                        self.sc.http_client().clone(),
                        self.effective_volume(),
                        dev,
                        self.config.equalizer.clone(),
                    )
                    .ok();
                    if self.audio.is_none() {
                        let _ = self
                            .event_tx
                            .send(CoreEvent::Error("Не удалось открыть аудиовыход".into()));
                    }
                }
                let _ = self
                    .event_tx
                    .send(CoreEvent::ConfigUpdated(Box::new(self.config.clone())));
            }
            PlayerCommand::SetAutostart(enabled) => {
                if let Err(err) = scpulse_os::autostart::set_autostart_enabled(enabled) {
                    let _ = self
                        .event_tx
                        .send(CoreEvent::Error(format!("Autostart error: {err}")));
                } else {
                    self.config.autostart_minimized = enabled;
                    let _ = self.db.save_config(&self.config);
                }
                let _ = self
                    .event_tx
                    .send(CoreEvent::ConfigUpdated(Box::new(self.config.clone())));
            }
            PlayerCommand::UpdateConfig(updated) => {
                // CoreController is the single owner of AppConfig; preserve controller-managed fields.
                if self.config.proxy_url != updated.proxy_url {
                    match self.sc.with_proxy(updated.proxy_url.as_deref()) {
                        Ok(sc) => {
                            self.sc = sc;
                            self.config.proxy_url = updated.proxy_url;
                            self.preload = None;
                            if let Some(a) = &self.audio {
                                a.update_http(self.sc.http_client().clone());
                            }
                        }
                        Err(_) => {
                            let _ = self.event_tx.send(CoreEvent::Error(
                                "Некорректный адрес прокси. Сохранены прежние настройки.".into(),
                            ));
                        }
                    }
                }
                if self.config.offline_cache_max_mb != updated.offline_cache_max_mb {
                    self.disk_cache.set_limit(updated.offline_cache_max_mb);
                    let _ = self.event_tx.send(CoreEvent::AudioCacheSizeUpdated(
                        self.disk_cache.total_size_bytes(),
                    ));
                }
                if self.config.offline_cache_enabled != updated.offline_cache_enabled {
                    self.preload = None;
                }
                self.config.appearance = updated.appearance;
                self.config.karaoke = updated.karaoke;
                self.config.discord_duck = updated.discord_duck;
                #[cfg(windows)]
                if !updated.discord_duck {
                    self.monitor = None;
                }
                if !updated.discord_duck && self.discord_active {
                    self.discord_active = false;
                    self.update_duck();
                }
                self.config.autoplay_station = updated.autoplay_station;
                self.config.osd_enabled = updated.osd_enabled;
                self.config.osd_corner = updated.osd_corner;
                let discord_changed =
                    self.config.discord_rpc_enabled != updated.discord_rpc_enabled;
                self.config.discord_rpc_enabled = updated.discord_rpc_enabled;
                self.config.offline_cache_enabled = updated.offline_cache_enabled;
                self.config.offline_cache_max_mb = updated.offline_cache_max_mb;
                self.config.winter_mode = updated.winter_mode;
                self.config.fullscreen_visualizer = updated.fullscreen_visualizer;
                self.config.crossfade_secs = updated.crossfade_secs.min(5);
                if let Err(err) = self.db.save_config(&self.config) {
                    warn!("Failed to persist updated config: {err}");
                }
                let _ = self
                    .event_tx
                    .send(CoreEvent::ConfigUpdated(Box::new(self.config.clone())));
                if discord_changed {
                    self.emit_snapshot();
                }
            }
            PlayerCommand::OpenExternalUrl(url) => {
                if let Err(err) = scpulse_os::open_url_in_system_browser(&url) {
                    warn!("Failed to open external URL: {err}");
                    let _ = self
                        .event_tx
                        .send(CoreEvent::Error(format!("Browser launch error: {err}")));
                }
            }
            PlayerCommand::ClearAudioCache => {
                self.preload = None;
                let _ = self.disk_cache.clear_all();
                let remaining = self.disk_cache.total_size_bytes();
                let _ = self.event_tx.send(CoreEvent::Notice(
                    if remaining == 0 {
                        "Аудиокэш очищен"
                    } else {
                        "Не все файлы кэша удалось удалить"
                    }
                    .into(),
                ));
                let _ = self
                    .event_tx
                    .send(CoreEvent::AudioCacheSizeUpdated(remaining));
            }
            PlayerCommand::Shutdown => return true,
        }
        false
    }

    fn persist_client_id_value(&mut self, cid: Option<String>) {
        if let Some(cid) = cid {
            if self.config.cached_client_id.as_deref() != Some(cid.as_str()) {
                self.config.cached_client_id = Some(cid);
                let _ = self.db.save_config(&self.config);
            }
        }
    }

    async fn persist_client_id_if_changed(&mut self) {
        let cid = self.sc.current_client_id().await;
        self.persist_client_id_value(cid);
    }

    fn emit_queue(&self) {
        let _ = self
            .event_tx
            .send(CoreEvent::QueueUpdated(self.queue.clone()));
    }

    fn playback_duration_ms(&self) -> u64 {
        self.preview_ms.unwrap_or_else(|| {
            self.queue
                .get(self.queue_index)
                .map_or(0, |t| t.duration_ms)
        })
    }

    fn emit_snapshot(&self) {
        let position_ms = self
            .audio
            .as_ref()
            .map_or(0, |a| a.telemetry().position_ms.load(Ordering::Relaxed));

        let snapshot = PlayerSnapshot {
            status: self.status,
            current_track: self.queue.get(self.queue_index).cloned().map(|mut track| {
                track.duration_ms = self.playback_duration_ms();
                track
            }),
            position_ms,
            volume: self.config.volume,
            ducked: self.manual_duck || self.discord_active,
            shuffle: self.shuffle,
            repeat: self.repeat,
            queue_index: self.queue_index,
        };
        let _ = self
            .event_tx
            .send(CoreEvent::StateChanged(Box::new(snapshot)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(name: &str) -> (CoreController, CoreHandle, Track, std::path::PathBuf) {
        let dir =
            std::env::temp_dir().join(format!("scpulse-controller-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = LocalDb::open_at(dir.join("test.redb"), dir.clone()).unwrap();
        let cache = AudioDiskCache::new(&dir, 50);
        let sc = SoundCloudClient::new(None, None, None).unwrap();
        let (player, handle) = CoreController::new(
            db,
            AppConfig::default(),
            None,
            vec![],
            vec![],
            cache,
            (sc, None),
        );

        let t = Track {
            id: 1,
            title: "test".into(),
            artist: "test".into(),
            artist_id: None,
            duration_ms: 30000,
            playback_count: None,
            artwork_url: None,
            waveform_url: None,
            permalink_url: String::new(),
            liked: false,
            track_authorization: None,
            transcodings: vec![],
        };
        (player, handle, t, dir)
    }

    #[tokio::test]
    async fn local_favorites_survive_import_without_a_token() {
        let (mut player, _handle, t, dir) = fixture("favorites");
        let profile = UserProfile {
            id: 17,
            username: "test".into(),
            permalink: "user".into(),
            avatar_url: None,
        };
        player.install_profile(profile.clone());
        player.wave_tracks.push(t.clone());
        player.toggle_like_track(t.clone()).await;
        assert_eq!(player.db.load_local_only_likes()[0].id, 1);
        let remote = Track {
            id: 2,
            liked: true,
            ..t.clone()
        };
        let sync = || BgResult::SyncCompleted {
            profile: Ok(profile.clone()),
            likes: Some(Ok(vec![remote.clone()])),
            playlists: None,
            stream_feed: None,
            followings: None,
            client_id: None,
        };
        player.handle_bg_result(sync()).await;
        assert_eq!(player.liked_ids, HashSet::from([1, 2]));
        player.toggle_like_track(remote.clone()).await;
        player.handle_bg_result(sync()).await;
        assert_eq!(player.liked_ids, HashSet::from([1]));
        assert_eq!(player.db.load_local_removed_like_ids(), vec![2]);
        assert_eq!(player.db.load_liked_tracks().len(), 1);
        drop(player);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn personal_queue_duck_and_block_rules() {
        let (mut player, _handle, t, dir) = fixture("personal");
        let other = Track {
            id: 2,
            artist_id: Some(87),
            ..t.clone()
        };
        let mut repeated = t.clone();
        repeated.title = "second".into();
        player.replace_queue(vec![t.clone(), other.clone(), repeated], 2);
        player.move_track(None, 0, 2, 1);
        assert_eq!(player.queue_index, 1);
        assert_eq!(player.queue[1].title, "second");
        player.change_shuffle(true);
        player.move_track(None, 0, 2, 1);
        assert_eq!(player.queue_index, 2);
        player.change_shuffle(false);
        assert_eq!(player.queue[player.queue_index].title, "second");
        player.change_block(None, Some(87), "ignored".into());
        assert_eq!(player.queue.len(), 3);
        assert!(!player.db.preferences(0).allows(&other));
        assert!(player.db.preferences(42).allows(&other));
        player.replace_queue(vec![t, other.clone()], 0);
        player.manual_count = 0;
        player.change_block(None, Some(87), "ignored".into());
        player.change_block(Some(2), None, "track".into());
        assert_eq!(player.queue.len(), 1);
        player.apply_volume(0.65);
        player.handle_command(PlayerCommand::ToggleDuck).await;
        assert_eq!(player.effective_volume(), 0.1);
        player.discord_active = true;
        player.handle_command(PlayerCommand::ToggleDuck).await;
        assert_eq!(player.effective_volume(), 0.1);
        player.discord_active = false;
        assert_eq!(player.effective_volume(), 0.65);
        player.apply_volume(0.04);
        player.handle_command(PlayerCommand::ToggleDuck).await;
        assert_eq!(player.effective_volume(), 0.04);
        drop(player);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn local_order_and_daily_totals_survive_reloads() {
        let (mut player, _handle, t, dir) = fixture("daily");
        let other = Track { id: 2, ..t.clone() };
        let mut playlist = Playlist {
            id: 5,
            title: "list".into(),
            last_modified: None,
            author: "author".into(),
            track_count: 3,
            artwork_url: None,
            permalink_url: String::new(),
            tracks: vec![t.clone(), other.clone(), t.clone()],
        };
        player.playlists.push(playlist.clone());
        player.move_track(Some(5), 1, 0, 2);
        playlist.tracks.push(Track { id: 3, ..t.clone() });
        player.db.preferences(0).apply_order(&mut playlist);
        assert_eq!(
            playlist.tracks.iter().map(|t| t.id).collect::<Vec<_>>(),
            [2, 1, 1, 3]
        );
        let day = scpulse_core::today();
        player.db.listen((0, day, t.id), &t, 1250, true).unwrap();
        player.db.listen((0, day, t.id), &t, 300, false).unwrap();
        player
            .db
            .listen((0, day - 1, t.id), &t, 9000, true)
            .unwrap();
        player.db.listen((1, day, t.id), &t, 9000, true).unwrap();
        let data = player.db.report(0, scpulse_core::Period::Day).unwrap();
        assert_eq!(
            (data.plays, data.unique, data.ms, data.days),
            (1, 1, 1550, 1)
        );
        assert_eq!(data.months.iter().sum::<u64>(), 1550);
        drop(player);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn stale_wave_cannot_replace_selection_and_shuffle_restores_order() {
        let (mut player, _handle, t, dir) = fixture("shuffle");
        let intent = player.intent;
        let tracks = (1..=8).map(|id| Track { id, ..t.clone() }).collect();
        player
            .handle_command(PlayerCommand::PlayQueue {
                tracks,
                start_index: 3,
            })
            .await;
        player
            .handle_bg_result(BgResult::WaveGenerated {
                intent,
                auto_start: true,
                res: Ok(vec![t]),
                client_id: None,
            })
            .await;
        player.change_shuffle(true);
        assert_eq!(player.queue[0].id, 4);
        player.queue_index = 2;
        let selected = player.queue[2].id;
        player.change_shuffle(false);
        assert_eq!(player.queue[player.queue_index].id, selected);
        assert!(player.queue.iter().map(|t| t.id).eq(1..=8));
        drop(player);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn no_device_and_stale_ack_never_start_playback() {
        let (mut player, handle, t, dir) = fixture("audio");
        let mut events = handle.subscribe();
        player
            .handle_command(PlayerCommand::PlayQueue {
                tracks: vec![t.clone(), Track { id: 2, ..t }],
                start_index: 0,
            })
            .await;
        assert_eq!(player.status, PlaybackStatus::Stopped);
        let mut error = false;
        while let Ok(event) = events.try_recv() {
            assert!(!matches!(event, CoreEvent::TrackStarted(_)));
            error |= matches!(event, CoreEvent::Error(_));
        }
        assert!(error);
        for err in [
            playback::PreparationError::Other("offline".into()),
            playback::PreparationError::RateLimited,
        ] {
            player.status = PlaybackStatus::Buffering;
            player.play_ready(player.playback_gen, 0, Err(err));
            assert_eq!(player.status, PlaybackStatus::Stopped);
            assert_eq!(player.queue_index, 0);
            assert_eq!(player.queue.len(), 2);
        }
        let old = player.playback_gen;
        player.handle_command(PlayerCommand::Stop).await;
        player.audio_started(old, Ok(()));
        assert_eq!(player.status, PlaybackStatus::Stopped);
        assert!(player.db.load_history().is_empty());
        drop(player);
        let _ = std::fs::remove_dir_all(dir);
    }
}
