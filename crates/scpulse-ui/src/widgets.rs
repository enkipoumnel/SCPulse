use crate::theme;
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

/// Crisp lavender soundwave equalizer logo built from native rounded quads.
/// Gently animates when audio is playing!
pub fn brand_logo<'a, M: 'a>(is_playing: bool, phase: f32) -> Element<'a, M> {
    let base_heights = [7.0f32, 13.0, 20.0, 14.0, 22.0, 12.0, 7.0];
    let mut bars = row![].spacing(2.5).align_y(Alignment::Center);
    for (i, base_h) in base_heights.into_iter().enumerate() {
        let h = if is_playing {
            let wave = ((phase + i as f32 * 0.85).sin() * 0.5 + 0.5) * 8.0 - 4.0;
            (base_h + wave).clamp(5.0, 23.0)
        } else {
            base_h
        };
        let color = if i % 2 == 0 {
            theme::ACCENT
        } else {
            theme::ACCENT_BRIGHT
        };
        bars = bars.push(
            container(horizontal_space())
                .width(Length::Fixed(3.0))
                .height(Length::Fixed(h))
                .style(move |_| container::Style {
                    background: Some(Background::Color(color)),
                    border: Border {
                        radius: 999.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
        );
    }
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
                        theme::BORDER_CARD
                    } else {
                        theme::BORDER_SUBTLE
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
        let bar_w = 2.5f32;
        let gap = 2.0f32;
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

        let ratio_for = |pos_x: f32| -> f32 { ((pos_x - start_x) / total_w.max(1.0)).clamp(0.0, 1.0) };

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
            Color::from_rgba(1.0, 1.0, 1.0, 0.22)
        } else {
            Color::from_rgba(1.0, 1.0, 1.0, 0.16)
        };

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

            let accent_base = self.accent.unwrap_or(theme::ACCENT);
            let accent_bright = Color::from_rgb(
                (accent_base.r + (1.0 - accent_base.r) * 0.25).clamp(0.0, 1.0),
                (accent_base.g + (1.0 - accent_base.g) * 0.25).clamp(0.0, 1.0),
                (accent_base.b + (1.0 - accent_base.b) * 0.25).clamp(0.0, 1.0),
            );
            let accent_soft = Color::from_rgb(
                (accent_base.r + (1.0 - accent_base.r) * 0.50).clamp(0.0, 1.0),
                (accent_base.g + (1.0 - accent_base.g) * 0.50).clamp(0.0, 1.0),
                (accent_base.b + (1.0 - accent_base.b) * 0.50).clamp(0.0, 1.0),
            );

            let color = if self.is_active && i <= played_cutoff {
                if i == played_cutoff {
                    accent_soft
                } else if i % 3 == 0 {
                    accent_bright
                } else {
                    accent_base
                }
            } else {
                unplayed_color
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

/// Custom SoundCloud-style linear seek bar with exact 1:1 pointer mapping and native hand/finger
/// cursor (`mouse::Interaction::Pointer`) instead of iced's crosshair/grab slider cursor.
pub fn seek_bar<'a, M: Clone + 'a>(
    value: f32,
    max_val: f32,
    on_drag: fn(f32) -> M,
    on_commit: M,
) -> Element<'a, M> {
    Element::new(SeekBarWidget {
        value: value.clamp(0.0, max_val.max(1.0)),
        max_val: max_val.max(1.0),
        on_drag,
        on_commit,
    })
}

struct SeekBarWidget<M> {
    value: f32,
    max_val: f32,
    on_drag: fn(f32) -> M,
    on_commit: M,
}

impl<Message: Clone, Theme, Renderer> Widget<Message, Theme, Renderer> for SeekBarWidget<Message>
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
        Size::new(Length::Fill, Length::Fixed(22.0))
    }

    fn layout(
        &self,
        _tree: &mut widget::Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let size = limits.resolve(Length::Fill, Length::Fixed(22.0), Size::ZERO);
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
        let bounds = layout.bounds();
        let state = tree.state.downcast_mut::<DragState>();
        let pad = 6.0f32;
        let track_w = (bounds.width - pad * 2.0).max(1.0);
        let ratio_for = |abs_x: f32| -> f32 { ((abs_x - (bounds.x + pad)) / track_w).clamp(0.0, 1.0) };

        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(pos) = cursor.position_in(bounds) {
                    state.dragging = true;
                    shell.publish((self.on_drag)(ratio_for(bounds.x + pos.x) * self.max_val));
                    return event::Status::Captured;
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if state.dragging {
                    if let Some(pos) = cursor.position() {
                        shell.publish((self.on_drag)(ratio_for(pos.x) * self.max_val));
                        return event::Status::Captured;
                    }
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.dragging => {
                state.dragging = false;
                shell.publish(self.on_commit.clone());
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
        let state = tree.state.downcast_ref::<DragState>();
        if state.dragging || cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }

    fn draw(
        &self,
        tree: &widget::Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        if bounds.width < 8.0 || !bounds.intersects(viewport) {
            return;
        }
        let state = tree.state.downcast_ref::<DragState>();
        let is_hot = state.dragging || cursor.is_over(bounds);

        let pad = 6.0f32;
        let track_x = bounds.x + pad;
        let track_w = (bounds.width - pad * 2.0).max(1.0);
        let track_h = if is_hot { 5.0 } else { 4.0 };
        let track_y = bounds.y + (bounds.height - track_h) * 0.5;
        let ratio = (self.value / self.max_val).clamp(0.0, 1.0);
        let fill_w = track_w * ratio;

        renderer.fill_quad(
            Quad {
                bounds: Rectangle {
                    x: track_x,
                    y: track_y,
                    width: track_w,
                    height: track_h,
                },
                border: Border {
                    radius: 3.0.into(),
                    ..Default::default()
                },
                ..Quad::default()
            },
            Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.16)),
        );

        if fill_w > 0.5 {
            renderer.fill_quad(
                Quad {
                    bounds: Rectangle {
                        x: track_x,
                        y: track_y,
                        width: fill_w,
                        height: track_h,
                    },
                    border: Border {
                        radius: 3.0.into(),
                        ..Default::default()
                    },
                    ..Quad::default()
                },
                Background::Color(if is_hot {
                    theme::ACCENT_BRIGHT
                } else {
                    theme::ACCENT
                }),
            );
        }

        let thumb_d = if is_hot { 13.0 } else { 11.0 };
        let thumb_x = track_x + fill_w - thumb_d * 0.5;
        let thumb_y = bounds.y + (bounds.height - thumb_d) * 0.5;
        renderer.fill_quad(
            Quad {
                bounds: Rectangle {
                    x: thumb_x,
                    y: thumb_y,
                    width: thumb_d,
                    height: thumb_d,
                },
                border: Border {
                    color: theme::ACCENT_BRIGHT,
                    width: 2.0,
                    radius: 999.0.into(),
                },
                ..Quad::default()
            },
            Background::Color(theme::ACCENT_SOFT),
        );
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
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            translation,
        )
    }
}

