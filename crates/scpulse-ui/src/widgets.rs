use crate::theme;
use crate::Message;
use iced::widget::{button, container, horizontal_space, row, text};
use iced::{Alignment, Background, Border, Color, Element, Length};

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
}

/// Crisp lavender soundwave equalizer logo built from native rounded quads (100% reliable on tiny-skia).
pub fn brand_logo<'a>() -> Element<'a, Message> {
    let heights = [7.0, 13.0, 20.0, 14.0, 22.0, 12.0, 7.0];
    let mut bars = row![].spacing(2.5).align_y(Alignment::Center);
    for (i, h) in heights.into_iter().enumerate() {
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

/// Crisp geometric/text icons rendered via cosmic-text (no Canvas clipping bugs, no tofu boxes).
pub fn icon<'a>(kind: IconKind, size: f32, color: Color) -> Element<'a, Message> {
    let glyph = match kind {
        IconKind::Home => "⌂",
        IconKind::Stream => "≡",
        IconKind::Heart => "♡",
        IconKind::HeartFilled => "♥",
        IconKind::Playlists => "♪",
        IconKind::History => "↺",
        IconKind::Search => "⌕",
        IconKind::Cache => "↓",
        IconKind::Settings => "⚙",
        IconKind::Queue => "☰",
        IconKind::Play => "▶",
        IconKind::Pause => "❚❚",
        IconKind::Prev => "‹‹",
        IconKind::Next => "››",
        IconKind::Shuffle => "⇄",
        IconKind::Repeat => "↻",
        IconKind::Volume => "♪",
        IconKind::Expand => "↗",
        IconKind::Collapse => "↙",
        IconKind::Plus => "+",
        IconKind::GameMode => "◈",
        IconKind::Sync => "↻",
        IconKind::Close => "✕",
        IconKind::ChevronRight => "›",
        IconKind::Sliders => "≡",
    };

    let text_size = match kind {
        IconKind::Pause => (size * 0.78).max(10.0),
        IconKind::Prev | IconKind::Next => (size * 0.95).max(11.0),
        IconKind::Play => (size * 0.92).max(11.0),
        _ => (size * 1.05).max(12.0),
    };

    container(text(glyph).size(text_size).color(color))
        .width(Length::Fixed(size + 4.0))
        .height(Length::Fixed(size + 4.0))
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .into()
}

/// Rich gradient square artwork tile built from native tiny-skia linear gradients.
pub fn track_cover<'a>(seed: u64, width: Length, height: Length, radius: f32) -> Element<'a, Message> {
    let note_size = match height {
        Length::Fixed(h) if h >= 140.0 => 42.0,
        Length::Fixed(h) if h >= 70.0 => 24.0,
        Length::Fixed(h) if h >= 40.0 => 16.0,
        _ => 12.0,
    };
    container(
        text("♪")
            .size(note_size)
            .color(Color::from_rgba(1.0, 1.0, 1.0, 0.32)),
    )
    .width(width)
    .height(height)
    .align_x(Alignment::Center)
    .align_y(Alignment::Center)
    .style(theme::track_cover_box(seed, radius))
    .into()
}

/// Pure native rounded-quad audio waveform visualizer (zero Canvas artifacts, 100% crisp!).
pub fn waveform<'a>(
    seed: u64,
    progress: f32,
    is_active: bool,
    bar_count: usize,
    height: f32,
    seek_duration_ms: Option<u64>,
) -> Element<'a, Message> {
    let n = bar_count.clamp(12, 64);
    let played_cutoff = if is_active {
        (progress.clamp(0.0, 1.0) * n as f32) as usize
    } else {
        0
    };

    let mut rng = seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);

    let mut bars = row![]
        .spacing(2)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .height(Length::Fixed(height));

    for i in 0..n {
        let t = i as f32 / n as f32;
        let env = 0.32
            + 0.48 * (t * std::f32::consts::PI).sin()
            + 0.20 * ((t * 7.5 + (seed % 11) as f32).sin().abs());

        rng = rng
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let noise = ((rng >> 33) as f32) / (u32::MAX as f32);
        let amp = (0.16 + env * (0.34 + 0.66 * noise)).clamp(0.16, 1.0);
        let bar_h = (height * amp).max(4.0);

        let color = if is_active && i <= played_cutoff {
            if i == played_cutoff {
                theme::ACCENT_SOFT
            } else if i % 3 == 0 {
                theme::ACCENT_BRIGHT
            } else {
                theme::ACCENT
            }
        } else if is_active {
            Color::from_rgba(1.0, 1.0, 1.0, 0.22)
        } else {
            Color::from_rgba(1.0, 1.0, 1.0, 0.14)
        };

        let bar_visual = container(horizontal_space())
            .width(Length::Fill)
            .height(Length::Fixed(bar_h))
            .style(move |_| container::Style {
                background: Some(Background::Color(color)),
                border: Border {
                    radius: 999.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            });

        if let Some(dur_ms) = seek_duration_ms.filter(|&d| d > 0) {
            let target_ms = (((i as f64 + 0.5) / n as f64) * dur_ms as f64) as u64;
            let bar_btn = button(
                container(bar_visual)
                    .width(Length::Fill)
                    .height(Length::Fixed(height))
                    .align_y(Alignment::Center),
            )
            .on_press(Message::SeekToMs(target_ms))
            .width(Length::FillPortion(1))
            .height(Length::Fixed(height))
            .padding(0)
            .style(|_, _| button::Style {
                background: None,
                ..Default::default()
            });
            bars = bars.push(bar_btn);
        } else {
            bars = bars.push(
                container(bar_visual)
                    .width(Length::FillPortion(1))
                    .height(Length::Fixed(height))
                    .align_y(Alignment::Center),
            );
        }
    }

    bars.into()
}
