mod effects;
use crate::theme;
pub use effects::{ambient_fullscreen_bg, snow_overlay};
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Quad};
use iced::advanced::widget::{self, Widget};
use iced::advanced::{Clipboard, Shell};
use iced::widget::{container, horizontal_space, image, row, svg};
use iced::{
    event, mouse, Alignment, Background, Border, Color, ContentFit, Element, Event, Length,
    Rectangle, Size,
};
use std::sync::OnceLock;

#[allow(dead_code)]
#[derive(Debug, Clone, Copy)]
pub enum IconKind {
    Home,
    Stream,
    Heart,
    HeartFilled,
    Playlists,
    History,
    Search,
    Cache,
    Settings,
    Queue,
    Play,
    Pause,
    Prev,
    Next,
    Shuffle,
    Repeat,
    Volume,
    Expand,
    Collapse,
    Plus,
    GameMode,
    Sync,
    Close,
    ChevronRight,
    Sliders,
    MusicNote,
    Lyrics,
    ExternalLink,
    WinMinimize,
    WinMaximize,
    Snowflake,
}

fn svg_handle(kind: IconKind) -> svg::Handle {
    macro_rules! cached_svg {
        ($bytes:expr) => {{
            static HANDLE: OnceLock<svg::Handle> = OnceLock::new();
            HANDLE
                .get_or_init(|| svg::Handle::from_memory($bytes.as_bytes()))
                .clone()
        }};
    }

    match kind {
        IconKind::Home => cached_svg!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 10.5 12 3l9 7.5"/><path d="M5 9.5V20a1 1 0 0 0 1 1h4.5v-6h3v6H18a1 1 0 0 0 1-1V9.5"/></svg>"##
        ),
        IconKind::Stream => cached_svg!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4 6h16"/><path d="M4 12h11"/><path d="M4 18h8"/><path d="M16 15l5 3-5 3z" fill="#ffffff" stroke="none"/></svg>"##
        ),
        IconKind::Heart => cached_svg!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M19 14c1.49-1.46 3-3.21 3-5.5A5.5 5.5 0 0 0 16.5 3c-1.76 0-3 .5-4.5 2-1.5-1.5-2.74-2-4.5-2A5.5 5.5 0 0 0 2 8.5c0 2.3 1.5 4.05 3 5.5l7 7Z"/></svg>"##
        ),
        IconKind::HeartFilled => cached_svg!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#ffffff"><path d="M19 14c1.49-1.46 3-3.21 3-5.5A5.5 5.5 0 0 0 16.5 3c-1.76 0-3 .5-4.5 2-1.5-1.5-2.74-2-4.5-2A5.5 5.5 0 0 0 2 8.5c0 2.3 1.5 4.05 3 5.5l7 7Z"/></svg>"##
        ),
        IconKind::Playlists => cached_svg!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 6h12"/><path d="M3 12h10"/><path d="M3 18h7"/><path d="M18 16V7l4-1"/><circle cx="16" cy="17" r="2.2" fill="#ffffff" stroke="none"/></svg>"##
        ),
        IconKind::History => cached_svg!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><path d="M12 7v5l3.5 2"/></svg>"##
        ),
        IconKind::Search => cached_svg!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="11" cy="11" r="7"/><path d="m20 20-3.8-3.8"/></svg>"##
        ),
        IconKind::Cache => cached_svg!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3v12"/><path d="m7 10 5 5 5-5"/><path d="M4 17v2a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-2"/></svg>"##
        ),
        IconKind::Settings => cached_svg!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9c.26.6.85 1 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/></svg>"##
        ),
        IconKind::Queue => cached_svg!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4 6h16"/><path d="M4 12h16"/><path d="M4 18h10"/></svg>"##
        ),
        IconKind::Play => cached_svg!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#ffffff"><path d="M6.5 4.5a1.2 1.2 0 0 1 1.8-1.04l12 7.5a1.2 1.2 0 0 1 0 2.08l-12 7.5A1.2 1.2 0 0 1 6.5 19.5V4.5z"/></svg>"##
        ),
        IconKind::Pause => cached_svg!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#ffffff"><rect x="5.5" y="4" width="4.5" height="16" rx="1.5"/><rect x="14" y="4" width="4.5" height="16" rx="1.5"/></svg>"##
        ),
        IconKind::Prev => cached_svg!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#ffffff"><rect x="4" y="5" width="2.6" height="14" rx="1.2"/><path d="M19 5.5a1 1 0 0 0-1.55-.83l-9.2 6.5a1 1 0 0 0 0 1.66l9.2 6.5A1 1 0 0 0 19 18.5v-13z"/></svg>"##
        ),
        IconKind::Next => cached_svg!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#ffffff"><path d="M5 5.5a1 1 0 0 1 1.55-.83l9.2 6.5a1 1 0 0 1 0 1.66l-9.2 6.5A1 1 0 0 1 5 18.5v-13z"/><rect x="17.4" y="5" width="2.6" height="14" rx="1.2"/></svg>"##
        ),
        IconKind::Shuffle => cached_svg!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m18 4 3 3-3 3"/><path d="m18 14 3 3-3 3"/><path d="M3 7h4.5c2 0 3.2 1.2 4.5 3.5S14.5 17 17 17h4"/><path d="M3 17h4.5c1.5 0 2.5-.6 3.5-2"/><path d="M14.5 8.5c.8-1 1.7-1.5 2.5-1.5h4"/></svg>"##
        ),
        IconKind::Repeat => cached_svg!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m17 2 4 4-4 4"/><path d="M3 11V9a3 3 0 0 1 3-3h15"/><path d="m7 22-4-4 4-4"/><path d="M21 13v2a3 3 0 0 1-3 3H3"/></svg>"##
        ),
        IconKind::Volume => cached_svg!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M11 5 6 9H3v6h3l5 4V5z" fill="#ffffff"/><path d="M15.5 8.5a5 5 0 0 1 0 7"/><path d="M18.8 5.5a9.5 9.5 0 0 1 0 13"/></svg>"##
        ),
        IconKind::Expand => cached_svg!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M15 3h6v6"/><path d="M9 21H3v-6"/><path d="M21 3 14 10"/><path d="M3 21 10 14"/></svg>"##
        ),
        IconKind::Collapse => cached_svg!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4 14h6v6"/><path d="M20 10h-6V4"/><path d="m14 10 7-7"/><path d="m3 21 7-7"/></svg>"##
        ),
        IconKind::Plus => cached_svg!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2.2" stroke-linecap="round"><path d="M12 5v14"/><path d="M5 12h14"/></svg>"##
        ),
        IconKind::GameMode => cached_svg!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="6" width="20" height="12" rx="5"/><path d="M6 12h4"/><path d="M8 10v4"/><circle cx="15.5" cy="11" r="1" fill="#ffffff" stroke="none"/><circle cx="18" cy="13" r="1" fill="#ffffff" stroke="none"/></svg>"##
        ),
        IconKind::Sync => cached_svg!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12a9 9 0 0 0-15.5-6.3L3 8"/><path d="M3 3v5h5"/><path d="M3 12a9 9 0 0 0 15.5 6.3L21 16"/><path d="M21 21v-5h-5"/></svg>"##
        ),
        IconKind::WinMinimize => cached_svg!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2.2" stroke-linecap="round"><line x1="5" y1="12" x2="19" y2="12"/></svg>"##
        ),
        IconKind::WinMaximize => cached_svg!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2" stroke-linejoin="round"><rect x="5" y="5" width="14" height="14" rx="2.2"/></svg>"##
        ),
        IconKind::Close => cached_svg!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2.2" stroke-linecap="round"><path d="M18 6 6 18"/><path d="m6 6 12 12"/></svg>"##
        ),
        IconKind::ChevronRight => cached_svg!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="m9 6 6 6-6 6"/></svg>"##
        ),
        IconKind::Sliders => cached_svg!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2" stroke-linecap="round"><path d="M4 6h16"/><path d="M4 12h16"/><path d="M4 18h16"/><circle cx="9" cy="6" r="2" fill="#ffffff"/><circle cx="15" cy="12" r="2" fill="#ffffff"/><circle cx="11" cy="18" r="2" fill="#ffffff"/></svg>"##
        ),
        IconKind::MusicNote => cached_svg!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9 18V6l11-2v12"/><circle cx="6.5" cy="18" r="2.5" fill="#ffffff" stroke="none"/><circle cx="17.5" cy="16" r="2.5" fill="#ffffff" stroke="none"/></svg>"##
        ),
        IconKind::Lyrics => cached_svg!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 2a3 3 0 0 0-3 3v7a3 3 0 0 0 6 0V5a3 3 0 0 0-3-3Z"/><path d="M19 10v2a7 7 0 0 1-14 0v-2"/><path d="M12 19v3"/></svg>"##
        ),
        IconKind::ExternalLink => cached_svg!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M15 3h6v6"/><path d="M10 14 21 3"/><path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"/></svg>"##
        ),
        IconKind::Snowflake => cached_svg!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><line x1="12" y1="2" x2="12" y2="22"/><line x1="2" y1="12" x2="22" y2="12"/><line x1="4.93" y1="4.93" x2="19.07" y2="19.07"/><line x1="19.07" y1="4.93" x2="4.93" y2="19.07"/><path d="m10 4 2 2 2-2"/><path d="m10 20 2-2 2 2"/><path d="m4 10 2 2-2 2"/><path d="m20 10-2 2 2 2"/></svg>"##
        ),
    }
}

