mod artwork;
mod core_events;
mod extras;
mod theme;
mod update;
mod views;
mod widgets;

use futures_util::SinkExt;
use iced::keyboard;
use iced::widget::{image, scrollable, text_input};
use iced::{window, Element, Size, Subscription, Task, Theme};
use scpulse_core::lyrics::LyricsState;
use scpulse_core::{
    AppConfig, ArtistProfile, CoreEvent, FavoriteArtist, OsdCorner, PlaybackStatus, PlayerCommand,
    PlayerSnapshot, Playlist, RepeatMode, Track, UiWindowCommand,
};
use scpulse_sc::media::{self, MediaHttpClient};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tokio::sync::{broadcast, mpsc};
use tracing::info;

fn mix_backdrop(bytes: &[u8]) -> Option<image::Handle> {
    let cover = ::image::load_from_memory(bytes)
        .ok()?
        .resize_to_fill(112, 112, ::image::imageops::FilterType::Triangle)
        .into_rgba8();
    let blurred = ::image::imageops::blur(&cover, 2.7);
    Some(image::Handle::from_rgba(112, 112, blurred.into_raw()))
}

fn playable_tracks(tracks: &[Track]) -> impl DoubleEndedIterator<Item = &Track> {
    tracks
        .iter()
        .filter(|track| scpulse_sc::has_supported_stream(track))
}

