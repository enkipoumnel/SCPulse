mod media;
mod theme;
mod views;
mod widgets;

use futures_util::SinkExt;
use iced::keyboard;
use iced::widget::{image, text_input};
use iced::{window, Element, Size, Subscription, Task, Theme};
use media::LyricsState;
use scpulse_core::{
    AppConfig, CoreEvent, LocalDb, OsdCorner, PlaybackStatus, PlayerCommand, PlayerSnapshot,
    Playlist, RepeatMode, Track,
};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{broadcast, mpsc};
use tracing::info;

const MAX_ARTWORK_CACHE: usize = 100;
const MAX_WAVEFORM_CACHE: usize = 150;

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
    Queue,
    Lyrics,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RightPanelMode {
    Queue,
    Lyrics,
}

#[derive(Debug, Clone)]
pub enum Message {
    WindowOpened(window::Id),
    WindowCloseRequested(window::Id),
    WindowResized(Size),
    UiCommand(UiWindowCommand),
    CoreEvent(CoreEvent),
    ProgressTick,

    // Async Media Hydration
    ArtworkLoaded(u64, Option<image::Handle>),
    WaveformLoaded(u64, Option<Vec<f32>>),
    LyricsLoaded(u64, LyricsState),

    // Navigation & Layout
    SelectTab(ActiveTab),
    SearchQueryChanged(String),
    ClearSearch,
    SubmitSearch,
    LikesFilterChanged(String),
    ClearLikesFilter,
    SetPage(usize),
    ToggleRightPanel,
    SetRightPanelMode(RightPanelMode),
    ToggleFullscreenPlayer,
    EnterGameMode,
    DismissBanner,
    SolvePendingCaptcha,
    KeyShortcut(ShortcutAction),