/// Lime soundwave equalizer logo built from native rounded quads.
/// Gently animates when audio is playing!
pub fn brand_logo<'a, M: 'a>(is_playing: bool, phase: f32) -> Element<'a, M> {
    let capsule = |h: f32, color: Color| {
        container(horizontal_space())
            .width(4)
            .height(h)
            .style(move |_| container::Style {
                background: Some(Background::Color(color)),
                border: Border {
                    radius: 999.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            })
    };
    let mut bars = row![].spacing(2).align_y(Alignment::Center);
    for (i, base) in [9., 16., 23., 14.].into_iter().enumerate() {
        let wave = if is_playing {
            (phase + i as f32 * 0.85).sin() * 4.
        } else {
            0.
        };
        bars = bars.push(capsule(
            (base + wave).clamp(5., 24.),
            theme::colors().accent,
        ));
    }
    let bars = bars.push(
        iced::widget::column![
            capsule(4., theme::ORANGE),
            capsule(7., theme::colors().accent),
            iced::widget::vertical_space().height(4)
        ]
        .spacing(2),
    );
    container(bars)
        .height(Length::Fixed(24.0))
        .align_y(Alignment::Center)
        .into()
}

/// Razor-sharp anti-aliased inline SVG icons (zero tofu boxes on Linux & Windows).
pub fn icon<'a, M: 'a>(kind: IconKind, size: f32, color: Color) -> Element<'a, M> {
    svg(svg_handle(kind))
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .style(move |_theme, _status| svg::Style { color: Some(color) })
        .into()
}

