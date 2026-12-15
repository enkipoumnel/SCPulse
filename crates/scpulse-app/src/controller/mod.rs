use scpulse_audio::{AudioDiskCache, AudioEngine};
use scpulse_core::{
    AppConfig, ArtistProfile, CoreEvent, CredentialStore, FavoriteArtist, LocalDb, PlaybackStatus,
    PlayerCommand, PlayerSnapshot, Playlist, RepeatMode, Track, UserProfile,
};
use scpulse_sc::{
    clear_persistent_auth_profile, login_via_temporary_webview, refresh_oauth_token_silently,
    solve_datadome_captcha_in_window, ResolvedResource, SoundCloudClient, USER_AGENT,
};
use std::collections::HashSet;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::{broadcast, mpsc, Notify};
use tracing::{info, warn};

mod likes;
mod playback;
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
    CaptchaSolved {
        res: Result<String, scpulse_sc::WebViewAuthError>,
        retry_like: Option<(u64, bool)>,
    },
    WebViewLoginFinished(Result<String, scpulse_sc::WebViewAuthError>),
    SyncCompleted {
        profile: Result<UserProfile, scpulse_sc::ScError>,
        likes: Option<Result<Vec<Track>, scpulse_sc::ScError>>,
        playlists: Option<Result<Vec<Playlist>, scpulse_sc::ScError>>,
        stream_feed: Option<Result<Vec<Track>, scpulse_sc::ScError>>,
        followings: Option<Result<Vec<FavoriteArtist>, scpulse_sc::ScError>>,
        client_id: Option<String>,
    },
    WaveGenerated {
        res: Result<Vec<Track>, scpulse_sc::ScError>,
        auto_start: bool,
        client_id: Option<String>,
    },
    SearchFinished {
        query: String,
        res: Result<Vec<Track>, scpulse_sc::ScError>,
        client_id: Option<String>,
        auto_play: bool,
    },
    ResolveUrlFinished {
        res: Result<ResolvedResource, scpulse_sc::ScError>,
        client_id: Option<String>,
    },
    ArtistLoaded {
        res: Result<ArtistProfile, scpulse_sc::ScError>,
        client_id: Option<String>,
    },
    RetrySkipTrack {
        generation: u64,
    },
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
    consecutive_errors: u8,
    playback_gen: u64,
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
        let liked_ids: HashSet<u64> = liked_tracks.iter().map(|t| t.id).collect();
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
            disk_cache.clone(),
            config.equalizer.clone(),
        ) {
            Ok(engine) => Some(engine),
            Err(err) => {
                warn!("Audio output device unavailable at startup ({err}); running without audio sink");
                None
            }
        };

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

        let controller = Self {
            db,
            config,
            sc,
            disk_cache,
            audio,
            profile,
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
            consecutive_errors: 0,
            playback_gen: 0,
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

        tokio::spawn(controller.run_loop());

        Ok(CoreHandle {
            cmd_tx,
            event_tx,
            shutdown_notify,
            bass_level,
        })
    }

    async fn run_loop(mut self) {
        let finished_notify = self
            .audio
            .as_ref()
            .map(|a| a.telemetry().track_finished_notify.clone())
            .unwrap_or_else(|| Arc::new(Notify::new()));

        let mut pos_sync_tick = tokio::time::interval(Duration::from_millis(500));
        pos_sync_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

        loop {
            tokio::select! {
                Some(cmd) = self.cmd_rx.recv() => {
                    if self.handle_command(cmd).await {
                        break;
                    }
                }
                Some(bg) = self.bg_rx.recv() => {
                    self.handle_bg_result(bg).await;
                }
                _ = finished_notify.notified() => {
                    self.on_track_finished().await;
                }
                _ = pos_sync_tick.tick(), if self.status == PlaybackStatus::Playing => {
                    let recently_seeked = self
                        .last_seek_at
                        .is_some_and(|t| t.elapsed() < Duration::from_millis(450));
                    if !recently_seeked {
                        if let Some(audio) = &self.audio {
                            let real_ms = audio.telemetry().position_ms.load(Ordering::Relaxed);
                            let _ = self.event_tx.send(CoreEvent::PositionSync(real_ms));

                            // Trigger smooth equal-power crossfade `crossfade_secs` before track end.
                            // Guard with `track_started_at.elapsed() >= 5s` so the outgoing track's
                            // final position_ms during HLS probe can NEVER false-trigger a second crossfade!
                            let cf_secs = self.config.crossfade_secs.min(5);
                            if cf_secs > 0
                                && self.crossfade_triggered_gen != self.playback_gen
                                && self.track_started_at.elapsed() >= Duration::from_secs(5)
                            {
                                let cf_ms = (cf_secs as u64) * 1000;
                                let cur_dur = self
                                    .queue
                                    .get(self.queue_index)
                                    .map(|t| t.duration_ms)
                                    .unwrap_or(0);
                                if cur_dur > cf_ms + 4_000
                                    && real_ms > 2_000
                                    && cur_dur.saturating_sub(real_ms) <= cf_ms
                                {
                                    self.crossfade_triggered_gen = self.playback_gen;
                                    if self.repeat == RepeatMode::One {
                                        self.start_current_track_with_crossfade(cf_ms as u32).await;
                                    } else {
                                        self.advance_next_with_crossfade(false, cf_ms as u32).await;
                                    }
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
        self.shutdown_notify.notify_waiters();
        info!("CoreController shut down cleanly");
    }

    /// Returns `true` when `Shutdown` was requested.
    async fn handle_command(&mut self, cmd: PlayerCommand) -> bool {
        match cmd {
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
                self.emit_queue();
                self.queue_index = start_index.min(self.queue.len().saturating_sub(1));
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
                    self.queue_index = self.queue.len().saturating_sub(1);
                    self.start_current_track().await;
                }
            }
            PlayerCommand::Seek(target_ms) => {
                self.last_seek_at = Some(Instant::now());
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
                let _ = self.db.save_config(&self.config);
                let _ = self
                    .event_tx
                    .send(CoreEvent::ConfigUpdated(Box::new(self.config.clone())));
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
                let proxy = self.config.proxy_url.clone();
                let bg_tx = self.bg_tx.clone();
                tokio::spawn(async move {
                    let res =
                        solve_datadome_captcha_in_window(&url, USER_AGENT, proxy.as_deref()).await;
                    let _ = bg_tx.send(BgResult::CaptchaSolved { res, retry_like });
                });
            }
            PlayerCommand::LoginWithWebView => {
                let proxy = self.config.proxy_url.clone();
                let bg_tx = self.bg_tx.clone();
                tokio::spawn(async move {
                    let res = login_via_temporary_webview(proxy.as_deref()).await;
                    let _ = bg_tx.send(BgResult::WebViewLoginFinished(res));
                });
            }
            PlayerCommand::SetOAuthToken(token) => {
                if let Err(err) = CredentialStore::save_oauth_token(&token) {
                    warn!("Could not persist token in Credential Manager: {err}");
                }
                self.sc.set_oauth_token(Some(token)).await;
                self.spawn_sync_account();
            }
            PlayerCommand::Logout => {
                let _ = CredentialStore::delete_oauth_token();
                clear_persistent_auth_profile();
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
                self.spawn_sync_account();
            }
            PlayerCommand::Search(query) => {
                let sc = self.sc.clone();
                let bg_tx = self.bg_tx.clone();
                tokio::spawn(async move {
                    let res = sc.search_tracks(&query, 30).await;
                    let client_id = sc.current_client_id().await;
                    let _ = bg_tx.send(BgResult::SearchFinished {
                        query,
                        res,
                        client_id,
                        auto_play: false,
                    });
                });
            }
            PlayerCommand::PlayGenreMix { title, query } => {
                let sc = self.sc.clone();
                let bg_tx = self.bg_tx.clone();
                tokio::spawn(async move {
                    let mut res = sc.search_tracks(&query, 30).await;
                    if let Ok(ref tracks) = res {
                        if tracks.is_empty() {
                            if let Some(first_word) = query.split_whitespace().next() {
                                res = sc.search_tracks(first_word, 30).await;
                            }
                        }
                    }
                    let client_id = sc.current_client_id().await;
                    let _ = bg_tx.send(BgResult::SearchFinished {
                        query: title,
                        res,
                        client_id,
                        auto_play: true,
                    });
                });
            }
            PlayerCommand::ResolveUrl(url) => {
                let sc = self.sc.clone();
                let bg_tx = self.bg_tx.clone();
                tokio::spawn(async move {
                    let res = sc.resolve_url(&url).await;
                    let client_id = sc.current_client_id().await;
                    let _ = bg_tx.send(BgResult::ResolveUrlFinished { res, client_id });
                });
            }
            PlayerCommand::OpenArtist {
                artist_id,
                artist_name,
                track_permalink_url,
            } => {
                let sc = self.sc.clone();
                let bg_tx = self.bg_tx.clone();
                tokio::spawn(async move {
                    let res = sc
                        .get_artist_profile(artist_id, &artist_name, track_permalink_url.as_deref())
                        .await;
                    let client_id = sc.current_client_id().await;
                    let _ = bg_tx.send(BgResult::ArtistLoaded { res, client_id });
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
                    self.queue = self.wave_tracks.clone();
                    self.emit_queue();
                    self.queue_index = 0;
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
                }
                let _ = self
                    .event_tx
                    .send(CoreEvent::ConfigUpdated(Box::new(self.config.clone())));
            }
            PlayerCommand::SetAutostart(enabled) => {
                self.config.autostart_minimized = enabled;
                let _ = self.db.save_config(&self.config);
                if let Err(err) = scpulse_os::autostart::set_autostart_enabled(enabled) {
                    let _ = self
                        .event_tx
                        .send(CoreEvent::Error(format!("Autostart error: {err}")));
                }
                let _ = self
                    .event_tx
                    .send(CoreEvent::ConfigUpdated(Box::new(self.config.clone())));
            }
            PlayerCommand::UpdateConfig(updated) => {
                // CoreController is the single owner of AppConfig; preserve controller-managed fields.
                self.config.proxy_url = updated.proxy_url;
                self.config.autoplay_station = updated.autoplay_station;
                self.config.osd_enabled = updated.osd_enabled;
                self.config.osd_corner = updated.osd_corner;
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
                let _ = self.disk_cache.clear_all();
                let _ = self.event_tx.send(CoreEvent::AudioCacheSizeUpdated(0));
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

    fn emit_snapshot(&self) {
        let position_ms = self
            .audio
            .as_ref()
            .map_or(0, |a| a.telemetry().position_ms.load(Ordering::Relaxed));

        let snapshot = PlayerSnapshot {
            status: self.status,
            current_track: self.queue.get(self.queue_index).cloned(),
            position_ms,
            volume: self.config.volume,
            shuffle: self.shuffle,
            repeat: self.repeat,
            queue_index: self.queue_index,
        };
        let _ = self
            .event_tx
            .send(CoreEvent::StateChanged(Box::new(snapshot)));
    }
}