    // Home Dashboard Interactions
    SelectHero(usize),
    HeroStep(isize),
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
    ToggleLikeTrack(Track),
    OpenCurrentInBrowser,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutAction {
    Escape,
    FocusSearch,
    TogglePlayPause,
    SeekRelative(i64),
}

pub(crate) fn search_input_id() -> text_input::Id {
    text_input::Id::new("scpulse-global-search")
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
    media_http: reqwest::Client,

    main_window: Option<window::Id>,
    pub(crate) window_width: f32,
    pub(crate) anim_phase: f32,
    pub(crate) active_tab: ActiveTab,
    pub(crate) list_page: usize,
    pub(crate) hero_index: usize,
    pub(crate) show_right_panel: bool,
    pub(crate) right_panel_mode: RightPanelMode,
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

    pub(crate) artwork_cache: HashMap<u64, image::Handle>,
    artwork_requested: HashSet<u64>,
    pub(crate) waveform_cache: HashMap<u64, Vec<f32>>,
    waveform_requested: HashSet<u64>,
    pub(crate) lyrics_track_id: Option<u64>,
    pub(crate) lyrics_state: LyricsState,

    pub(crate) search_query: String,
    pub(crate) last_search_query: String,
    pub(crate) is_searching: bool,
    pub(crate) is_syncing: bool,
    pub(crate) likes_filter: String,
    pub(crate) manual_token_input: String,
    pub(crate) proxy_input: String,
    pub(crate) status_banner: Option<String>,
    pub(crate) pending_captcha: Option<(String, u64, bool)>,
    pub(crate) confirm_logout: bool,
    pub(crate) confirm_clear_cache: bool,

    pub(crate) snapshot: PlayerSnapshot,
    pub(crate) display_position_ms: u64,
    pub(crate) seek_preview_ms: Option<u64>,
}

impl ScPulseUi {
    fn boot(args: GuiLaunchArgs) -> (Self, Task<Message>) {
        let proxy_input = args.config.proxy_url.clone().unwrap_or_default();
        let initial_vol = args.config.volume;
        let start_minimized = args.start_minimized;
        let media_http = media::build_media_http_client(args.config.proxy_url.as_deref());

        let mut app = Self {
            db: args.db,
            config: args.config,
            cmd_tx: args.cmd_tx,
            event_tx: args.event_tx,
            ui_cmd_rx: Arc::new(Mutex::new(Some(args.ui_cmd_rx))),
            media_http,
            main_window: None,
            window_width: 1280.0,
            anim_phase: 0.0,
            active_tab: ActiveTab::Home,
            list_page: 0,
            hero_index: 0,
            show_right_panel: true,
            right_panel_mode: RightPanelMode::Queue,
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
            artwork_cache: HashMap::new(),
            artwork_requested: HashSet::new(),
            waveform_cache: HashMap::new(),
            waveform_requested: HashSet::new(),
            lyrics_track_id: None,
            lyrics_state: LyricsState::Idle,
            search_query: String::new(),
            last_search_query: String::new(),
            is_searching: false,
            is_syncing: false,
            likes_filter: String::new(),
            manual_token_input: String::new(),
            proxy_input,
            status_banner: None,
            pending_captcha: None,
            confirm_logout: false,
            confirm_clear_cache: false,
            snapshot: PlayerSnapshot {
                volume: initial_vol,
                ..Default::default()
            },
            display_position_ms: 0,
            seek_preview_ms: None,
        };

        let prefetch = app.prefetch_visible_media();

        if start_minimized {
            (app, prefetch)
        } else {
            let (id, open_task) = open_main_window();
            app.main_window = Some(id);
            (
                app,
                Task::batch([open_task.map(Message::WindowOpened), prefetch]),
            )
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

    fn prefetch_tracks(&mut self, tracks: &[Track], max_count: usize) -> Task<Message> {
        let mut tasks = Vec::new();
        for track in tracks.iter().take(max_count) {
            if self.artwork_requested.insert(track.id) {
                if let Some(url) = track.artwork_high().or_else(|| track.artwork_url.clone()) {
                    let id = track.id;
                    let client = self.media_http.clone();
                    tasks.push(Task::perform(media::fetch_artwork(client, url), move |res| {
                        Message::ArtworkLoaded(id, res)
                    }));
                }
            }
            if self.waveform_requested.insert(track.id) {
                if let Some(url) = track.waveform_url.clone() {
                    let id = track.id;
                    let client = self.media_http.clone();
                    tasks.push(Task::perform(
                        media::fetch_waveform(client, url, 72),
                        move |res| Message::WaveformLoaded(id, res),
                    ));
                }
            }
        }
        if tasks.is_empty() {
            Task::none()
        } else {
            Task::batch(tasks)
        }
    }

    fn prefetch_visible_media(&mut self) -> Task<Message> {
        let mut visible: Vec<Track> = Vec::with_capacity(20);
        if let Some(cur) = self.snapshot.current_track.clone() {
            visible.push(cur);
        }
        match self.active_tab {
            ActiveTab::Home => {
                visible.extend(self.home_featured_tracks());
                visible.extend(self.home_feed_tracks().iter().take(5).cloned());
                visible.extend(self.home_release_tracks().iter().take(5).cloned());
            }
            ActiveTab::Likes => {
                let start = self.list_page * views::PAGE_SIZE;
                visible.extend(self.liked_tracks.iter().skip(start).take(16).cloned());
            }
            ActiveTab::Stream => {
                let start = self.list_page * views::PAGE_SIZE;
                visible.extend(self.stream_feed.iter().skip(start).take(16).cloned());
            }
            ActiveTab::Search => {
                let start = self.list_page * views::PAGE_SIZE;
                visible.extend(self.search_results.iter().skip(start).take(16).cloned());
            }
            ActiveTab::History => {
                let start = self.list_page * views::PAGE_SIZE;
                visible.extend(self.history_tracks.iter().skip(start).take(16).cloned());
            }
            ActiveTab::PlaylistDetail(idx) => {
                if let Some(pl) = self.playlists.get(idx) {
                    let start = self.list_page * views::PAGE_SIZE;
                    visible.extend(pl.tracks.iter().skip(start).take(16).cloned());
                }
            }
            _ => {}
        }
        // Also prefetch first 6 upcoming queue items for the right panel
        if !self.active_queue.is_empty() {
            let start = self
                .snapshot
                .queue_index
                .min(self.active_queue.len().saturating_sub(1));
            visible.extend(self.active_queue[start..].iter().take(6).cloned());
        }
        self.prefetch_tracks(&visible, 24)
    }

    fn fetch_lyrics_for_track(&mut self, track: &Track) -> Task<Message> {
        if self.lyrics_track_id == Some(track.id)
            && !matches!(self.lyrics_state, LyricsState::Idle)
        {
            return Task::none();
        }
        self.lyrics_track_id = Some(track.id);
        self.lyrics_state = LyricsState::Loading;
        let id = track.id;
        let title = track.title.clone();
        let artist = track.artist.clone();
        let duration_ms = track.duration_ms;
        let client = self.media_http.clone();
        Task::perform(
            media::fetch_lyrics(client, title, artist, duration_ms),
            move |state| Message::LyricsLoaded(id, state),
        )
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::WindowOpened(id) => {
                self.main_window = Some(id);
                self.prefetch_visible_media()
            }
            Message::WindowResized(size) => {
                self.window_width = size.width;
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
                    self.display_position_ms = self.display_position_ms.saturating_add(125);
                    self.anim_phase = (self.anim_phase + 0.38) % (std::f32::consts::TAU * 4.0);
                }
                Task::none()
            }
            Message::ArtworkLoaded(id, maybe_handle) => {
                if let Some(handle) = maybe_handle {
                    if self.artwork_cache.len() >= MAX_ARTWORK_CACHE {
                        if let Some(&evict_id) = self.artwork_cache.keys().next() {
                            self.artwork_cache.remove(&evict_id);
                            self.artwork_requested.remove(&evict_id);
                        }
                    }
                    self.artwork_cache.insert(id, handle);
                }
                Task::none()
            }
            Message::WaveformLoaded(id, maybe_samples) => {
                if let Some(samples) = maybe_samples {
                    if self.waveform_cache.len() >= MAX_WAVEFORM_CACHE {
                        if let Some(&evict_id) = self.waveform_cache.keys().next() {
                            self.waveform_cache.remove(&evict_id);
                            self.waveform_requested.remove(&evict_id);
                        }
                    }
                    self.waveform_cache.insert(id, samples);
                }
                Task::none()
            }
            Message::LyricsLoaded(id, state) => {
                if self.lyrics_track_id == Some(id) {
                    self.lyrics_state = state;
                }
                Task::none()
            }
            Message::CoreEvent(ev) => self.handle_core_event(ev),
            Message::SelectTab(tab) => {
                self.active_tab = tab;
                self.fullscreen_player = false;
                self.list_page = 0;
                self.confirm_logout = false;
                self.confirm_clear_cache = false;
                if tab == ActiveTab::Lyrics {
                    if let Some(track) = self.snapshot.current_track.clone() {
                        return Task::batch([
                            self.prefetch_visible_media(),
                            self.fetch_lyrics_for_track(&track),
                        ]);
                    }
                }
                self.prefetch_visible_media()
            }
            Message::SearchQueryChanged(q) => {
                self.search_query = q;
                Task::none()
            }
            Message::ClearSearch => {
                self.search_query.clear();
                self.is_searching = false;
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
                        self.is_searching = true;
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
            Message::ClearLikesFilter => {
                self.likes_filter.clear();
                self.list_page = 0;
                Task::none()
            }
            Message::SetPage(p) => {
                self.list_page = p;
                self.prefetch_visible_media()
            }
            Message::ToggleRightPanel => {
                if self.window_width < 1120.0 {
                    // On compact/tiled windows, open Queue directly in the center pane (3A)
                    self.fullscreen_player = false;
                    self.active_tab = if self.active_tab == ActiveTab::Queue {
                        ActiveTab::Home
                    } else {
                        ActiveTab::Queue
                    };
                } else {
                    self.show_right_panel = !self.show_right_panel;
                }
                Task::none()
            }
            Message::SetRightPanelMode(mode) => {
                if self.window_width < 1120.0 {
                    self.fullscreen_player = false;
                    self.active_tab = match mode {
                        RightPanelMode::Queue => ActiveTab::Queue,
                        RightPanelMode::Lyrics => ActiveTab::Lyrics,
                    };
                } else {
                    self.right_panel_mode = mode;
                    self.show_right_panel = true;
                }
                if mode == RightPanelMode::Lyrics {
                    if let Some(track) = self.snapshot.current_track.clone() {
                        return self.fetch_lyrics_for_track(&track);
                    }
                }
                Task::none()
            }
            Message::KeyShortcut(action) => match action {
                ShortcutAction::Escape => {
                    if self.fullscreen_player {
                        self.fullscreen_player = false;
                    } else if self.confirm_logout || self.confirm_clear_cache {
                        self.confirm_logout = false;
                        self.confirm_clear_cache = false;
                    } else if self.status_banner.is_some() {
                        self.status_banner = None;
                        self.pending_captcha = None;
                    }
                    Task::none()
                }
                ShortcutAction::FocusSearch => {
                    self.fullscreen_player = false;
                    text_input::focus(search_input_id())
                }
                ShortcutAction::TogglePlayPause => {
                    let _ = self.cmd_tx.send(PlayerCommand::TogglePlayPause);
                    Task::none()
                }
                ShortcutAction::SeekRelative(delta_ms) => {
                    if let Some(track) = &self.snapshot.current_track {
                        let cur = self.display_position_ms as i64;
                        let target = (cur + delta_ms).clamp(0, track.duration_ms as i64) as u64;
                        self.display_position_ms = target;
                        let _ = self.cmd_tx.send(PlayerCommand::Seek(target));
                    }
                    Task::none()
                }
            },
            Message::ToggleFullscreenPlayer => {
                self.fullscreen_player = !self.fullscreen_player;
                if self.fullscreen_player {
                    if let Some(track) = self.snapshot.current_track.clone() {
                        return self.fetch_lyrics_for_track(&track);
                    }
                }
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
            Message::HeroStep(delta) => {
                let len = self.home_featured_tracks().len().clamp(1, 5) as isize;
                self.hero_index = ((self.hero_index as isize + delta).rem_euclid(len)) as usize;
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
                self.prefetch_visible_media()
            }
            Message::PlayMixCard(idx) => {
                match idx {
                    0 => {
                        if !self.liked_tracks.is_empty() {
                            let tracks = self.liked_tracks.clone();
                            let _ = self.cmd_tx.send(PlayerCommand::SetShuffle(true));
                            self.start_queue(tracks, 0);
                        } else {
                            self.active_tab = ActiveTab::Likes;
                        }
                    }
                    1 => {
                        if !self.stream_feed.is_empty() {
                            let tracks = self.stream_feed.clone();
                            self.start_queue(tracks, 0);
                        } else {
                            self.active_tab = ActiveTab::Stream;
                            let _ = self.cmd_tx.send(PlayerCommand::SyncAccount);
                        }
                    }
                    2 => {
                        if !self.history_tracks.is_empty() {
                            let tracks = self.history_tracks.clone();
                            self.start_queue(tracks, 0);
                        } else {
                            self.active_tab = ActiveTab::History;
                        }
                    }
                    _ => {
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
                self.prefetch_visible_media()
            }
            Message::PlayFeedTrack(idx) => {
                let tracks = self.home_feed_tracks().to_vec();
                self.start_queue(tracks, idx);
                self.prefetch_visible_media()
            }
            Message::PlayReleaseTrack(idx) => {
                let tracks = self.home_release_tracks().to_vec();
                self.start_queue(tracks, idx);
                self.prefetch_visible_media()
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
                self.prefetch_visible_media()
            }
            Message::ShufflePlayActiveList => {
                let tracks = self.active_tab_tracks();
                if !tracks.is_empty() {
                    let _ = self.cmd_tx.send(PlayerCommand::SetShuffle(true));
                    self.start_queue(tracks, 0);
                }
                self.prefetch_visible_media()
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
            Message::ToggleLikeTrack(track) => {
                let _ = self
                    .cmd_tx
                    .send(PlayerCommand::ToggleLikeTrack(Box::new(track)));
                Task::none()
            }
            Message::OpenCurrentInBrowser => {
                if let Some(track) = &self.snapshot.current_track {
                    if track.permalink_url.starts_with("https://") {
                        open_url_default_browser(&track.permalink_url);
                        self.status_banner = Some(format!(
                            "Открыто на SoundCloud: {} — {}",
                            track.artist, track.title
                        ));
                    }
                }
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
                    "Открываем окно входа в браузере (автоматически закроется после авторизации)..."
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
                if !self.confirm_logout {
                    self.confirm_logout = true;
                    return Task::none();
                }
                self.confirm_logout = false;
                self.username = None;
                self.liked_tracks.clear();
                self.playlists.clear();
                self.stream_feed.clear();
                self.status_banner = Some("Вы вышли из аккаунта SoundCloud.".into());
                let _ = self.cmd_tx.send(PlayerCommand::Logout);
                Task::none()
            }
            Message::SyncAccount => {
                if self.is_syncing {
                    return Task::none();
                }
                self.is_syncing = true;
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
                self.media_http = media::build_media_http_client(self.config.proxy_url.as_deref());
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
                if !self.confirm_clear_cache {
                    self.confirm_clear_cache = true;
                    return Task::none();
                }
                self.confirm_clear_cache = false;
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

    fn handle_core_event(&mut self, ev: CoreEvent) -> Task<Message> {
        match ev {
            CoreEvent::StateChanged(snap) => {
                self.display_position_ms = snap.position_ms;
                self.snapshot = snap;
                Task::none()
            }
            CoreEvent::TrackStarted(track) => {
                self.display_position_ms = 0;
                if self.active_queue.is_empty() {
                    self.active_queue = vec![(*track).clone()];
                }
                // Update in-memory history immediately without blocking on redb disk I/O
                self.history_tracks.retain(|t| t.id != track.id);
                self.history_tracks.insert(0, (*track).clone());
                if self.history_tracks.len() > 200 {
                    self.history_tracks.truncate(200);
                }

                let track_clone = (*track).clone();
                self.snapshot.current_track = Some(*track);
                self.snapshot.status = PlaybackStatus::Playing;

                let media_task = self.prefetch_tracks(&[track_clone.clone()], 1);
                let lyrics_task = self.fetch_lyrics_for_track(&track_clone);
                Task::batch([media_task, lyrics_task])
            }
            CoreEvent::AccountSynced(profile) => {
                self.username = Some(profile.username);
                self.is_syncing = false;
                self.status_banner = Some("Аккаунт SoundCloud синхронизирован!".into());
                Task::none()
            }
            CoreEvent::LikesUpdated(likes) => {
                self.liked_tracks = likes;
                self.is_syncing = false;
                self.prefetch_visible_media()
            }
            CoreEvent::PlaylistsUpdated(pls) => {
                self.playlists = pls;
                self.is_syncing = false;
                Task::none()
            }
            CoreEvent::StreamFeedUpdated(feed) => {
                self.stream_feed = feed;
                self.is_syncing = false;
                self.prefetch_visible_media()
            }
            CoreEvent::SearchResults { query, tracks } => {
                self.last_search_query = query;
                self.search_results = tracks;
                self.is_searching = false;
                self.status_banner = None;
                self.prefetch_visible_media()
            }
            CoreEvent::LikeToggled {
                track_id, liked, ..
            } => {
                for list in [
                    &mut self.stream_feed,
                    &mut self.search_results,
                    &mut self.history_tracks,
                    &mut self.active_queue,
                ] {
                    for t in list.iter_mut() {
                        if t.id == track_id {
                            t.liked = liked;
                        }
                    }
                }
                if let Some(cur) = &mut self.snapshot.current_track {
                    if cur.id == track_id {
                        cur.liked = liked;
                    }
                }
                Task::none()
            }
            CoreEvent::AuthStatusChanged {
                authenticated,
                username,
            } => {
                self.username = if authenticated { username } else { None };
                Task::none()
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
                Task::none()
            }
            CoreEvent::AudioCacheSizeUpdated(bytes) => {
                self.cache_size_bytes = bytes;
                Task::none()
            }
            CoreEvent::Error(err) => {
                self.is_searching = false;
                self.is_syncing = false;
                self.status_banner = Some(err);
                Task::none()
            }
            _ => Task::none(),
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
            window::resize_events().map(|(_id, size)| Message::WindowResized(size)),
            keyboard::on_key_press(|key, modifiers| match key {
                keyboard::Key::Named(keyboard::key::Named::Escape) => {
                    Some(Message::KeyShortcut(ShortcutAction::Escape))
                }
                keyboard::Key::Character(ref c)
                    if modifiers.command() && c.eq_ignore_ascii_case("f") =>
                {
                    Some(Message::KeyShortcut(ShortcutAction::FocusSearch))
                }
                keyboard::Key::Named(keyboard::key::Named::Space) if modifiers.command() => {
                    Some(Message::KeyShortcut(ShortcutAction::TogglePlayPause))
                }
                keyboard::Key::Named(keyboard::key::Named::ArrowLeft) if modifiers.command() => {
                    Some(Message::KeyShortcut(ShortcutAction::SeekRelative(-5_000)))
                }
                keyboard::Key::Named(keyboard::key::Named::ArrowRight) if modifiers.command() => {
                    Some(Message::KeyShortcut(ShortcutAction::SeekRelative(5_000)))
                }
                _ => None,
            }),
            core_events_subscription(self.event_tx.clone()),
            ui_commands_subscription(self.ui_cmd_rx.clone()),
        ];

        // Smooth 8 FPS animation + progress tick ONLY while window is OPEN and PLAYING (0% CPU in Game Mode!)
        if self.main_window.is_some() && self.snapshot.status == PlaybackStatus::Playing {
            subs.push(
                iced::time::every(Duration::from_millis(125)).map(|_| Message::ProgressTick),
            );
        }

        Subscription::batch(subs)
    }
}

fn open_url_default_browser(url: &str) {
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("cmd")
        .args(["/C", "start", "", url])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();

    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open")
        .arg(url)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();

    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open")
        .arg(url)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

fn open_main_window() -> (window::Id, Task<window::Id>) {
    window::open(window::Settings {
        size: Size::new(1280.0, 780.0),
        min_size: Some(Size::new(720.0, 520.0)),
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

        let _ = ui.handle_core_event(CoreEvent::StreamFeedUpdated(vec![sample_track(
            99,
            "afterglow",
            "velnt",
        )]));
        assert_eq!(ui.home_featured_tracks().len(), 1);
        assert_eq!(ui.home_featured_tracks()[0].id, 99);

        let _ = std::fs::remove_dir_all(dir);
    }
}