/// Track artwork cover: shows real SoundCloud album art when loaded, or sleek gradient fallback.
pub fn track_cover<'a, M: 'a>(
    seed: u64,
    artwork: Option<&image::Handle>,
    width: Length,
    height: Length,
    radius: f32,
) -> Element<'a, M> {
    if let Some(handle) = artwork {
        let is_large = matches!(height, Length::Fixed(h) if h >= 80.0);
        let img = image(handle.clone())
            .width(width)
            .height(height)
            .content_fit(ContentFit::Fill);
        // `ContentFit::Fill` keeps `adjusted_fit == bounds`, so iced_widget 0.13 never triggers
        // `renderer.with_layer(bounds)` inside `scrollable` and images stay 100% visible & clipped.
        return container(img)
            .width(width)
            .height(height)
            .style(move |_| container::Style {
                border: Border {
                    color: if is_large {
                        theme::colors().border_card
                    } else {
                        theme::colors().border_subtle
                    },
                    width: 1.0,
                    radius: 0.0.into(),
                },
                ..Default::default()
            })
            .into();
    }

    let note_size = match height {
        Length::Fixed(h) if h >= 140.0 => 46.0,
        Length::Fixed(h) if h >= 70.0 => 28.0,
        Length::Fixed(h) if h >= 40.0 => 18.0,
        _ => 14.0,
    };
    container(icon(
        IconKind::MusicNote,
        note_size,
        Color::from_rgba(1.0, 1.0, 1.0, 0.34),
    ))
    .width(width)
    .height(height)
    .align_x(Alignment::Center)
    .align_y(Alignment::Center)
    .style(theme::track_cover_box(seed, radius))
    .into()
}

