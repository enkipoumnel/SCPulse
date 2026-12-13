mod theme;
mod views;
mod widgets;

use futures_util::SinkExt;
use iced::{window, Element, Size, Subscription, Task, Theme};
use scpulse_core::{
    AppConfig, CoreEvent, LocalDb, OsdCorner, PlaybackStatus, PlayerCommand, PlayerSnapshot,
    Playlist, RepeatMode, Track,
};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{broadcast, mpsc};
use tracing::info;

/// Commands from the Windows System Tray into the `iced` daemon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiWindowCommand {
    OpenOrFocus,
    Exit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    Home,
    Stream,
    Likes,
    Playlists,
    PlaylistDetail(usize),
    History,
    Search,
    Settings,
}

#[derive(Debug, Clone)]
pub enum Message {
    WindowOpened(window::Id),
    WindowCloseRequested(window::Id),
    UiCommand(UiWindowCommand),
    CoreEvent(CoreEvent),
    ProgressTick,

    // Navigation & Layout
    SelectTab(ActiveTab),
    SearchQueryChanged(String),
    SubmitSearch,
    LikesFilterChanged(String),
    SetPage(usize),
    ToggleRightPanel,
    ToggleFullscreenPlayer,
    EnterGameMode,
    DismissBanner,
    SolvePendingCaptcha,

    // Home Dashboard Interactions
    SelectHero(usize),
    PlayHero,
    PlayMixCard(u8),
    PlayFeedTrack(usize),
    PlayReleaseTrack(usize),
    PlayQueueAt(usize),

    // Playback Controls
    PlayActiveListFrom(usize),
    ShufflePlayActiveList,
    TogglePlayPause,
    Next,
    Previous,
    ToggleShuffle,
    CycleRepeat,
    ToggleLikeCurrent,
    VolumeChanged(f32),
    SeekDragging(f32),
    SeekCommit,
    SeekToMs(u64),

    // Account & Settings
    LoginWithWebView,
    ManualTokenChanged(String),
    SubmitManualToken,
    Logout,
    SyncAccount,
    ProxyInputChanged(String),
    SaveProxy,
    ToggleAutoplay(bool),
    ToggleOsd(bool),
    SetOsdCorner(OsdCorner),
    ToggleDiscordRpc(bool),
    ToggleOfflineCache(bool),
    ClearAudioCache,
    SelectOutputDevice(Option<String>),
    ToggleAutostart(bool),
}

pub struct GuiLaunchArgs {
    pub db: LocalDb,
    pub config: AppConfig,
    pub username: Option<String>,
    pub liked_tracks: Vec<Track>,
    pub playlists: Vec<Playlist>,
    pub history_tracks: Vec<Track>,
    pub output_devices: Vec<String>,
    pub cache_size_bytes: u64,
    pub cmd_tx: mpsc::UnboundedSender<PlayerCommand>,
    pub event_tx: broadcast::Sender<CoreEvent>,
    pub ui_cmd_rx: mpsc::UnboundedReceiver<UiWindowCommand>,
    pub start_minimized: bool,
}

pub struct ScPulseUi {
    pub(crate) db: LocalDb,
    pub(crate) config: AppConfig,
    cmd_tx: mpsc::UnboundedSender<PlayerCommand>,
    event_tx: broadcast::Sender<CoreEvent>,
    ui_cmd_rx: Arc<Mutex<Option<mpsc::UnboundedReceiver<UiWindowCommand>>>>,

    main_window: Option<window::Id>,
    pub(crate) active_tab: ActiveTab,
    pub(crate) list_page: usize,
    pub(crate) hero_index: usize,
    pub(crate) show_right_panel: bool,
    pub(crate) fullscreen_player: bool,

    pub(crate) username: Option<String>,
    pub(crate) liked_tracks: Vec<Track>,
    pub(crate) playlists: Vec<Playlist>,
    pub(crate) stream_feed: Vec<Track>,
    pub(crate) search_results: Vec<Track>,
    pub(crate) history_tracks: Vec<Track>,
    pub(crate) active_queue: Vec<Track>,
    pub(crate) output_devices: Vec<String>,
    pub(crate) cache_size_bytes: u64,