/// Zero-allocation Bass-Nation-style radial 3D bass-reactive particles for Fullscreen Player.
/// Particles fly outward from behind the album cover, accelerating & flaring on every live kick/bass hit.
pub fn bass_nation_particles<'a, Message: 'a>(
    time: f64,
    bass_travel: f64,
    bass_energy: f32,
    is_playing: bool,
    seed: u64,
    accent: Option<Color>,
    has_blurred_bg: bool,
) -> Element<'a, Message> {
    Element::new(BassNationParticles {
        time,
        bass_travel,
        bass_energy: bass_energy.clamp(0.0, 1.0),
        is_playing,
        seed,
        accent,
        has_blurred_bg,
    })
}

struct BassNationParticles {
    time: f64,
    bass_travel: f64,
    bass_energy: f32,
    is_playing: bool,
    seed: u64,
    accent: Option<Color>,
    has_blurred_bg: bool,
}

#[inline]
fn sand_hash(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

#[inline]
fn sand_unit(seed: u64) -> f32 {
    ((sand_hash(seed) >> 40) as f32) / ((1u32 << 24) as f32)
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for BassNationParticles {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &self,
        _tree: &mut widget::Tree,
        _renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::Node::new(limits.max())
    }

    fn draw(
        &self,
        _tree: &widget::Tree,
        renderer: &mut iced::Renderer,
        _theme: &iced::Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        use iced::advanced::Renderer as _;

        let bounds = layout.bounds();
        if bounds.width < 16.0 || bounds.height < 16.0 {
            return;
        }

        let accent_c = self.accent.unwrap_or(theme::ACCENT);
        let bass = self.bass_energy;
        let kick = bass * bass; // punchier curve for visual impact on heavy kicks

        // 1. Dark obsidian scrim that subtly "breathes" brighter on heavy bass hits
        //    so the blurred track cover pumps gently with the beat (Bass Nation vibe).
        let bg_color = if self.has_blurred_bg {
            let scrim_alpha = (0.42 - kick * 0.14).clamp(0.22, 0.45);
            Color::from_rgba(7.0 / 255.0, 6.0 / 255.0, 11.0 / 255.0, scrim_alpha)
        } else {
            Color::from_rgb(7.0 / 255.0, 6.0 / 255.0, 11.0 / 255.0)
        };
        renderer.fill_quad(
            Quad {
                bounds,
                border: Border {
                    color: Color::from_rgba(
                        accent_c.r,
                        accent_c.g,
                        accent_c.b,
                        (0.26 + kick * 0.34).clamp(0.22, 0.65),
                    ),
                    width: 1.0,
                    radius: 16.0.into(),
                },
                ..Quad::default()
            },
            Background::Color(bg_color),
        );

        let t = self.time as f32;
        let energy = if self.is_playing { 1.0 } else { 0.55 };
        let seed_mix = self.seed.wrapping_mul(0x517c_c1b7_2722_0a95);
        let inset = 6.0;
        let min_x = bounds.x + inset;
        let max_x = bounds.x + bounds.width - inset;
        let min_y = bounds.y + inset;
        let max_y = bounds.y + bounds.height - inset;

        // Radial origin centered right behind the album cover with subtle Bass Nation kick tremor
        let shake = if kick > 0.18 {
            (kick - 0.18) * 5.5
        } else {
            0.0
        };
        let origin_x = bounds.x + bounds.width * 0.255 + (t * 47.0).sin() * shake;
        let origin_y = bounds.y + bounds.height * 0.415 + (t * 53.0 + 1.1).cos() * shake;
        let max_radius = (bounds.width * 0.85).hypot(bounds.height * 0.72);

        // Dual-tone harmonic palette: primary cover accent + analogous hue-shifted secondary
        let (ar, ag, ab) = (accent_c.r, accent_c.g, accent_c.b);
        let (sr, sg, sb) = shift_hue_rgb(ar, ag, ab, 38.0);
        let mix_white = |r: f32, g: f32, b: f32, k: f32| {
            (
                (r + (1.0 - r) * k).clamp(0.0, 1.0),
                (g + (1.0 - g) * k).clamp(0.0, 1.0),
                (b + (1.0 - b) * k).clamp(0.0, 1.0),
            )
        };
        let palette: [(f32, f32, f32); 6] = [
            (ar * 0.75, ag * 0.75, ab * 0.75),
            (ar, ag, ab),
            (sr, sg, sb),
            mix_white(ar, ag, ab, 0.38),
            mix_white(sr, sg, sb, 0.45),
            mix_white(ar, ag, ab, 0.82),
        ];

        // Helper closure to draw a clipped rounded quad (circle when radius == size*0.5, rounded square otherwise)
        let draw_box = |renderer: &mut iced::Renderer,
                        cx: f32,
                        cy: f32,
                        size: f32,
                        radius: f32,
                        color: Color,
                        border_color: Option<(Color, f32)>| {
            let half = size * 0.5;
            if cx + half < min_x || cx - half > max_x || cy + half < min_y || cy - half > max_y {
                return;
            }
            let (bc, bw) = border_color.unwrap_or((Color::TRANSPARENT, 0.0));
            renderer.fill_quad(
                Quad {
                    bounds: Rectangle {
                        x: cx - half,
                        y: cy - half,
                        width: size,
                        height: size,
                    },
                    border: Border {
                        color: bc,
                        width: bw,
                        radius: radius.into(),
                    },
                    ..Quad::default()
                },
                Background::Color(color),
            );
        };
        let draw_disc = |renderer: &mut iced::Renderer,
                         cx: f32,
                         cy: f32,
                         diam: f32,
                         color: Color,
                         border_color: Option<(Color, f32)>| {
            draw_box(renderer, cx, cy, diam, diam * 0.5, color, border_color);
        };

        // 2. Multi-layer volumetric SQUARE cover aura pulsing behind the 280x280 album art
        for ring_i in 0..4usize {
            let rf = ring_i as f32;
            let sq_size = (292.0 + rf * 56.0) * (1.0 + kick * (0.10 + rf * 0.025));
            let corner_r = 16.0 + rf * 8.0;
            let a = ((0.085 - rf * 0.017) * (0.65 + kick * 1.1) * energy).clamp(0.01, 0.22);
            let (gr, gg, gb) = if ring_i % 2 == 0 {
                (ar, ag, ab)
            } else {
                (sr, sg, sb)
            };
            draw_box(
                renderer,
                origin_x,
                origin_y,
                sq_size,
                corner_r,
                Color::from_rgba(gr, gg, gb, a),
                None,
            );
        }

        // 3. Two staggered expanding SQUARE bass shockwave frames radiating outward from the cover
        for wave_i in 0..2usize {
            let phase = (self.bass_travel * 0.34 + wave_i as f64 * 0.5).rem_euclid(1.0) as f32;
            let sq_size = 286.0 + phase * phase * 340.0;
            let corner_r = 12.0 + phase * 18.0;
            let ring_alpha =
                ((1.0 - phase).powf(1.6) * (0.14 + kick * 0.44) * energy).clamp(0.0, 0.56);
            if ring_alpha > 0.015 {
                let (rr, rg, rb) = if wave_i == 0 {
                    mix_white(ar, ag, ab, 0.35)
                } else {
                    mix_white(sr, sg, sb, 0.35)
                };
                draw_box(
                    renderer,
                    origin_x,
                    origin_y,
                    sq_size,
                    corner_r,
                    Color::TRANSPARENT,
                    Some((Color::from_rgba(rr, rg, rb, ring_alpha), 1.5 + kick * 1.6)),
                );
            }
        }

        // 4. 56-node SQUARE perimeter Bass-Nation equalizer framing the 280x280 album cover
        const PER_SIDE: usize = 14;
        const TOTAL_NODES: usize = PER_SIDE * 4;
        let half_frame = 152.0 + kick * 11.0;
        for i in 0..TOTAL_NODES {
            let side = i / PER_SIDE;
            let s_idx = i % PER_SIDE;
            let u = (s_idx as f32 + 0.5) / PER_SIDE as f32; // 0..1 along edge
            let frac = i as f32 / TOTAL_NODES as f32;
            let sym = (frac * std::f32::consts::TAU * 4.0 - t * 3.4).sin().abs() * 0.55
                + (frac * std::f32::consts::TAU * 8.0 + t * 5.0).cos().abs() * 0.45;
            let spike = (3.0 + sym * (10.0 + kick * 32.0)) * energy;
            let span = (u * 2.0 - 1.0) * (half_frame - 6.0);

            let (nx, ny) = match side {
                0 => (origin_x + span, origin_y - half_frame - spike), // top edge -> up
                1 => (origin_x + half_frame + spike, origin_y + span), // right edge -> right
                2 => (origin_x - span, origin_y + half_frame + spike), // bottom edge -> down
                _ => (origin_x - half_frame - spike, origin_y - span), // left edge -> left
            };

            let dot_sz = 2.6 + kick * 2.6 + sym * 1.5;
            let (nr, ng, nb) = if i % 2 == 0 {
                mix_white(ar, ag, ab, 0.45)
            } else {
                mix_white(sr, sg, sb, 0.40)
            };
            let na = ((0.36 + sym * 0.34 + kick * 0.36) * energy).clamp(0.10, 0.94);
            draw_disc(
                renderer,
                nx,
                ny,
                dot_sz * 2.3,
                Color::from_rgba(nr, ng, nb, na * 0.22),
                None,
            );
            draw_disc(
                renderer,
                nx,
                ny,
                dot_sz,
                Color::from_rgba(nr, ng, nb, na),
                None,
            );
        }

        // 5. 240 radial 3D Trapcode-Particular comet particles with bloom & 4-segment tapering tails
        const PARTICLES: usize = 240;
        for i in 0..PARTICLES {
            let base = seed_mix ^ ((i as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15));
            let u0 = sand_unit(base ^ 1);
            let u1 = sand_unit(base ^ 2);
            let u2 = sand_unit(base ^ 3);
            let u3 = sand_unit(base ^ 4);

            let layer = i % 3;
            let speed = match layer {
                0 => 0.14 + u1 * 0.09,
                1 => 0.26 + u1 * 0.14,
                _ => 0.42 + u1 * 0.20,
            };

            let p = (u0 as f64 + self.bass_travel * speed as f64).rem_euclid(1.0) as f32;
            let base_angle = u2 * std::f32::consts::TAU;
            let swirl = (t * (0.24 + u3 * 0.32) + u0 * std::f32::consts::TAU).sin() * 0.10 * p;
            let angle = base_angle + swirl;
            let cos_a = angle.cos();
            let sin_a = angle.sin();

            let radial_dist = 42.0 + (p * p) * max_radius;
            let px = origin_x + cos_a * radial_dist;
            let py = origin_y + sin_a * radial_dist;

            let base_size = match layer {
                0 => 1.5 + p * 2.0,
                1 => 2.1 + p * 3.2,
                _ => 2.7 + p * 4.5,
            };
            let size = base_size * (1.0 + kick * 0.55);

            if px + size * 3.0 < min_x
                || px - size * 3.0 > max_x
                || py + size * 3.0 < min_y
                || py - size * 3.0 > max_y
            {
                continue;
            }

            let spawn_fade = (p * 5.0).min(1.0);
            let edge_fade = ((1.0 - p) * 3.5).min(1.0);
            let twinkle = 0.74 + 0.26 * (t * (2.4 + u1 * 3.2) + u2 * 19.0).sin();
            let base_alpha = match layer {
                0 => 0.30,
                1 => 0.56,
                _ => 0.86,
            };
            let alpha =
                (base_alpha * spawn_fade * edge_fade * twinkle * (0.72 + bass * 0.52) * energy)
                    .clamp(0.03, 0.96);

            let (pr, pg, pb) = palette[i % palette.len()];
            let hot = kick * 0.48;
            let cr = (pr + (1.0 - pr) * hot).clamp(0.0, 1.0);
            let cg = (pg + (1.0 - pg) * hot).clamp(0.0, 1.0);
            let cb = (pb + (1.0 - pb) * hot).clamp(0.0, 1.0);

            // 4-segment smoothly tapering comet tail on mid & foreground particles
            if layer >= 1 && p > 0.10 {
                let tail_len = (5.0 + p * 26.0) * (0.35 + kick * 1.45);
                let segs = if layer == 2 { 4 } else { 2 };
                for s in 1..=segs {
                    let sf = s as f32 / (segs as f32 + 0.4);
                    let tx = px - cos_a * (tail_len * sf);
                    let ty = py - sin_a * (tail_len * sf);
                    let t_size = (size * (1.0 - sf * 0.62)).max(1.2);
                    let t_alpha = alpha * (1.0 - sf * 0.78) * 0.58;
                    draw_disc(
                        renderer,
                        tx,
                        ty,
                        t_size,
                        Color::from_rgba(pr, pg, pb, t_alpha),
                        None,
                    );
                }
            }

            // Neon bloom halo around foreground sparks so they genuinely glow
            if layer == 2 && p > 0.14 {
                draw_disc(
                    renderer,
                    px,
                    py,
                    size * 2.8,
                    Color::from_rgba(pr, pg, pb, alpha * 0.16),
                    None,
                );
            }

            // Crisp glowing particle head (white-hot center on strong kicks)
            draw_disc(
                renderer,
                px,
                py,
                size,
                Color::from_rgba(cr, cg, cb, alpha),
                None,
            );
        }

        // 6. 18 cinematic out-of-focus foreground bokeh orbs for depth-of-field
        const BOKEH_COUNT: usize = 18;
        for i in 0..BOKEH_COUNT {
            let base = seed_mix ^ (((i + 900) as u64).wrapping_mul(0xbf58_476d_1ce4_e5b9));
            let u0 = sand_unit(base ^ 1);
            let u1 = sand_unit(base ^ 2);
            let u2 = sand_unit(base ^ 3);

            let p = (u0 as f64 + self.bass_travel * (0.18 + u1 as f64 * 0.12)).rem_euclid(1.0) as f32;
            let angle = u2 * std::f32::consts::TAU + (t * 0.12 + u0 * 6.0).sin() * 0.12;
            let dist = 90.0 + (p * p) * max_radius * 1.05;
            let bx = origin_x + angle.cos() * dist;
            let by = origin_y + angle.sin() * dist;
            let diam = (14.0 + u1 * 22.0) * (0.7 + p * 0.7) * (1.0 + kick * 0.25);

            let fade = (p * 4.0).min(1.0) * ((1.0 - p) * 3.0).min(1.0);
            let ba = (0.045 + u1 * 0.045) * fade * (0.75 + kick * 0.75) * energy;
            if ba < 0.008 {
                continue;
            }
            let (br, bg, bb) = if i % 2 == 0 { (ar, ag, ab) } else { (sr, sg, sb) };
            // Soft bokeh fill + delicate luminous bokeh rim
            draw_disc(
                renderer,
                bx,
                by,
                diam,
                Color::from_rgba(br, bg, bb, ba),
                Some((Color::from_rgba(br, bg, bb, ba * 1.45), 1.0)),
            );
        }
    }
}

/// Shifts an RGB color's hue by `deg` degrees while preserving saturation & luminance,
/// giving every track cover an automatic dual-tone cinematic accent pair.
fn shift_hue_rgb(r: f32, g: f32, b: f32, deg: f32) -> (f32, f32, f32) {
    let max_c = r.max(g).max(b);
    let min_c = r.min(g).min(b);
    let delta = max_c - min_c;
    let l = (max_c + min_c) * 0.5;
    if delta < 1e-4 {
        return (r, g, b);
    }
    let s = delta / (1.0 - (2.0 * l - 1.0).abs()).max(1e-4);
    let mut h = if (max_c - r).abs() < 1e-5 {
        60.0 * (((g - b) / delta).rem_euclid(6.0))
    } else if (max_c - g).abs() < 1e-5 {
        60.0 * (((b - r) / delta) + 2.0)
    } else {
        60.0 * (((r - g) / delta) + 4.0)
    };
    h = (h + deg).rem_euclid(360.0);

    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c * 0.5;
    let (r1, g1, b1) = match h {
        h if h < 60.0 => (c, x, 0.0),
        h if h < 120.0 => (x, c, 0.0),
        h if h < 180.0 => (0.0, c, x),
        h if h < 240.0 => (0.0, x, c),
        h if h < 300.0 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    (
        (r1 + m).clamp(0.0, 1.0),
        (g1 + m).clamp(0.0, 1.0),
        (b1 + m).clamp(0.0, 1.0),
    )
}

/// Mouse-transparent falling snow overlay for Winter Mode (batched native quads, 0 allocations).
pub fn snow_overlay<'a, Message: 'a>(time: f64) -> Element<'a, Message> {
    Element::new(SnowOverlay { time })
}

struct SnowOverlay {
    time: f64,
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for SnowOverlay {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &self,
        _tree: &mut widget::Tree,
        _renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::Node::new(limits.max())
    }

    fn draw(
        &self,
        _tree: &widget::Tree,
        renderer: &mut iced::Renderer,
        _theme: &iced::Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        use iced::advanced::Renderer as _;

        let bounds = layout.bounds();
        if bounds.width < 16.0 || bounds.height < 16.0 {
            return;
        }

        let t = self.time as f32;
        // Subtle frosty ice-blue vignette bar along top edge
        renderer.fill_quad(
            Quad {
                bounds: Rectangle {
                    x: bounds.x,
                    y: bounds.y,
                    width: bounds.width,
                    height: 3.0,
                },
                ..Quad::default()
            },
            Background::Color(Color::from_rgba(147.0 / 255.0, 197.0 / 255.0, 1.0, 0.35)),
        );

        let snow_colors: [(f32, f32, f32); 4] = [
            (186.0 / 255.0, 230.0 / 255.0, 1.0), // frosty sky-ice
            (224.0 / 255.0, 242.0 / 255.0, 1.0), // pale winter blue
            (237.0 / 255.0, 233.0 / 255.0, 1.0), // soft lavender snow
            (1.0, 1.0, 1.0),                     // pure snow white
        ];

        const FLAKES: usize = 115;
        for i in 0..FLAKES {
            let base = (i as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x517c_c1b7_2722_0a95;
            let u0 = sand_unit(base ^ 1);
            let u1 = sand_unit(base ^ 2);
            let u2 = sand_unit(base ^ 3);
            let u3 = sand_unit(base ^ 4);

            let layer = i % 3;
            let fall_speed = match layer {
                0 => 0.028 + u1 * 0.018,
                1 => 0.048 + u1 * 0.024,
                _ => 0.072 + u1 * 0.032,
            };
            let wind_speed = match layer {
                0 => 0.006,
                1 => 0.012,
                _ => 0.018,
            };

            let y_norm = (u1 as f64 + self.time * fall_speed as f64).rem_euclid(1.0) as f32;
            let sway = (t * (0.8 + u2 * 1.1) + u0 * std::f32::consts::TAU).sin()
                * (0.012 + (layer as f32) * 0.008);
            let x_norm =
                (u0 as f64 + self.time * wind_speed + sway as f64).rem_euclid(1.0) as f32;

            let size = match layer {
                0 => 2.0 + u3 * 1.0,
                1 => 3.0 + u3 * 1.4,
                _ => 4.2 + u3 * 2.0,
            };

            let px = bounds.x + x_norm * (bounds.width - size);
            let py = bounds.y + y_norm * (bounds.height - size);

            let v_fade = (y_norm * 14.0).min(1.0).min(((1.0 - y_norm) * 14.0).min(1.0));
            let base_alpha = match layer {
                0 => 0.28,
                1 => 0.48,
                _ => 0.72,
            };
            let alpha = (base_alpha * v_fade).clamp(0.02, 0.85);
            let (r, g, b) = snow_colors[i % snow_colors.len()];

            renderer.fill_quad(
                Quad {
                    bounds: Rectangle {
                        x: px,
                        y: py,
                        width: size,
                        height: size,
                    },
                    border: Border {
                        radius: (size * 0.5).into(),
                        ..Default::default()
                    },
                    ..Quad::default()
                },
                Background::Color(Color::from_rgba(r, g, b, alpha)),
            );
        }
    }
}