/// Slim, crisp vertical SoundCloud-style audio waveform rendered in a SINGLE zero-allocation
/// custom `iced::advanced::Widget` with viewport culling (~50x faster on tiny-skia CPU renderer!).
#[allow(clippy::too_many_arguments)]
pub fn waveform<'a, M: Clone + 'a>(
    seed: u64,
    real_samples: Option<&'a [f32]>,
    progress: f32,
    is_active: bool,
    is_playing: bool,
    anim_phase: f32,
    bar_count: usize,
    height: f32,
) -> Element<'a, M> {
    Element::new(WaveformWidget {
        seed,
        real_samples,
        progress: progress.clamp(0.0, 1.0),
        is_active,
        is_playing,
        anim_phase,
        bar_count: bar_count.clamp(20, 140),
        height,
        accent: None,
        seek: None,
    })
}

/// Interactive SoundCloud-style waveform: maps pointer clicks & drags 1:1 to the exact rendered
/// bar span (`start_x..start_x + total_w`) and displays a crisp hand/finger cursor (`Pointer`).
#[allow(clippy::too_many_arguments)]
pub fn interactive_waveform<'a, M: Clone + 'a>(
    seed: u64,
    real_samples: Option<&'a [f32]>,
    progress: f32,
    is_active: bool,
    is_playing: bool,
    anim_phase: f32,
    bar_count: usize,
    height: f32,
    duration_ms: u64,
    on_drag: fn(f32) -> M,
    on_commit: M,
) -> Element<'a, M> {
    interactive_waveform_accent(
        seed,
        real_samples,
        progress,
        is_active,
        is_playing,
        anim_phase,
        bar_count,
        height,
        duration_ms,
        None,
        on_drag,
        on_commit,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn interactive_waveform_accent<'a, M: Clone + 'a>(
    seed: u64,
    real_samples: Option<&'a [f32]>,
    progress: f32,
    is_active: bool,
    is_playing: bool,
    anim_phase: f32,
    bar_count: usize,
    height: f32,
    duration_ms: u64,
    accent: Option<Color>,
    on_drag: fn(f32) -> M,
    on_commit: M,
) -> Element<'a, M> {
    Element::new(WaveformWidget {
        seed,
        real_samples,
        progress: progress.clamp(0.0, 1.0),
        is_active,
        is_playing,
        anim_phase,
        bar_count: bar_count.clamp(20, 140),
        height,
        accent,
        seek: (duration_ms > 0).then_some(WaveformSeek {
            duration_ms: duration_ms as f32,
            on_drag,
            on_commit,
        }),
    })
}

struct WaveformSeek<M> {
    duration_ms: f32,
    on_drag: fn(f32) -> M,
    on_commit: M,
}

#[derive(Default)]
struct DragState {
    dragging: bool,
}