    pub(crate) search_query: String,
    pub(crate) last_search_query: String,
    pub(crate) likes_filter: String,
    pub(crate) manual_token_input: String,
    pub(crate) proxy_input: String,
    pub(crate) status_banner: Option<String>,
    pub(crate) pending_captcha: Option<(String, u64, bool)>,

    pub(crate) snapshot: PlayerSnapshot,
    pub(crate) display_position_ms: u64,
    pub(crate) seek_preview_ms: Option<u64>,
}

impl ScPulseUi {
    fn boot(args: GuiLaunchArgs) -> (Self, Task<Message>) {
        let proxy_input = args.config.proxy_url.clone().unwrap_or_default();
        let initial_vol = args.config.volume;
        let start_minimized = args.start_minimized;

        let mut app = Self {
            db: args.db,
            config: args.config,
            cmd_tx: args.cmd_tx,
            event_tx: args.event_tx,
            ui_cmd_rx: Arc::new(Mutex::new(Some(args.ui_cmd_rx))),
            main_window: None,
            active_tab: ActiveTab::Home,
            list_page: 0,
            hero_index: 0,
            show_right_panel: true,
            fullscreen_player: false,
            username: args.username,
            liked_tracks: args.liked_tracks,
            playlists: args.playlists,
            stream_feed: Vec::new(),
            search_results: Vec::new(),
            history_tracks: args.history_tracks,
            active_queue: Vec::new(),
            output_devices: args.output_devices,
            cache_size_bytes: args.cache_size_bytes,
            search_query: String::new(),
            last_search_query: String::new(),
            likes_filter: String::new(),
            manual_token_input: String::new(),
            proxy_input,
            status_banner: None,
            pending_captcha: None,
            snapshot: PlayerSnapshot {
                volume: initial_vol,
                ..Default::default()
            },
            display_position_ms: 0,
            seek_preview_ms: None,
        };

        if start_minimized {
            (app, Task::none())
        } else {
            let (id, open_task) = open_main_window();
            app.main_window = Some(id);
            (app, open_task.map(Message::WindowOpened))
        }
    }

    fn title(&self, _id: window::Id) -> String {
        match &self.snapshot.current_track {
            Some(t) => format!("SCPulse — {} — {}", t.artist, t.title),
            None => "SCPulse — Ultra-Light SoundCloud Player".to_string(),
        }
    }

    fn theme(&self, _id: window::Id) -> Theme {
        Theme::Dark
    }

    fn start_queue(&mut self, tracks: Vec<Track>, start_index: usize) {
        if tracks.is_empty() {
            return;
        }
        let idx = start_index.min(tracks.len().saturating_sub(1));
        self.active_queue = tracks.clone();
        let _ = self.cmd_tx.send(PlayerCommand::PlayQueue {
            tracks,
            start_index: idx,
        });
    }

    pub(crate) fn home_featured_tracks(&self) -> Vec<Track> {
        if !self.stream_feed.is_empty() {
            self.stream_feed.iter().take(5).cloned().collect()
        } else if !self.liked_tracks.is_empty() {
            self.liked_tracks.iter().take(5).cloned().collect()
        } else if !self.history_tracks.is_empty() {
            self.history_tracks.iter().take(5).cloned().collect()
        } else {
            Vec::new()
        }
    }

    pub(crate) fn home_feed_tracks(&self) -> &[Track] {
        if !self.stream_feed.is_empty() {
            &self.stream_feed
        } else if !self.liked_tracks.is_empty() {
            &self.liked_tracks
        } else {
            &self.history_tracks
        }
    }