const MAX_ARTWORK_CACHE: usize = 600;
const MAX_WAVEFORM_CACHE: usize = 250;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BannerAction {
    None,
    Relogin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    Home,
    ForYou,
    Stream,
    Likes,
    Playlists,
    PlaylistDetail(usize),
    History,
    Stats,
    Search,
    Queue,
    Lyrics,
    Artist,
    Artists,
    Equalizer,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RightPanelMode {
    Queue,
    Lyrics,
}

#[derive(Debug, Clone)]
pub struct HdArtworkBundle {
    pub handle: image::Handle,
    pub blurred: Option<image::Handle>,
    pub accent: iced::Color,
}

#[derive(Debug, Clone)]
pub enum Message {
    Overlay,
    OverlayDrag,
    OverlayReady,
    QueueMenu(usize),
    TrackMenu(Option<Box<Track>>),
    Similar(Vec<u64>, Option<(u64, String)>, String),
    BlockArtist(Option<u64>, String),
    BlockTrack(u64, String),
    DragStart(Option<u64>, usize, u64),
    DragOver(Option<u64>, usize),
    DragLeave(Option<u64>, usize),
    DragFinish,
    DragCancel,
    QueuePage(usize),
    Period(scpulse_core::Period),
    Palette(scpulse_core::config::Palette),
    Dynamic(bool),
    ColorInput(bool, String),
    ApplyColors,
    Karaoke(bool),
    ConsentDiscord(bool),
    ToggleDuck,
    WindowOpened(window::Id),
    WindowCloseRequested(window::Id),
    Resize(window::Id, Size),
    DragWindow,
    MinimizeWindow,
    ToggleMaximizeWindow,
    CloseWindow,
    UiCommand(UiWindowCommand),
    CoreEvent(CoreEvent),
    FrameTick(Instant),
    SmoothWheel(f32),
    MainScrolled(scrollable::Viewport),

    // Async Media Hydration
    MixCoverLoaded(String, u64, Option<image::Handle>),
    ArtworkLoaded(u64, Option<image::Handle>),
    HdArtworkLoaded(u64, Option<HdArtworkBundle>),
    ArtistAvatarLoaded(u64, Option<image::Handle>),
    UserAvatarLoaded(String, Option<image::Handle>),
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
    #[allow(dead_code)]
    KeyShortcut(ShortcutAction),

    // Home Dashboard Interactions
    SelectHero(usize),
    HeroStep(isize),
    PlayHero,
    PlayMixCard(u8),
    PlayFeedTrack(usize),
    PlayReleaseTrack(usize),
    PlayQueueAt(usize),

    // Artist Profile
    OpenArtist {
        artist_id: Option<u64>,
        artist_name: String,
        track_permalink_url: Option<String>,
    },
    ArtistBack,
    ToggleArtistShowAllPopular,
    PlayArtistPopular(usize),
    ShuffleArtistTracks,
    PlayArtistLatest(usize),
    ToggleFavoriteArtist(FavoriteArtist),
    StartMyWave(bool),
    PlayGenreMix {
        title: String,
        query: String,
    },
    PlayForgottenLikes,
    OpenExternalUrl(String),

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
    ToggleWinterMode(bool),
    ToggleFullscreenVisualizer(bool),
    SetCrossfadeSecs(u8),
    CheckForUpdates,
    UpdateCheckFinished(Option<(String, String)>, bool),

    // Real-time 5-band Equalizer
    ToggleEqualizer(bool),
    SelectEqPreset(&'static str, [f32; 5]),
    EqBandChanged(usize, f32),
    ResetEqualizer,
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

pub(crate) fn main_scroll_id() -> scrollable::Id {
    scrollable::Id::new("scpulse-main-scroll")
}

pub(crate) fn lyrics_scroll_id() -> scrollable::Id {
    scrollable::Id::new("scpulse-lyrics-scroll")
}

pub struct GuiLaunchArgs {
    pub config: AppConfig,
    pub username: Option<String>,
    pub user_avatar_url: Option<String>,
    pub liked_tracks: Vec<Track>,
    pub playlists: Vec<Playlist>,
    pub history_tracks: Vec<Track>,
    pub favorite_artists: Vec<FavoriteArtist>,
    pub output_devices: Vec<String>,
    pub cache_size_bytes: u64,
    pub cmd_tx: mpsc::UnboundedSender<PlayerCommand>,
    pub event_tx: broadcast::Sender<CoreEvent>,
    pub ui_cmd_rx: mpsc::UnboundedReceiver<UiWindowCommand>,
    pub bass_level: Arc<AtomicU32>,
    pub start_minimized: bool,
}

pub struct ScPulseUi {
    pub(crate) config: AppConfig,
    cmd_tx: mpsc::UnboundedSender<PlayerCommand>,
    event_tx: broadcast::Sender<CoreEvent>,
    ui_cmd_rx: Arc<Mutex<Option<mpsc::UnboundedReceiver<UiWindowCommand>>>>,
    media_http: MediaHttpClient,

    main_window: Option<window::Id>,
    overlay: Option<window::Id>,
    menu: Option<Box<Track>>,
    drag: Option<(Option<u64>, usize, u64, usize)>,
    queue_page: usize,
    transition: Option<Instant>,
    period: scpulse_core::Period,
    report: Option<Box<scpulse_core::Report>>,
    prefs: scpulse_core::Preferences,
    top_artists: std::cell::OnceCell<Vec<views::ArtistSummary>>,
    filtered: std::cell::OnceCell<Vec<usize>>,
    accent_input: String,
    background_input: String,
    pub(crate) window_width: f32,
    pub(crate) anim_phase: f32,
    pub(crate) bg_time: f64,
    pub(crate) bass_level: Arc<AtomicU32>,
    pub(crate) bass_energy: f32,
    pub(crate) bass_travel: f64,
    pub(crate) active_tab: ActiveTab,
    pub(crate) previous_tab: ActiveTab,
    pub(crate) eq_return_tab: ActiveTab,
    pub(crate) eq_return_fullscreen: bool,
    pub(crate) list_page: usize,
    pub(crate) hero_index: usize,
    pub(crate) show_right_panel: bool,
    pub(crate) right_panel_mode: RightPanelMode,
    pub(crate) fullscreen_player: bool,

    pub(crate) username: Option<String>,
    user_avatar_url: Option<String>,
    pub(crate) user_avatar: Option<image::Handle>,
    pub(crate) liked_tracks: Vec<Track>,
    pub(crate) playlists: Vec<Playlist>,
    pub(crate) stream_feed: Vec<Track>,
    pub(crate) search_results: Vec<Track>,
    pub(crate) history_tracks: Vec<Track>,
    pub(crate) favorite_artists: Vec<FavoriteArtist>,
    pub(crate) wave_tracks: Vec<Track>,
    pub(crate) wave_loading: bool,
    pub(crate) active_queue: Vec<Track>,
    pub(crate) output_devices: Vec<String>,
    pub(crate) cache_size_bytes: u64,

    mix_covers: HashMap<String, (u64, image::Handle)>,
    pending_mixes: HashSet<String>,
    pub(crate) artwork_cache: HashMap<u64, image::Handle>,
    artwork_requested: HashSet<u64>,
    pub(crate) current_hd_artwork: Option<(u64, HdArtworkBundle)>,
    pub(crate) artist_profile: Option<ArtistProfile>,
    pub(crate) artist_loading: bool,
    pub(crate) artist_loading_name: Option<String>,
    pub(crate) artist_avatar_cache: HashMap<u64, image::Handle>,
    artist_avatar_requested: HashSet<u64>,
    pub(crate) artist_show_all_popular: bool,
    pub(crate) waveform_cache: HashMap<u64, Vec<f32>>,
    waveform_requested: HashSet<u64>,
    pub(crate) lyrics_track_id: Option<u64>,
    pub(crate) lyrics_state: LyricsState,
    pub(crate) lyrics_focus_idx: f32,
    pub(crate) lyrics_scroll_y: f32,

    pub(crate) search_query: String,
    pub(crate) last_search_query: String,
    pub(crate) search_from_for_you: bool,
    pub(crate) is_searching: bool,
    pub(crate) is_syncing: bool,
    pub(crate) likes_filter: String,
    pub(crate) manual_token_input: String,
    pub(crate) proxy_input: String,
    pub(crate) status_banner: Option<String>,
    pub(crate) banner_action: BannerAction,
    pub(crate) confirm_logout: bool,
    pub(crate) confirm_clear_cache: bool,
    pub(crate) available_update: Option<(String, String)>,
    pub(crate) update_check_status: Option<String>,

    pub(crate) snapshot: PlayerSnapshot,
    pub(crate) display_position_ms: u64,
    pub(crate) last_synced_pos_ms: u64,
    pub(crate) pos_frac_ms: f32,
    pub(crate) seek_preview_ms: Option<u64>,

    // VSync smooth animation & Chrome-like inertial scrolling state
    pub(crate) last_frame: Option<Instant>,
    pub(crate) scroll_current_y: f32,
    pub(crate) scroll_target_y: f32,
    pub(crate) scroll_max_y: f32,
    pub(crate) is_smooth_scrolling: bool,
}

impl ScPulseUi {
    fn boot(args: GuiLaunchArgs) -> (Self, Task<Message>) {
        let proxy_input = args.config.proxy_url.clone().unwrap_or_default();
        let initial_vol = args.config.volume;
        let start_minimized = args.start_minimized;
        let media_http = media::build_media_http_client(args.config.proxy_url.as_deref());

        let mut app = Self {
            overlay: None,
            menu: None,
            drag: None,
            queue_page: 0,
            transition: None,
            period: Default::default(),
            report: None,
            prefs: Default::default(),
            top_artists: Default::default(),
            filtered: Default::default(),
            accent_input: extras::hex(args.config.appearance.accent),
            background_input: extras::hex(args.config.appearance.background),
            config: args.config,
            cmd_tx: args.cmd_tx,
            event_tx: args.event_tx,
            ui_cmd_rx: Arc::new(Mutex::new(Some(args.ui_cmd_rx))),
            media_http,
            main_window: None,
            window_width: 1280.0,
            anim_phase: 0.0,
            bg_time: 0.0,
            bass_level: args.bass_level,
            bass_energy: 0.0,
            bass_travel: 0.0,
            active_tab: ActiveTab::Home,
            previous_tab: ActiveTab::Home,
            eq_return_tab: ActiveTab::Home,
            eq_return_fullscreen: false,
            list_page: 0,
            hero_index: 0,
            show_right_panel: true,
            right_panel_mode: RightPanelMode::Queue,
            fullscreen_player: false,
            username: args.username,
            user_avatar: None,
            user_avatar_url: args.user_avatar_url,
            liked_tracks: args.liked_tracks,
            playlists: args.playlists,
            stream_feed: Vec::new(),
            search_results: Vec::new(),
            history_tracks: args.history_tracks,
            favorite_artists: args.favorite_artists,
            wave_tracks: Vec::new(),
            wave_loading: false,
            active_queue: Vec::new(),
            output_devices: args.output_devices,
            cache_size_bytes: args.cache_size_bytes,
            mix_covers: HashMap::new(),
            pending_mixes: HashSet::new(),
            artwork_cache: HashMap::new(),
            artwork_requested: HashSet::new(),
            current_hd_artwork: None,
            artist_profile: None,
            artist_loading: false,
            artist_loading_name: None,
            artist_avatar_cache: HashMap::new(),
            artist_avatar_requested: HashSet::new(),
            artist_show_all_popular: false,
            waveform_cache: HashMap::new(),
            waveform_requested: HashSet::new(),
            lyrics_track_id: None,
            lyrics_state: LyricsState::Idle,
            lyrics_focus_idx: 0.0,
            lyrics_scroll_y: 0.0,
            search_query: String::new(),
            last_search_query: String::new(),
            search_from_for_you: false,
            is_searching: false,
            is_syncing: false,
            likes_filter: String::new(),
            manual_token_input: String::new(),
            proxy_input,
            status_banner: None,
            banner_action: BannerAction::None,
            confirm_logout: false,
            confirm_clear_cache: false,
            available_update: None,
            update_check_status: None,
            snapshot: PlayerSnapshot {
                volume: initial_vol,
                ..Default::default()
            },
            display_position_ms: 0,
            last_synced_pos_ms: 0,
            pos_frac_ms: 0.0,
            seek_preview_ms: None,
            last_frame: None,
            scroll_current_y: 0.0,
            scroll_target_y: 0.0,
            scroll_max_y: 4000.0,
            is_smooth_scrolling: false,
        };

        let update_client = app.media_http.clone();
        let update_task = Task::perform(media::fetch_latest_github_release(update_client), |res| {
            Message::UpdateCheckFinished(res, false)
        });
        let init_tasks = update_task;

        if start_minimized {
            (app, init_tasks)
        } else {
            let (id, open_task) = open_main_window();
            app.main_window = Some(id);
            (
                app,
                Task::batch([open_task.map(Message::WindowOpened), init_tasks]),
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

        let _ = self.cmd_tx.send(PlayerCommand::PlayQueue {
            tracks,
            start_index: idx,
        });
    }

    pub(crate) fn home_featured_tracks(&self) -> Vec<Track> {
        self.home_feed_tracks().take(5).cloned().collect()
    }

    pub(crate) fn home_feed_tracks(&self) -> impl Iterator<Item = &Track> {
        let source = if !self.stream_feed.is_empty() {
            &self.stream_feed
        } else if !self.liked_tracks.is_empty() {
            &self.liked_tracks
        } else {
            &self.history_tracks
        };
        playable_tracks(source).filter(|t| self.prefs.allows(t))
    }

    pub(crate) fn home_release_tracks(&self) -> impl Iterator<Item = &Track> {
        let source = if !self.liked_tracks.is_empty() {
            &self.liked_tracks
        } else if !self.stream_feed.is_empty() {
            &self.stream_feed
        } else {
            &self.history_tracks
        };
        playable_tracks(source).filter(|t| self.prefs.allows(t))
    }

    fn filtered_likes(&self) -> Option<&[usize]> {
        let filter = self.likes_filter.trim();
        if filter.is_empty() {
            return None;
        }
        Some(self.filtered.get_or_init(|| {
            let q = filter.to_lowercase();
            self.liked_tracks
                .iter()
                .enumerate()
                .filter_map(|(i, t)| {
                    (t.title.to_lowercase().contains(&q) || t.artist.to_lowercase().contains(&q))
                        .then_some(i)
                })
                .collect()
        }))
    }

    fn active_tab_tracks(&self) -> Vec<Track> {
        match self.active_tab {
            ActiveTab::Home => self.home_feed_tracks().cloned().collect(),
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
        theme::activate(
            self.config.appearance,
            self.current_hd_artwork.as_ref().and_then(|(id, b)| {
                (self.snapshot.current_track.as_ref()?.id == *id).then_some(b.accent)
            }),
        );
        if self.overlay == Some(_id) {
            return views::extras::overlay(self);
        }
        views::build_main_view(self)
    }

    fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![
            window::close_requests().map(Message::WindowCloseRequested),
            window::resize_events().map(|(id, size)| Message::Resize(id, size)),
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
            core_events_subscription(
                self.event_tx.clone(),
                self.cmd_tx.clone(),
                self.username.as_ref().map(|_| self.cmd_tx.clone()),
            ),
            ui_commands_subscription(self.ui_cmd_rx.clone()),
        ];

        if self.drag.is_some() {
            subs.push(iced::event::listen_with(|event, _, _| match event {
                iced::Event::Mouse(iced::mouse::Event::ButtonReleased(
                    iced::mouse::Button::Left,
                )) => Some(Message::DragFinish),
                iced::Event::Window(window::Event::Unfocused)
                | iced::Event::Mouse(iced::mouse::Event::CursorLeft) => Some(Message::DragCancel),
                _ => None,
            }));
        }
        // Adaptive FPS cap:
        // - Native VSync (`window::frames()`) ONLY while actively smooth-scrolling (144Hz buttery scroll!)
        // - 60 FPS (16ms) when Live Lyrics are visible during playback
        // - 20 FPS (50ms) during normal playback with window open (progress bar + wave pulse)
        // - 0 FPS (0% GPU/CPU) when paused or hidden to tray (Game Mode)
        if self.main_window.is_some() {
            let lyrics_visible = self.fullscreen_player
                || self.active_tab == ActiveTab::Lyrics
                || (self.show_right_panel
                    && self.window_width >= 1120.0
                    && self.right_panel_mode == RightPanelMode::Lyrics);

            if self.is_smooth_scrolling {
                subs.push(window::frames().map(Message::FrameTick));
            } else if self.transition.is_some()
                || (self.fullscreen_player && self.config.fullscreen_visualizer)
                || self.config.winter_mode
                || (self.snapshot.status == PlaybackStatus::Playing
                    && lyrics_visible
                    && matches!(self.lyrics_state, LyricsState::Synced(_)))
            {
                subs.push(
                    iced::time::every(std::time::Duration::from_millis(16)).map(Message::FrameTick),
                );
            } else if self.snapshot.status == PlaybackStatus::Playing {
                subs.push(
                    iced::time::every(std::time::Duration::from_millis(50)).map(Message::FrameTick),
                );
            }
        }

        Subscription::batch(subs)
    }
}

fn open_main_window() -> (window::Id, Task<window::Id>) {
    window::open(window::Settings {
        size: Size::new(1280.0, 780.0),
        min_size: Some(Size::new(720.0, 520.0)),
        decorations: false,
        resizable: true,
        icon: make_scpulse_window_icon(),
        exit_on_close_request: false,
        ..Default::default()
    })
}

fn make_scpulse_window_icon() -> Option<window::Icon> {
    let size = scpulse_core::icon::ICON_SIZE as u32;
    window::icon::from_rgba(scpulse_core::icon::icon_rgba(), size, size).ok()
}

/// Decodes HD album art bytes once off the UI thread to produce:
/// 1) the crisp original `image::Handle`,
/// 2) a smooth 96x96 Gaussian-blurred dark backdrop for Fullscreen Live Lyrics (~36 KB RAM), and
/// 3) a vibrant dominant accent `Color` tuned for high contrast on dark surfaces.
fn build_hd_artwork_bundle(bytes: iced::advanced::image::Bytes) -> HdArtworkBundle {
    let handle = image::Handle::from_bytes(bytes.clone());
    let Ok(dyn_img) = ::image::load_from_memory(&bytes) else {
        return HdArtworkBundle {
            handle,
            blurred: None,
            accent: theme::colors().accent,
        };
    };

    // 1. Dominant vibrant accent extraction from 32x32 sample
    let tiny = dyn_img
        .resize_exact(32, 32, ::image::imageops::FilterType::Triangle)
        .to_rgb8();
    let mut buckets = [(0.0f32, 0.0f32, 0.0f32, 0.0f32); 12]; // (w_sum, r_sum, g_sum, b_sum)
    for p in tiny.pixels() {
        let r = p[0] as f32 / 255.0;
        let g = p[1] as f32 / 255.0;
        let b = p[2] as f32 / 255.0;
        let max_c = r.max(g).max(b);
        let min_c = r.min(g).min(b);
        let delta = max_c - min_c;
        let lum = (max_c + min_c) * 0.5;
        if delta < 0.08 || !(0.08..=0.92).contains(&lum) {
            continue;
        }
        let sat = delta / (1.0 - (2.0 * lum - 1.0).abs()).max(0.001);
        let hue_deg = if (max_c - r).abs() < 1e-5 {
            60.0 * (((g - b) / delta).rem_euclid(6.0))
        } else if (max_c - g).abs() < 1e-5 {
            60.0 * (((b - r) / delta) + 2.0)
        } else {
            60.0 * (((r - g) / delta) + 4.0)
        };
        let b_idx = ((hue_deg / 30.0) as usize).min(11);
        let weight = sat * sat * (1.0 - (lum - 0.52).abs() * 1.3).max(0.15);
        buckets[b_idx].0 += weight;
        buckets[b_idx].1 += r * weight;
        buckets[b_idx].2 += g * weight;
        buckets[b_idx].3 += b * weight;
    }

    let best = buckets
        .iter()
        .max_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal))
        .copied()
        .unwrap_or((0.0, 0.0, 0.0, 0.0));

    let accent = if best.0 > 0.5 {
        let r = best.1 / best.0;
        let g = best.2 / best.0;
        let b = best.3 / best.0;
        // Lift luminance into a vivid, readable UI accent range while preserving true hue
        let max_c = r.max(g).max(b).max(0.001);
        let min_c = r.min(g).min(b);
        let scale = (0.95 / max_c).clamp(1.0, 2.2);
        let nr = (r * scale).clamp(0.0, 1.0);
        let ng = (g * scale).clamp(0.0, 1.0);
        let nb = (b * scale).clamp(0.0, 1.0);
        // Gentle pastel lift so dark blues/reds stay legible on obsidian black
        let lift = if (max_c - min_c) > 0.25 { 0.16 } else { 0.22 };
        iced::Color::from_rgb(
            (nr + (1.0 - nr) * lift).clamp(0.25, 1.0),
            (ng + (1.0 - ng) * lift).clamp(0.25, 1.0),
            (nb + (1.0 - nb) * lift).clamp(0.25, 1.0),
        )
    } else {
        theme::colors().accent
    };

    // 2. Smooth 96x96 Gaussian-blurred dark backdrop (36 KB RAM, stretched smoothly by Vulkan)
    let small = dyn_img
        .resize_exact(96, 96, ::image::imageops::FilterType::Triangle)
        .to_rgba8();
    let mut blurred_img = ::image::imageops::blur(&small, 7.5);
    for p in blurred_img.pixels_mut() {
        // Darken & slightly boost chroma so the blurred cover glows richly behind white lyrics
        p[0] = ((p[0] as f32) * 0.44) as u8;
        p[1] = ((p[1] as f32) * 0.44) as u8;
        p[2] = ((p[2] as f32) * 0.44) as u8;
        p[3] = 255;
    }
    let blurred = Some(image::Handle::from_rgba(96, 96, blurred_img.into_raw()));

    HdArtworkBundle {
        handle,
        blurred,
        accent,
    }
}

fn subscribe_and_sync(
    tx: &broadcast::Sender<CoreEvent>,
    startup: Option<mpsc::UnboundedSender<PlayerCommand>>,
) -> broadcast::Receiver<CoreEvent> {
    let rx = tx.subscribe();
    if let Some(cmd) = startup {
        let _ = cmd.send(PlayerCommand::SyncAccount);
    }
    rx
}

fn core_events_subscription(
    tx: broadcast::Sender<CoreEvent>,
    cmd: mpsc::UnboundedSender<PlayerCommand>,
    startup: Option<mpsc::UnboundedSender<PlayerCommand>>,
) -> Subscription<Message> {
    Subscription::run_with_id(
        "scpulse-core-events",
        iced::stream::channel(64, move |mut output| async move {
            let mut rx = subscribe_and_sync(&tx, startup);
            let _ = cmd.send(PlayerCommand::LoadPreferences);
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
            title: title.to_string(),
            artist: artist.to_string(),
            artist_id: None,
            duration_ms: 180_000,
            playback_count: None,
            artwork_url: None,
            waveform_url: None,
            permalink_url: format!("https://soundcloud.com/test/{id}"),
            liked: false,
            track_authorization: None,
            transcodings: vec![scpulse_core::Transcoding {
                preview_ms: None,
                url: "https://example.test/stream".into(),
                protocol: scpulse_core::StreamProtocol::Hls,
                mime_type: "audio/mpeg".into(),
                preset: "mp3".into(),
                quality: "sq".into(),
            }],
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
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
        let (event_tx, _) = broadcast::channel(16);
        let (_ui_tx, ui_cmd_rx) = mpsc::unbounded_channel();

        let (ui, _task) = ScPulseUi::boot(GuiLaunchArgs {
            config: AppConfig::default(),
            username: Some("tester".into()),
            user_avatar_url: None,
            liked_tracks: vec![
                sample_track(1, "Velvet Arithmetic", "Juno Arkwright"),
                sample_track(2, "hollow", "mirai"),
            ],
            playlists: Vec::new(),
            history_tracks: Vec::new(),
            favorite_artists: Vec::new(),
            output_devices: Vec::new(),
            cache_size_bytes: 0,
            cmd_tx,
            event_tx,
            ui_cmd_rx,
            bass_level: Arc::new(AtomicU32::new(0)),
            start_minimized: true,
        });
        (ui, cmd_rx, dir)
    }

    #[test]
    fn extra_views_and_commands() {
        use scpulse_core::{Period, Report};
        let (mut ui, mut commands, dir) = make_test_ui();
        let main = window::Id::unique();
        ui.main_window = Some(main);
        let t = ui.liked_tracks[0].clone();
        assert!(!ui.config.discord_duck);
        let _ = ui.update(Message::TrackMenu(Some(Box::new(t.clone()))));
        drop(ui.view(main));
        let _ = ui.update(Message::Similar(vec![1], None, "Похожие".into()));
        assert!(matches!(
            commands.try_recv(),
            Ok(PlayerCommand::Similar { .. })
        ));
        assert!(ui.menu.is_none());
        let _ = ui.update(Message::Period(Period::Report(2025)));
        assert!(matches!(
            commands.try_recv(),
            Ok(PlayerCommand::Report(Period::Report(2025)))
        ));
        let mut report = Report {
            ms: 70000,
            plays: 1,
            unique: 1,
            days: 1,
            ..Default::default()
        };
        report.months[0] = 70000;
        let _ = ui.handle_core_event(CoreEvent::Report(Period::Report(2025), Box::new(report)));
        ui.snapshot.current_track = Some(t.clone());
        ui.active_queue = vec![t; 120];
        ui.lyrics_state = LyricsState::Synced(scpulse_core::lyrics::parse_lrc(
            "[00:00.00]<00:00.00>one <00:01.00>two",
        ));
        for tab in [
            ActiveTab::Stats,
            ActiveTab::Settings,
            ActiveTab::ForYou,
            ActiveTab::Queue,
            ActiveTab::Lyrics,
            ActiveTab::Likes,
        ] {
            ui.active_tab = tab;
            drop(ui.view(main));
        }
        let _ = ui.update(Message::DragStart(None, 2, 1));
        let _ = ui.update(Message::DragOver(Some(4), 5));
        let _ = ui.update(Message::DragFinish);
        assert!(commands.try_recv().is_err());
        let _ = ui.update(Message::DragStart(None, 2, 1));
        let _ = ui.update(Message::DragOver(None, 4));
        let _ = ui.update(Message::DragFinish);
        assert!(matches!(
            commands.try_recv(),
            Ok(PlayerCommand::MoveTrack { from: 2, to: 4, .. })
        ));
        let _ = ui.update(Message::Overlay);
        let overlay = ui.overlay.unwrap();
        drop(ui.view(overlay));
        let _ = ui.update(Message::Resize(overlay, Size::new(340., 84.)));
        assert_eq!(ui.window_width, 1280.);
        let _ = ui.update(Message::WindowCloseRequested(overlay));
        assert!(ui.overlay.is_none());
        assert_eq!(ui.main_window, Some(main));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn cover_track_is_requested_first_when_opening_a_mix() {
        let (mut ui, mut commands, dir) = make_test_ui();
        let query = "night chill".to_string();
        ui.main_window = Some(window::Id::unique());
        ui.pending_mixes.insert(query.clone());
        let _ = ui.update(Message::MixCoverLoaded(
            query.clone(),
            42,
            Some(image::Handle::from_rgba(1, 1, vec![255; 4])),
        ));
        let _ = ui.update(Message::PlayGenreMix {
            query,
            title: "Night".into(),
        });
        assert!(matches!(
            commands.try_recv(),
            Ok(PlayerCommand::PlayGenreMix {
                first_id: Some(42),
                ..
            })
        ));
        let _ = std::fs::remove_dir(dir);
    }

    #[test]
    fn hidden_player_skips_media_and_logout_resets_library() {
        let (mut ui, _, dir) = make_test_ui();
        let track = sample_track(1, "demo", "artist");
        let _ = ui.handle_core_event(CoreEvent::TrackStarted(Box::new(track.clone())));
        assert!(ui.artwork_requested.is_empty() && ui.waveform_requested.is_empty());
        assert!(ui.lyrics_track_id.is_none());
        assert_eq!(ui.history_tracks[0].id, 1);
        ui.wave_tracks.push(track);
        let _ = ui.handle_core_event(CoreEvent::AuthStatusChanged {
            authenticated: false,
            username: None,
        });
        assert!(
            ui.wave_tracks.is_empty() && ui.history_tracks.is_empty() && ui.liked_tracks.is_empty()
        );
        assert!(ui.snapshot.current_track.is_none());
        let _ = std::fs::remove_dir_all(dir);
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
    fn tray_startup_sync_and_partial_failure() {
        let (mut ui, mut commands, dir) = make_test_ui();
        let mut events = subscribe_and_sync(&ui.event_tx, Some(ui.cmd_tx.clone()));
        assert!(matches!(
            commands.try_recv(),
            Ok(PlayerCommand::SyncAccount)
        ));
        assert!(commands.try_recv().is_err());
        ui.event_tx.send(CoreEvent::SyncStarted).unwrap();
        let _ = ui.handle_core_event(events.try_recv().unwrap());
        assert!(ui.is_syncing);
        let _ = ui.handle_core_event(CoreEvent::SyncFinished { ok: false });
        assert!(!ui.is_syncing);
        assert!(ui.status_banner.unwrap().contains("Не все"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn home_filters_unsupported_likes_without_changing_library_or_queue_indices() {
        let (mut ui, mut rx, dir) = make_test_ui();
        ui.liked_tracks[0].transcodings.clear();
        assert_eq!(ui.home_featured_tracks()[0].id, 2);
        let _ = ui.update(Message::PlayFeedTrack(0));
        let PlayerCommand::PlayQueue {
            tracks,
            start_index,
        } = rx.try_recv().unwrap()
        else {
            panic!()
        };
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[start_index].id, 2);
        assert_eq!(ui.liked_tracks.len(), 2);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn queue_and_playback_controls_update_state() {
        let (mut ui, mut rx, dir) = make_test_ui();

        let _ = ui.update(Message::PlayFeedTrack(1));
        let _ = ui.handle_core_event(CoreEvent::QueueUpdated(ui.liked_tracks.clone()));
        assert_eq!(ui.active_queue.len(), 2);
        assert!(matches!(
            rx.try_recv().unwrap(),
            PlayerCommand::PlayQueue { start_index: 1, .. }
        ));

        let _ = ui.update(Message::SeekToMs(42_000));
        assert_eq!(ui.display_position_ms, 42_000);
        assert!(matches!(
            rx.try_recv().unwrap(),
            PlayerCommand::Seek(42_000)
        ));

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