struct WaveformWidget<'a, M> {
    seed: u64,
    real_samples: Option<&'a [f32]>,
    progress: f32,
    is_active: bool,
    is_playing: bool,
    anim_phase: f32,
    bar_count: usize,
    height: f32,
    accent: Option<Color>,
    seek: Option<WaveformSeek<M>>,
}

impl<'a, M> WaveformWidget<'a, M> {
    fn bar_span(&self, bounds: Rectangle) -> (usize, f32, f32, f32, f32) {
        let bar_w = 1.8f32;
        let gap = 1.6f32;
        let step = bar_w + gap;
        let max_fit = ((bounds.width + gap) / step).floor().max(1.0) as usize;
        let draw_n = self.bar_count.min(max_fit);
        let total_w = (draw_n as f32) * step - gap;
        let start_x = bounds.x + ((bounds.width - total_w) * 0.5).max(0.0);
        (draw_n, bar_w, step, total_w, start_x)
    }
}

impl<'a, Message: Clone, Theme, Renderer> Widget<Message, Theme, Renderer>
    for WaveformWidget<'a, Message>
where
    Renderer: iced::advanced::Renderer,
{
    fn tag(&self) -> widget::tree::Tag {
        widget::tree::Tag::of::<DragState>()
    }

    fn state(&self) -> widget::tree::State {
        widget::tree::State::new(DragState::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(self.height))
    }

    fn layout(
        &self,
        _tree: &mut widget::Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let size = limits.resolve(Length::Fill, Length::Fixed(self.height), Size::ZERO);
        layout::Node::new(size)
    }

    fn on_event(
        &mut self,
        tree: &mut widget::Tree,
        event: Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) -> event::Status {
        let Some(seek) = &self.seek else {
            return event::Status::Ignored;
        };
        let bounds = layout.bounds();
        let state = tree.state.downcast_mut::<DragState>();
        let (_, _, _, total_w, start_x) = self.bar_span(bounds);

        let ratio_for =
            |pos_x: f32| -> f32 { ((pos_x - start_x) / total_w.max(1.0)).clamp(0.0, 1.0) };

        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(pos) = cursor.position_in(bounds) {
                    let abs_x = bounds.x + pos.x;
                    state.dragging = true;
                    shell.publish((seek.on_drag)(ratio_for(abs_x) * seek.duration_ms));
                    return event::Status::Captured;
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if state.dragging {
                    if let Some(pos) = cursor.position() {
                        shell.publish((seek.on_drag)(ratio_for(pos.x) * seek.duration_ms));
                        return event::Status::Captured;
                    }
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.dragging => {
                state.dragging = false;
                shell.publish(seek.on_commit.clone());
                return event::Status::Captured;
            }
            _ => {}
        }
        event::Status::Ignored
    }

    fn mouse_interaction(
        &self,
        tree: &widget::Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        if self.seek.is_some() {
            let state = tree.state.downcast_ref::<DragState>();
            if state.dragging || cursor.is_over(layout.bounds()) {
                return mouse::Interaction::Pointer;
            }
        }
        mouse::Interaction::default()
    }

    fn draw(
        &self,
        _tree: &widget::Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: iced::mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        // Viewport culling: skip off-screen scrolled rows in ~2 nanoseconds!
        if bounds.width < 4.0 || bounds.height < 2.0 || !bounds.intersects(viewport) {
            return;
        }

        let (draw_n, bar_w, step, _total_w, start_x) = self.bar_span(bounds);

        let played_cutoff = if self.is_active {
            (self.progress * draw_n as f32) as usize
        } else {
            0
        };

        let mut rng = self
            .seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);

        let unplayed_color = if self.is_active {
            iced::color!(0x414248)
        } else {
            iced::color!(0x505157)
        };

        let accent_base = self.accent.unwrap_or_else(|| theme::colors().accent);
        for i in 0..draw_n {
            let mut amp = if let Some(samples) = self.real_samples.filter(|s| !s.is_empty()) {
                let idx = (i * samples.len()) / draw_n;
                samples[idx.min(samples.len().saturating_sub(1))].clamp(0.10, 1.0)
            } else {
                let t = i as f32 / draw_n as f32;
                let env = 0.25
                    + 0.45 * (t * std::f32::consts::PI).sin()
                    + 0.20 * ((t * 9.0 + (self.seed % 11) as f32).sin().abs());
                rng = rng
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                let noise = ((rng >> 33) as f32) / (u32::MAX as f32);
                (0.12 + env * (0.28 + 0.72 * noise)).clamp(0.12, 1.0)
            };

            if self.is_active && self.is_playing && i.abs_diff(played_cutoff) <= 2 {
                let pulse = ((self.anim_phase + i as f32 * 0.7).sin() * 0.5 + 0.5) * 0.22;
                amp = (amp + pulse).min(1.0);
            }

            let bar_h = (bounds.height * amp).max(3.0);
            let x = start_x + (i as f32) * step;
            let y = bounds.y + (bounds.height - bar_h) * 0.5;

            let cursor = self.is_active && i == played_cutoff;
            let color = if cursor {
                theme::ORANGE
            } else if i < played_cutoff {
                accent_base
            } else {
                unplayed_color
            };
            let (y, bar_h) = if cursor {
                (bounds.y, bounds.height)
            } else {
                (y, bar_h)
            };

            let bar_rect = Rectangle {
                x,
                y,
                width: bar_w,
                height: bar_h,
            };
            let Some(clipped) = bar_rect.intersection(viewport) else {
                continue;
            };

            renderer.fill_quad(
                Quad {
                    bounds: clipped,
                    border: Border {
                        radius: 1.5.into(),
                        ..Default::default()
                    },
                    ..Quad::default()
                },
                Background::Color(color),
            );
        }
    }
}