    pub(crate) fn home_release_tracks(&self) -> &[Track] {
        if !self.liked_tracks.is_empty() {
            &self.liked_tracks
        } else if !self.stream_feed.is_empty() {
            &self.stream_feed
        } else {
            &self.history_tracks
        }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::WindowOpened(id) => {
                self.main_window = Some(id);
                Task::none()
            }
            Message::WindowCloseRequested(id) => {
                #[cfg(windows)]
                {
                    if self.config.game_mode_destroy_ui_on_close {
                        self.main_window = None;
                        info!("Entered Game Mode (UI window destroyed; click Tray icon to reopen)");
                        window::close(id)
                    } else {
                        let _ = self.cmd_tx.send(PlayerCommand::Shutdown);
                        iced::exit()
                    }
                }
                #[cfg(not(windows))]
                {
                    let _ = id;
                    let _ = self.cmd_tx.send(PlayerCommand::Shutdown);
                    iced::exit()
                }
            }
            Message::EnterGameMode => {
                #[cfg(windows)]
                {
                    if let Some(id) = self.main_window.take() {
                        info!("Entered Game Mode (UI window destroyed; 0% GPU)");
                        window::close(id)
                    } else {
                        Task::none()
                    }
                }
                #[cfg(not(windows))]
                {
                    if let Some(id) = self.main_window {
                        info!("Entered Game Mode (window minimized on Linux)");
                        self.status_banner =
                            Some("Game Mode: окно свёрнуто для экономии ресурсов.".into());
                        window::minimize(id, true)
                    } else {
                        Task::none()
                    }
                }
            }
            Message::UiCommand(UiWindowCommand::OpenOrFocus) => {
                if let Some(id) = self.main_window {
                    window::gain_focus(id)
                } else {
                    let (id, open_task) = open_main_window();
                    self.main_window = Some(id);
                    open_task.map(Message::WindowOpened)
                }
            }
            Message::UiCommand(UiWindowCommand::Exit) => {
                let _ = self.cmd_tx.send(PlayerCommand::Shutdown);
                iced::exit()
            }
            Message::ProgressTick => {
                if self.snapshot.status == PlaybackStatus::Playing {
                    self.display_position_ms = self.display_position_ms.saturating_add(500);
                }
                Task::none()
            }
            Message::CoreEvent(ev) => {
                self.handle_core_event(ev);
                Task::none()
            }
            Message::SelectTab(tab) => {
                self.active_tab = tab;
                self.fullscreen_player = false;
                self.list_page = 0;
                if tab == ActiveTab::History || tab == ActiveTab::Home {
                    self.history_tracks = self.db.load_history();
                }
                Task::none()
            }
            Message::SearchQueryChanged(q) => {
                self.search_query = q;
                Task::none()
            }
            Message::SubmitSearch => {
                let q = self.search_query.trim().to_string();
                if !q.is_empty() {
                    self.fullscreen_player = false;
                    if q.starts_with("http://") || q.starts_with("https://") {
                        self.status_banner = Some("Открываем ссылку SoundCloud...".into());
                        let _ = self.cmd_tx.send(PlayerCommand::ResolveUrl(q));
                    } else {
                        self.last_search_query = q.clone();
                        self.active_tab = ActiveTab::Search;
                        self.list_page = 0;
                        let _ = self.cmd_tx.send(PlayerCommand::Search(q));
                    }
                }
                Task::none()
            }
            Message::LikesFilterChanged(f) => {
                self.likes_filter = f;
                self.list_page = 0;
                Task::none()
            }
            Message::SetPage(p) => {
                self.list_page = p;
                Task::none()
            }
            Message::ToggleRightPanel => {
                self.show_right_panel = !self.show_right_panel;
                Task::none()
            }
            Message::ToggleFullscreenPlayer => {
                self.fullscreen_player = !self.fullscreen_player;
                Task::none()
            }
            Message::DismissBanner => {
                self.status_banner = None;
                self.pending_captcha = None;
                Task::none()
            }
            Message::SolvePendingCaptcha => {
                if let Some((url, track_id, target_liked)) = self.pending_captcha.take() {
                    self.status_banner =
                        Some("Открываем окно браузера для прохождения CAPTCHA...".into());
                    let _ = self.cmd_tx.send(PlayerCommand::SolveCaptcha {
                        url,
                        retry_like: Some((track_id, target_liked)),
                    });
                }
                Task::none()
            }
            Message::SelectHero(idx) => {
                self.hero_index = idx;
                Task::none()
            }
            Message::PlayHero => {
                let featured = self.home_featured_tracks();
                if !featured.is_empty() {
                    let idx = self.hero_index.min(featured.len() - 1);
                    let source = self.home_feed_tracks().to_vec();
                    if !source.is_empty() {
                        self.start_queue(source, idx);
                    } else {
                        self.start_queue(featured, idx);
                    }
                } else {
                    self.status_banner =
                        Some("Войдите в SoundCloud или найдите трек через поиск сверху.".into());
                }
                Task::none()
            }
            Message::PlayMixCard(idx) => {
                match idx {
                    0 => {
                        // Мой микс — shuffle Liked Tracks
                        if !self.liked_tracks.is_empty() {
                            let tracks = self.liked_tracks.clone();
                            let _ = self.cmd_tx.send(PlayerCommand::SetShuffle(true));
                            self.start_queue(tracks, 0);
                        } else {
                            self.active_tab = ActiveTab::Likes;
                        }
                    }
                    1 => {
                        // Открытия / Свежая лента
                        if !self.stream_feed.is_empty() {
                            let tracks = self.stream_feed.clone();
                            self.start_queue(tracks, 0);
                        } else {
                            self.active_tab = ActiveTab::Stream;
                            let _ = self.cmd_tx.send(PlayerCommand::SyncAccount);
                        }
                    }
                    2 => {
                        // Недавние / История
                        self.history_tracks = self.db.load_history();
                        if !self.history_tracks.is_empty() {
                            let tracks = self.history_tracks.clone();
                            self.start_queue(tracks, 0);
                        } else {
                            self.active_tab = ActiveTab::History;
                        }
                    }
                    _ => {
                        // Плейлисты / Чилл
                        if let Some(first_pl) = self.playlists.first() {
                            if !first_pl.tracks.is_empty() {
                                let tracks = first_pl.tracks.clone();
                                self.start_queue(tracks, 0);
                            } else {
                                self.active_tab = ActiveTab::Playlists;
                            }
                        } else {
                            self.active_tab = ActiveTab::Playlists;
                        }
                    }
                }
                Task::none()
            }
            Message::PlayFeedTrack(idx) => {
                let tracks = self.home_feed_tracks().to_vec();
                self.start_queue(tracks, idx);
                Task::none()
            }
            Message::PlayReleaseTrack(idx) => {
                let tracks = self.home_release_tracks().to_vec();
                self.start_queue(tracks, idx);
                Task::none()
            }
            Message::PlayQueueAt(idx) => {
                if !self.active_queue.is_empty() && idx < self.active_queue.len() {
                    let tracks = self.active_queue.clone();
                    self.start_queue(tracks, idx);
                }
                Task::none()
            }
            Message::PlayActiveListFrom(start_index) => {
                let tracks = self.active_tab_tracks();
                self.start_queue(tracks, start_index);
                Task::none()
            }
            Message::ShufflePlayActiveList => {
                let tracks = self.active_tab_tracks();
                if !tracks.is_empty() {
                    let _ = self.cmd_tx.send(PlayerCommand::SetShuffle(true));
                    self.start_queue(tracks, 0);
                }
                Task::none()
            }
            Message::TogglePlayPause => {
                let _ = self.cmd_tx.send(PlayerCommand::TogglePlayPause);
                Task::none()
            }
            Message::Next => {
                let _ = self.cmd_tx.send(PlayerCommand::Next);
                Task::none()
            }
            Message::Previous => {
                let _ = self.cmd_tx.send(PlayerCommand::Previous);
                Task::none()
            }
            Message::ToggleShuffle => {
                let next = !self.snapshot.shuffle;
                let _ = self.cmd_tx.send(PlayerCommand::SetShuffle(next));
                Task::none()
            }
            Message::CycleRepeat => {
                let next = match self.snapshot.repeat {
                    RepeatMode::Off => RepeatMode::All,
                    RepeatMode::All => RepeatMode::One,
                    RepeatMode::One => RepeatMode::Off,
                };
                let _ = self.cmd_tx.send(PlayerCommand::SetRepeat(next));
                Task::none()
            }
            Message::ToggleLikeCurrent => {
                let _ = self.cmd_tx.send(PlayerCommand::ToggleLikeCurrent);
                Task::none()
            }
            Message::VolumeChanged(v) => {
                self.snapshot.volume = v;
                let _ = self.cmd_tx.send(PlayerCommand::SetVolume(v));
                Task::none()
            }
            Message::SeekDragging(ms_f32) => {
                self.seek_preview_ms = Some(ms_f32.max(0.0) as u64);
                Task::none()
            }
            Message::SeekCommit => {
                if let Some(target_ms) = self.seek_preview_ms.take() {
                    self.display_position_ms = target_ms;
                    let _ = self.cmd_tx.send(PlayerCommand::Seek(target_ms));
                }
                Task::none()
            }
            Message::SeekToMs(target_ms) => {
                self.seek_preview_ms = None;
                self.display_position_ms = target_ms;
                let _ = self.cmd_tx.send(PlayerCommand::Seek(target_ms));
                Task::none()
            }
            Message::LoginWithWebView => {
                self.status_banner = Some(
                    "Открываем временное окно входа (автоматически закроется после авторизации)..."
                        .into(),
                );
                let _ = self.cmd_tx.send(PlayerCommand::LoginWithWebView);
                Task::none()
            }
            Message::ManualTokenChanged(t) => {
                self.manual_token_input = t;
                Task::none()
            }
            Message::SubmitManualToken => {
                let tok = self.manual_token_input.trim().to_string();
                if !tok.is_empty() {
                    self.manual_token_input.clear();
                    self.status_banner =
                        Some("Авторизуем токен и синхронизируем библиотеку...".into());
                    let _ = self.cmd_tx.send(PlayerCommand::SetOAuthToken(tok));
                }
                Task::none()
            }
            Message::Logout => {
                self.username = None;
                self.liked_tracks.clear();
                self.playlists.clear();
                self.stream_feed.clear();
                self.status_banner = Some("Вы вышли из аккаунта SoundCloud.".into());
                let _ = self.cmd_tx.send(PlayerCommand::Logout);
                Task::none()
            }
            Message::SyncAccount => {
                self.status_banner =
                    Some("Синхронизируем избранное, плейлисты и ленту SoundCloud...".into());
                let _ = self.cmd_tx.send(PlayerCommand::SyncAccount);
                Task::none()
            }
            Message::ProxyInputChanged(p) => {
                self.proxy_input = p;
                Task::none()
            }
            Message::SaveProxy => {
                let trimmed = self.proxy_input.trim();
                self.config.proxy_url = if trimmed.is_empty() {
                    None
                } else {
                    Some(trimmed.to_string())
                };
                let _ = self.db.save_config(&self.config);
                self.status_banner = Some(
                    "Прокси сохранён (перезапустите SCPulse для применения к HTTP-пулу).".into(),
                );
                Task::none()
            }
            Message::ToggleAutoplay(v) => {
                self.config.autoplay_station = v;
                let _ = self.db.save_config(&self.config);
                Task::none()
            }
            Message::ToggleOsd(v) => {
                self.config.osd_enabled = v;
                let _ = self.db.save_config(&self.config);
                Task::none()
            }
            Message::SetOsdCorner(c) => {
                self.config.osd_corner = c;
                let _ = self.db.save_config(&self.config);
                Task::none()
            }
            Message::ToggleDiscordRpc(v) => {
                self.config.discord_rpc_enabled = v;
                let _ = self.db.save_config(&self.config);
                Task::none()
            }
            Message::ToggleOfflineCache(v) => {
                self.config.offline_cache_enabled = v;
                let _ = self.db.save_config(&self.config);
                Task::none()
            }
            Message::ClearAudioCache => {
                let _ = self.cmd_tx.send(PlayerCommand::ClearAudioCache);
                self.cache_size_bytes = 0;
                self.status_banner = Some("Офлайн-кэш аудио очищен.".into());
                Task::none()
            }
            Message::SelectOutputDevice(dev) => {
                self.config.output_device = dev.clone();
                let _ = self.db.save_config(&self.config);
                let _ = self.cmd_tx.send(PlayerCommand::SetOutputDevice(dev.clone()));
                self.status_banner = Some(format!(
                    "Устройство вывода переключено: {}",
                    dev.as_deref().unwrap_or("Системное по умолчанию")
                ));
                Task::none()
            }
            Message::ToggleAutostart(v) => {
                self.config.autostart_minimized = v;
                let _ = self.db.save_config(&self.config);
                let _ = self.cmd_tx.send(PlayerCommand::SetAutostart(v));
                Task::none()
            }
        }
    }

    fn handle_core_event(&mut self, ev: CoreEvent) {
        match ev {
            CoreEvent::StateChanged(snap) => {
                self.display_position_ms = snap.position_ms;
                self.snapshot = snap;
            }
            CoreEvent::TrackStarted(track) => {
                self.display_position_ms = 0;
                if self.active_queue.is_empty() {
                    self.active_queue = vec![(*track).clone()];
                }
                self.snapshot.current_track = Some(*track);
                self.snapshot.status = PlaybackStatus::Playing;
            }
            CoreEvent::AccountSynced(profile) => {
                self.username = Some(profile.username);
                self.status_banner = Some("Аккаунт SoundCloud синхронизирован!".into());
            }
            CoreEvent::LikesUpdated(likes) => {
                self.liked_tracks = likes;
            }
            CoreEvent::PlaylistsUpdated(pls) => {
                self.playlists = pls;
            }
            CoreEvent::StreamFeedUpdated(feed) => {
                self.stream_feed = feed;
            }
            CoreEvent::SearchResults { query, tracks } => {
                self.last_search_query = query;
                self.search_results = tracks;
                self.status_banner = None;
            }
            CoreEvent::AuthStatusChanged {
                authenticated,
                username,
            } => {
                self.username = if authenticated { username } else { None };
            }
            CoreEvent::CaptchaRequired {
                url,
                track_id,
                target_liked,
            } => {
                self.pending_captcha = Some((url, track_id, target_liked));
                self.status_banner = Some(
                    "Сохранено локально. SoundCloud запрашивает CAPTCHA для синхронизации лайка:"
                        .into(),
                );
            }
            CoreEvent::AudioCacheSizeUpdated(bytes) => {
                self.cache_size_bytes = bytes;
            }
            CoreEvent::Error(err) => {
                self.status_banner = Some(err);
            }
            _ => {}
        }
    }

    fn active_tab_tracks(&self) -> Vec<Track> {
        match self.active_tab {
            ActiveTab::Home => self.home_feed_tracks().to_vec(),
            ActiveTab::Likes => self.liked_tracks.clone(),
            ActiveTab::Stream => self.stream_feed.clone(),
            ActiveTab::Search => self.search_results.clone(),
            ActiveTab::History => self.history_tracks.clone(),
            ActiveTab::PlaylistDetail(idx) => self
                .playlists
                .get(idx)
                .map(|p| p.tracks.clone())
                .unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    fn view(&self, _id: window::Id) -> Element<'_, Message> {
        views::build_main_view(self)
    }

    fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![
            window::close_requests().map(Message::WindowCloseRequested),
            core_events_subscription(self.event_tx.clone()),
            ui_commands_subscription(self.ui_cmd_rx.clone()),
        ];

        // Only tick progress bar while the window is ACTUALLY OPEN and playing (0% CPU in Game Mode!)
        if self.main_window.is_some() && self.snapshot.status == PlaybackStatus::Playing {
            subs.push(
                iced::time::every(Duration::from_millis(500)).map(|_| Message::ProgressTick),
            );
        }

        Subscription::batch(subs)
    }
}