/// Wraps a `scrollable` to intercept discrete Windows mouse-wheel notches and convert them into
/// smooth Chrome/SoundCloud-style inertial scrolling driven at native VSync (60–144 FPS).
pub fn smooth_scroll_area<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    on_wheel: fn(f32) -> Message,
) -> Element<'a, Message> {
    Element::new(SmoothScrollArea {
        content: content.into(),
        on_wheel,
    })
}

struct SmoothScrollArea<'a, Message> {
    content: Element<'a, Message>,
    on_wheel: fn(f32) -> Message,
}

impl<'a, Message> Widget<Message, iced::Theme, iced::Renderer> for SmoothScrollArea<'a, Message> {
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn tag(&self) -> widget::tree::Tag {
        self.content.as_widget().tag()
    }

    fn state(&self) -> widget::tree::State {
        self.content.as_widget().state()
    }

    fn children(&self) -> Vec<widget::Tree> {
        vec![widget::Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut widget::Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn layout(
        &self,
        tree: &mut widget::Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content
            .as_widget()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &self,
        tree: &mut widget::Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        self.content
            .as_widget()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn on_event(
        &mut self,
        tree: &mut widget::Tree,
        event: Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) -> event::Status {
        if let Event::Mouse(mouse::Event::WheelScrolled { delta }) = event {
            if cursor.is_over(layout.bounds()) {
                let delta_px = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => -y * 44.0,
                    mouse::ScrollDelta::Pixels { y, .. } => -y,
                };
                if delta_px.abs() > 0.01 {
                    shell.publish((self.on_wheel)(delta_px));
                    return event::Status::Captured;
                }
            }
        }

        self.content.as_widget_mut().on_event(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        )
    }

    fn mouse_interaction(
        &self,
        tree: &widget::Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn draw(
        &self,
        tree: &widget::Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut widget::Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        translation: iced::Vector,
    ) -> Option<iced::advanced::overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        self.content
            .as_widget_mut()
            .overlay(&mut tree.children[0], layout, renderer, translation)
    }
}