fn open_main_window() -> (window::Id, Task<window::Id>) {
    window::open(window::Settings {
        size: Size::new(1280.0, 780.0),
        min_size: Some(Size::new(920.0, 580.0)),
        icon: make_scpulse_window_icon(),
        exit_on_close_request: false,
        ..Default::default()
    })
}

fn make_scpulse_window_icon() -> Option<window::Icon> {
    const SIZE: u32 = 32;
    let mut rgba = vec![0u8; (SIZE * SIZE * 4) as usize];
    let cx = 15.5f32;
    let cy = 15.5f32;
    let radius = 14.5f32;

    for y in 0..SIZE {
        for x in 0..SIZE {
            let dx = (x as f32) - cx;
            let dy = (y as f32) - cy;
            let dist = (dx * dx + dy * dy).sqrt();
            let idx = ((y * SIZE + x) * 4) as usize;
            if dist <= radius {
                let in_bar_1 = (7..=9).contains(&x) && (13..=19).contains(&y);
                let in_bar_2 = (11..=13).contains(&x) && (9..=23).contains(&y);
                let in_bar_3 = (15..=17).contains(&x) && (7..=25).contains(&y);
                let in_bar_4 = (19..=21).contains(&x) && (10..=22).contains(&y);
                let in_bar_5 = (23..=25).contains(&x) && (13..=19).contains(&y);
                if in_bar_1 || in_bar_2 || in_bar_3 || in_bar_4 || in_bar_5 {
                    rgba[idx..idx + 4].copy_from_slice(&[212, 184, 255, 255]);
                } else {
                    rgba[idx..idx + 4].copy_from_slice(&[24, 18, 38, 255]);
                }
            }
        }
    }
    window::icon::from_rgba(rgba, SIZE, SIZE).ok()
}

fn core_events_subscription(tx: broadcast::Sender<CoreEvent>) -> Subscription<Message> {
    Subscription::run_with_id(
        "scpulse-core-events",
        iced::stream::channel(64, move |mut output| async move {
            let mut rx = tx.subscribe();
            loop {
                match rx.recv().await {
                    Ok(ev) => {
                        let _ = output.send(Message::CoreEvent(ev)).await;
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        }),
    )
}

fn ui_commands_subscription(
    rx_slot: Arc<Mutex<Option<mpsc::UnboundedReceiver<UiWindowCommand>>>>,
) -> Subscription<Message> {
    Subscription::run_with_id(
        "scpulse-ui-commands",
        iced::stream::channel(16, move |mut output| async move {
            let maybe_rx = rx_slot.lock().ok().and_then(|mut g| g.take());
            if let Some(mut rx) = maybe_rx {
                while let Some(cmd) = rx.recv().await {
                    let _ = output.send(Message::UiCommand(cmd)).await;
                }
            }
            std::future::pending::<()>().await;
        }),
    )
}

/// Runs the native zero-VRAM `iced::daemon` GUI (CPU `tiny-skia` renderer).
pub fn run_gui(args: GuiLaunchArgs) -> Result<(), iced::Error> {
    let args_slot = Mutex::new(Some(args));
    iced::daemon(ScPulseUi::title, ScPulseUi::update, ScPulseUi::view)
        .subscription(ScPulseUi::subscription)
        .theme(ScPulseUi::theme)
        .run_with(move || {
            let launch = args_slot
                .lock()
                .expect("GUI launch args mutex poisoned")
                .take()
                .expect("GUI boot called more than once");
            ScPulseUi::boot(launch)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_track(id: u64, title: &str, artist: &str) -> Track {
        Track {
            id,
            urn: None,
            title: title.to_string(),
            artist: artist.to_string(),
            artist_id: id * 10,
            duration_ms: 180_000,
            artwork_url: None,
            waveform_url: None,
            permalink_url: format!("https://soundcloud.com/test/{id}"),
            genre: None,
            streamable: true,
            liked: false,
            playback_count: None,
            likes_count: None,
            track_authorization: None,
            transcodings: Vec::new(),
        }
    }

    fn make_test_ui() -> (
        ScPulseUi,
        mpsc::UnboundedReceiver<PlayerCommand>,
        std::path::PathBuf,
    ) {
        let dir = std::env::temp_dir().join(format!(
            "scpulse-ui-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let db = LocalDb::open_at(dir.join("test.redb"), dir.clone()).unwrap();
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
        let (event_tx, _) = broadcast::channel(16);
        let (_ui_tx, ui_cmd_rx) = mpsc::unbounded_channel();

        let (ui, _task) = ScPulseUi::boot(GuiLaunchArgs {
            db,
            config: AppConfig::default(),
            username: Some("tester".into()),
            liked_tracks: vec![
                sample_track(1, "Velvet Arithmetic", "Juno Arkwright"),
                sample_track(2, "hollow", "mirai"),
            ],
            playlists: Vec::new(),
            history_tracks: Vec::new(),
            output_devices: Vec::new(),
            cache_size_bytes: 0,
            cmd_tx,
            event_tx,
            ui_cmd_rx,
            start_minimized: true,
        });
        (ui, cmd_rx, dir)
    }

    #[test]
    fn search_routes_urls_and_queries_correctly() {
        let (mut ui, mut rx, dir) = make_test_ui();

        let _ = ui.update(Message::SearchQueryChanged(
            "https://soundcloud.com/artist/track".into(),
        ));
        let _ = ui.update(Message::SubmitSearch);
        assert!(matches!(
            rx.try_recv().unwrap(),
            PlayerCommand::ResolveUrl(ref u) if u == "https://soundcloud.com/artist/track"
        ));

        let _ = ui.update(Message::SearchQueryChanged("ambient".into()));
        let _ = ui.update(Message::SubmitSearch);
        assert_eq!(ui.active_tab, ActiveTab::Search);
        assert_eq!(ui.last_search_query, "ambient");
        assert!(matches!(
            rx.try_recv().unwrap(),
            PlayerCommand::Search(ref q) if q == "ambient"
        ));

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn queue_and_playback_controls_update_state() {
        let (mut ui, mut rx, dir) = make_test_ui();

        let _ = ui.update(Message::PlayFeedTrack(1));
        assert_eq!(ui.active_queue.len(), 2);
        assert!(matches!(
            rx.try_recv().unwrap(),
            PlayerCommand::PlayQueue { start_index: 1, .. }
        ));

        let _ = ui.update(Message::SeekToMs(42_000));
        assert_eq!(ui.display_position_ms, 42_000);
        assert!(matches!(rx.try_recv().unwrap(), PlayerCommand::Seek(42_000)));

        let _ = ui.update(Message::CycleRepeat);
        assert!(matches!(
            rx.try_recv().unwrap(),
            PlayerCommand::SetRepeat(RepeatMode::All)
        ));

        let _ = ui.update(Message::ToggleFullscreenPlayer);
        assert!(ui.fullscreen_player);
        let _ = ui.update(Message::SelectTab(ActiveTab::Likes));
        assert!(!ui.fullscreen_player);
        assert_eq!(ui.active_tab, ActiveTab::Likes);

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn home_featured_falls_back_from_stream_to_likes() {
        let (mut ui, _rx, dir) = make_test_ui();
        assert_eq!(ui.home_featured_tracks().len(), 2);
        assert_eq!(ui.home_featured_tracks()[0].id, 1);

        ui.handle_core_event(CoreEvent::StreamFeedUpdated(vec![sample_track(
            99,
            "afterglow",
            "velnt",
        )]));
        assert_eq!(ui.home_featured_tracks().len(), 1);
        assert_eq!(ui.home_featured_tracks()[0].id, 99);

        let _ = std::fs::remove_dir_all(dir);
    }
}
