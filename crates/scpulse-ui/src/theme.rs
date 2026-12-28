use iced::gradient::{self, Gradient};
use iced::widget::{button, container, scrollable, slider, text_input, toggler};
use iced::{Background, Border, Color, Radians, Theme};

pub const TEXT_PRIMARY: Color = iced::color!(0xf6f6f8);
pub const TEXT_SECONDARY: Color = iced::color!(0xd3d4d9);
pub const TEXT_MUTED: Color = iced::color!(0xa6a7af);
pub const TEXT_DIM: Color = iced::color!(0x92939b);
pub const TEXT_ON_ACCENT: Color = iced::color!(0x14160d);
pub const ORANGE: Color = iced::color!(0xff590e);

pub const STATUS_AMBER: Color = Color::from_rgb(251.0 / 255.0, 191.0 / 255.0, 36.0 / 255.0);

// iced evaluates view and style callbacks on the same UI thread, including
// the secondary window. Resolve the palette once per appearance/cover change.
#[derive(Clone, Copy)]
pub struct Colors {
    pub bg_canvas: Color,
    pub bg_app: Color,
    pub bg_sidebar: Color,
    pub bg_surface: Color,
    pub bg_surface_elevated: Color,
    pub bg_surface_active: Color,
    pub bg_player_bar: Color,
    pub accent: Color,
    pub accent_bright: Color,
    pub accent_soft: Color,
    pub accent_hover: Color,
    pub accent_pressed: Color,
    pub accent_pill_bg: Color,
    pub accent_glow_bg: Color,
    pub border_subtle: Color,
    pub border_card: Color,
    pub border_accent: Color,
    pub status_green: Color,
}
thread_local! {
 static COLORS:std::cell::Cell<(scpulse_core::config::Appearance,Option<Color>,Colors)>={
 let a=Default::default();
 std::cell::Cell::new((a,None,resolve(a,None)))
 };
}
pub fn colors() -> Colors {
    COLORS.with(|v| v.get().2)
}
pub fn activate(a: scpulse_core::config::Appearance, cover: Option<Color>) {
    let cover = cover.filter(|_| a.dynamic);
    COLORS.with(|v| {
        let (old, last, _) = v.get();
        if old != a || last != cover {
            v.set((a, cover, resolve(a, cover)))
        }
    });
}
fn mix(a: Color, b: Color, f: f32) -> Color {
    Color::from_rgb(
        a.r + (b.r - a.r) * f,
        a.g + (b.g - a.g) * f,
        a.b + (b.b - a.b) * f,
    )
}
fn resolve(a: scpulse_core::config::Appearance, cover: Option<Color>) -> Colors {
    use scpulse_core::config::Palette::*;
    let (base, tint) = match a.palette {
        Pulse => ([12, 12, 15], [202, 255, 54]),
        Amoled => ([0, 0, 0], [233, 244, 255]),
        Midnight => ([17, 10, 32], [192, 148, 255]),
        Frost => ([10, 24, 39], [124, 213, 255]),
        Graphite => ([28, 30, 33], [213, 221, 233]),
    };
    let rgb = |[r, g, b]: [u8; 3]| Color::from_rgb8(r, g, b);
    let raw = cover.unwrap_or_else(|| rgb(a.accent.unwrap_or(tint)));
    let brightness = 0.299 * raw.r + 0.587 * raw.g + 0.114 * raw.b;
    let accent = if brightness < 0.58 {
        mix(raw, Color::WHITE, (0.58 - brightness) / (1. - brightness))
    } else {
        raw
    };
    let mut bg = rgb(a.background.unwrap_or(base));
    let peak = bg.r.max(bg.g).max(bg.b);
    if peak > 0.28 {
        bg = mix(Color::BLACK, bg, 0.28 / peak)
    }
    if cover.is_some() {
        bg = mix(bg, accent, 0.09)
    }
    let lift = |v| mix(bg, Color::WHITE, v);
    let black = bg == Color::BLACK;
    Colors {
        bg_canvas: bg,
        bg_app: bg,
        bg_sidebar: if black { bg } else { lift(0.012) },
        bg_surface: lift(if black { 0.036 } else { 0.057 }),
        bg_surface_elevated: lift(0.105),
        bg_surface_active: lift(0.155),
        bg_player_bar: if black { bg } else { lift(0.04) },
        accent,
        accent_soft: mix(accent, Color::WHITE, 0.45),
        accent_bright: mix(accent, Color::WHITE, 0.21),
        accent_hover: mix(accent, Color::WHITE, 0.3),
        accent_pressed: mix(accent, bg, 0.16),
        accent_pill_bg: Color { a: 0.11, ..accent },
        accent_glow_bg: Color { a: 0.23, ..accent },
        border_subtle: lift(0.12),
        border_card: lift(0.165),
        border_accent: Color { a: 0.55, ..accent },
        status_green: accent,
    }
}
// ── Container Styles (Zero Shadow for tiny-skia correctness) ─────────────────

pub fn app_root(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(colors().bg_canvas)),
        text_color: Some(TEXT_PRIMARY),
        border: Border {
            color: colors().border_card,
            width: 1.0,
            radius: 0.0.into(),
        },
        ..Default::default()
    }
}

pub fn app_root_winter(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgb(
            8.0 / 255.0,
            12.0 / 255.0,
            22.0 / 255.0,
        ))),
        text_color: Some(TEXT_PRIMARY),
        border: Border {
            color: Color::from_rgba(147.0 / 255.0, 197.0 / 255.0, 1.0, 0.32),
            width: 1.0,
            radius: 0.0.into(),
        },
        ..Default::default()
    }
}

pub fn surface(color: Color) -> container::Style {
    container::Style {
        background: Some(color.into()),
        ..Default::default()
    }
}
pub fn sidebar_box(_: &Theme) -> container::Style {
    surface(colors().bg_sidebar)
}
pub fn panel_card(_: &Theme) -> container::Style {
    surface(colors().bg_player_bar)
}
pub fn player_bar_box(_: &Theme) -> container::Style {
    surface(colors().bg_player_bar)
}

pub fn fullscreen_lyrics_card_accent(accent: Color) -> impl Fn(&Theme) -> container::Style {
    move |_theme| container::Style {
        background: Some(Background::Color(Color::from_rgba(
            10.0 / 255.0,
            9.0 / 255.0,
            16.0 / 255.0,
            0.64,
        ))),
        border: Border {
            color: Color::from_rgba(accent.r, accent.g, accent.b, 0.34),
            width: 1.0,
            radius: 16.0.into(),
        },
        ..Default::default()
    }
}

pub fn status_pill_custom(accent: Color) -> impl Fn(&Theme) -> container::Style {
    move |_theme| container::Style {
        background: Some(Background::Color(Color::from_rgba(
            accent.r, accent.g, accent.b, 0.18,
        ))),
        text_color: Some(Color::from_rgb(
            (accent.r + (1.0 - accent.r) * 0.35).clamp(0.0, 1.0),
            (accent.g + (1.0 - accent.g) * 0.35).clamp(0.0, 1.0),
            (accent.b + (1.0 - accent.b) * 0.35).clamp(0.0, 1.0),
        )),
        border: Border {
            color: Color::from_rgba(accent.r, accent.g, accent.b, 0.40),
            width: 1.0,
            radius: 999.0.into(),
        },
        ..Default::default()
    }
}

pub fn play_circle_button_accent(
    accent: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = match status {
            button::Status::Hovered => Color::from_rgb(
                (accent.r + (1.0 - accent.r) * 0.18).clamp(0.0, 1.0),
                (accent.g + (1.0 - accent.g) * 0.18).clamp(0.0, 1.0),
                (accent.b + (1.0 - accent.b) * 0.18).clamp(0.0, 1.0),
            ),
            button::Status::Pressed => Color::from_rgb(
                (accent.r * 0.85).clamp(0.0, 1.0),
                (accent.g * 0.85).clamp(0.0, 1.0),
                (accent.b * 0.85).clamp(0.0, 1.0),
            ),
            _ => accent,
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: TEXT_ON_ACCENT,
            border: Border {
                radius: 999.0.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub fn card_box(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(colors().bg_surface)),
        border: Border {
            color: colors().border_subtle,
            width: 1.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

pub fn hero_gradient_box(has_art: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let (left, right) = if has_art {
            (
                Color::from_rgba(0.03, 0.04, 0.05, 0.55),
                Color::from_rgba(0.03, 0.04, 0.05, 0.08),
            )
        } else {
            (
                mix(colors().bg_app, colors().accent, 0.18),
                colors().bg_surface,
            )
        };
        let grad = gradient::Linear::new(Radians(1.95))
            .add_stop(0., left)
            .add_stop(1., right);
        container::Style {
            background: Some(Background::Gradient(Gradient::Linear(grad))),
            border: Border {
                radius: if has_art { 0. } else { 10. }.into(),
                width: 1.,
                color: colors().border_card,
            },
            ..Default::default()
        }
    }
}

pub fn track_cover_box(seed: u64, radius: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let tint = [
            iced::color!(0x536063),
            iced::color!(0x5b5048),
            iced::color!(0x484957),
            iced::color!(0x50583a),
        ][seed as usize % 4];
        let grad = gradient::Linear::new(Radians(2.35))
            .add_stop(0., tint)
            .add_stop(1., colors().bg_surface);
        container::Style {
            background: Some(Background::Gradient(Gradient::Linear(grad))),
            border: Border {
                radius: radius.into(),
                width: 1.,
                color: colors().border_card,
            },
            ..Default::default()
        }
    }
}

pub fn banner_box(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(colors().bg_surface_active)),
        border: Border {
            color: colors().border_accent,
            width: 1.0,
            radius: 12.0.into(),
        },
        ..Default::default()
    }
}

pub fn status_pill_connected(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(colors().accent)),
        text_color: Some(TEXT_ON_ACCENT),
        border: Border {
            color: colors().accent,
            width: 0.,
            radius: 7.0.into(),
        },
        ..Default::default()
    }
}

pub fn status_pill_accent(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(colors().accent_pill_bg)),
        text_color: Some(colors().accent_bright),
        border: Border {
            color: colors().border_card,
            width: 1.0,
            radius: 7.0.into(),
        },
        ..Default::default()
    }
}

pub fn status_pill_muted(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(colors().bg_surface_elevated)),
        text_color: Some(TEXT_MUTED),
        border: Border {
            color: colors().border_subtle,
            width: 1.0,
            radius: 7.0.into(),
        },
        ..Default::default()
    }
}

pub fn divider_line(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(colors().border_subtle)),
        ..Default::default()
    }
}

pub fn tooltip_box(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(colors().bg_surface_elevated)),
        text_color: Some(TEXT_PRIMARY),
        border: Border {
            color: colors().border_card,
            width: 1.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

pub fn danger_button(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => Color::from_rgb(220.0 / 255.0, 68.0 / 255.0, 88.0 / 255.0),
        _ => Color::from_rgba(220.0 / 255.0, 68.0 / 255.0, 88.0 / 255.0, 0.24),
    };
    let text_color = match status {
        button::Status::Hovered => Color::WHITE,
        _ => Color::from_rgb(252.0 / 255.0, 165.0 / 255.0, 175.0 / 255.0),
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color,
        border: Border {
            color: Color::from_rgba(220.0 / 255.0, 68.0 / 255.0, 88.0 / 255.0, 0.55),
            width: 1.0,
            radius: 20.0.into(),
        },
        ..Default::default()
    }
}

pub fn search_shell(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(colors().bg_surface)),
        border: Border {
            color: colors().border_subtle,
            width: 1.0,
            radius: 7.0.into(),
        },
        ..Default::default()
    }
}

// ── Button Styles ────────────────────────────────────────────────────────────

pub fn hero_cta_button(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => Color::WHITE,
        button::Status::Pressed => colors().accent_bright,
        _ => colors().accent,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: TEXT_ON_ACCENT,
        border: Border {
            radius: 20.0.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn primary_button(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => colors().accent_hover,
        button::Status::Pressed => colors().accent_pressed,
        _ => colors().accent,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: TEXT_ON_ACCENT,
        border: Border {
            radius: 7.0.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn play_circle_button(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => colors().accent_bright,
        button::Status::Pressed => colors().accent_pressed,
        _ => colors().accent,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: TEXT_ON_ACCENT,
        border: Border {
            radius: 999.0.into(),
            color: ORANGE,
            width: 1.5,
        },
        ..Default::default()
    }
}

pub fn subtle_button(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => colors().bg_surface_active,
        button::Status::Pressed => colors().bg_surface_elevated,
        _ => colors().bg_surface_elevated,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: TEXT_PRIMARY,
        border: Border {
            color: match status {
                button::Status::Hovered => colors().border_card,
                _ => colors().border_subtle,
            },
            width: 1.0,
            radius: 7.0.into(),
        },
        ..Default::default()
    }
}

pub fn pill_subtle_button(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => colors().bg_surface_active,
        button::Status::Pressed => colors().bg_surface,
        _ => colors().bg_surface_elevated,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: TEXT_SECONDARY,
        border: Border {
            color: match status {
                button::Status::Hovered => colors().border_card,
                _ => colors().border_subtle,
            },
            width: 1.0,
            radius: 20.0.into(),
        },
        ..Default::default()
    }
}

pub fn nav_button(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = if active {
            colors().bg_surface
        } else if matches!(status, button::Status::Hovered) {
            Color::from_rgba(1.0, 1.0, 1.0, 0.05)
        } else {
            Color::TRANSPARENT
        };
        let text_color = if active || matches!(status, button::Status::Hovered) {
            TEXT_PRIMARY
        } else {
            TEXT_SECONDARY
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color,
            border: Border {
                color: if active {
                    colors().border_card
                } else {
                    Color::TRANSPARENT
                },
                width: if active { 1.0 } else { 0.0 },
                radius: 7.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn track_row_button(is_playing: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = if is_playing {
            Color {
                a: 0.12,
                ..TEXT_PRIMARY
            }
        } else if matches!(status, button::Status::Hovered) {
            Color::from_rgba(1.0, 1.0, 1.0, 0.045)
        } else {
            Color::TRANSPARENT
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: TEXT_PRIMARY,
            border: Border {
                color: if is_playing {
                    colors().border_card
                } else {
                    Color::TRANSPARENT
                },
                width: if is_playing { 1.0 } else { 0.0 },
                radius: 12.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn queue_row_button(is_playing: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = if is_playing {
            colors().bg_surface_active
        } else if matches!(status, button::Status::Hovered) {
            colors().bg_surface_elevated
        } else {
            Color::TRANSPARENT
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: TEXT_PRIMARY,
            border: Border {
                color: if is_playing {
                    colors().border_card
                } else {
                    Color::TRANSPARENT
                },
                width: if is_playing { 1.0 } else { 0.0 },
                radius: 7.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn ghost_icon_button(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = match status {
            button::Status::Hovered => Color::from_rgba(1.0, 1.0, 1.0, 0.09),
            button::Status::Pressed => Color::from_rgba(1.0, 1.0, 1.0, 0.14),
            _ => Color::TRANSPARENT,
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: if active {
                colors().accent_bright
            } else {
                TEXT_SECONDARY
            },
            border: Border {
                radius: 999.0.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub fn card_interactive_button(_theme: &Theme, status: button::Status) -> button::Style {
    let border_color = match status {
        button::Status::Hovered => colors().border_accent,
        _ => colors().border_subtle,
    };
    button::Style {
        background: Some(Background::Color(colors().bg_surface)),
        text_color: TEXT_PRIMARY,
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

#[allow(dead_code)]
pub fn carousel_dot(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = if active {
            colors().accent_bright
        } else if matches!(status, button::Status::Hovered) {
            TEXT_SECONDARY
        } else {
            Color::from_rgba(1.0, 1.0, 1.0, 0.28)
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: Color::TRANSPARENT,
            border: Border {
                radius: 999.0.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

// ── Inputs, Sliders, Togglers, Scrollables ───────────────────────────────────

pub fn search_input(_theme: &Theme, _status: text_input::Status) -> text_input::Style {
    text_input::Style {
        background: Background::Color(Color::TRANSPARENT),
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: 0.0.into(),
        },
        icon: TEXT_MUTED,
        placeholder: TEXT_MUTED,
        value: TEXT_PRIMARY,
        selection: colors().accent_glow_bg,
    }
}

pub fn dark_input(_theme: &Theme, status: text_input::Status) -> text_input::Style {
    let border_color = match status {
        text_input::Status::Focused => colors().accent,
        text_input::Status::Hovered => colors().border_card,
        _ => colors().border_subtle,
    };
    text_input::Style {
        background: Background::Color(colors().bg_app),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 7.0.into(),
        },
        icon: TEXT_MUTED,
        placeholder: TEXT_MUTED,
        value: TEXT_PRIMARY,
        selection: colors().accent_glow_bg,
    }
}

/// Invisible interactive scrubber overlay placed atop active waveforms for zero-overhead click/drag seeking.
#[allow(dead_code)]
pub fn transparent_seek_slider(_theme: &Theme, _status: slider::Status) -> slider::Style {
    slider::Style {
        rail: slider::Rail {
            backgrounds: (
                Background::Color(Color::TRANSPARENT),
                Background::Color(Color::TRANSPARENT),
            ),
            width: 0.0,
            border: Border::default(),
        },
        handle: slider::Handle {
            shape: slider::HandleShape::Circle { radius: 0.0 },
            background: Background::Color(Color::TRANSPARENT),
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
        },
    }
}

pub fn accent_slider(_theme: &Theme, status: slider::Status) -> slider::Style {
    let handle_radius = match status {
        slider::Status::Hovered | slider::Status::Dragged => 6.5,
        _ => 5.0,
    };
    slider::Style {
        rail: slider::Rail {
            backgrounds: (
                Background::Color(colors().accent),
                Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.14)),
            ),
            width: 4.0,
            border: Border {
                radius: 999.0.into(),
                ..Default::default()
            },
        },
        handle: slider::Handle {
            shape: slider::HandleShape::Circle {
                radius: handle_radius,
            },
            background: Background::Color(colors().accent_soft),
            border_width: 1.5,
            border_color: colors().accent,
        },
    }
}

pub fn accent_toggler(_theme: &Theme, status: toggler::Status) -> toggler::Style {
    let is_toggled = matches!(
        status,
        toggler::Status::Active { is_toggled: true }
            | toggler::Status::Hovered { is_toggled: true }
    );
    toggler::Style {
        background: if is_toggled {
            colors().accent
        } else {
            colors().bg_surface_elevated
        },
        background_border_width: 1.0,
        background_border_color: if is_toggled {
            colors().accent
        } else {
            colors().border_subtle
        },
        foreground: if is_toggled {
            TEXT_ON_ACCENT
        } else {
            TEXT_MUTED
        },
        foreground_border_width: 0.0,
        foreground_border_color: Color::TRANSPARENT,
    }
}

pub fn slim_v_direction() -> scrollable::Direction {
    scrollable::Direction::Vertical(
        scrollable::Scrollbar::new()
            .width(5)
            .scroller_width(5)
            .margin(2)
            .spacing(6),
    )
}

pub fn dark_scrollable(_theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let scroller_color = match status {
        scrollable::Status::Hovered { .. } | scrollable::Status::Dragged { .. } => colors().accent,
        _ => iced::color!(0x45464c),
    };
    let rail = scrollable::Rail {
        background: Some(Background::Color(Color::TRANSPARENT)),
        border: Border::default(),
        scroller: scrollable::Scroller {
            color: scroller_color,
            border: Border {
                radius: 4.0.into(),
                ..Default::default()
            },
        },
    };
    scrollable::Style {
        container: container::Style::default(),
        vertical_rail: rail,
        horizontal_rail: rail,
        gap: None,
    }
}

/// Subtle inline clickable artist nickname button (highlights on hover).
pub fn artist_link_button(_theme: &Theme, status: button::Status) -> button::Style {
    let text_color = match status {
        button::Status::Hovered | button::Status::Pressed => colors().accent_bright,
        _ => TEXT_MUTED,
    };
    button::Style {
        background: None,
        text_color,
        border: Border::default(),
        ..Default::default()
    }
}

/// Sleek frameless window control button (Minimize / Maximize / Close).
pub fn window_control_button(is_close: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let (bg, fg) = match status {
            button::Status::Hovered => {
                if is_close {
                    (
                        Color::from_rgb(201.0 / 255.0, 54.0 / 255.0, 80.0 / 255.0),
                        Color::WHITE,
                    )
                } else {
                    (
                        Color {
                            a: 0.16,
                            ..TEXT_PRIMARY
                        },
                        TEXT_PRIMARY,
                    )
                }
            }
            button::Status::Pressed => {
                if is_close {
                    (
                        Color::from_rgb(168.0 / 255.0, 40.0 / 255.0, 64.0 / 255.0),
                        Color::WHITE,
                    )
                } else {
                    (
                        Color {
                            a: 0.24,
                            ..TEXT_PRIMARY
                        },
                        TEXT_PRIMARY,
                    )
                }
            }
            _ => (Color::TRANSPARENT, TEXT_SECONDARY),
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: fg,
            border: Border {
                radius: 8.0.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub fn artist_banner_box(seed: u64) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let top_c = [
            iced::color!(0x384043),
            iced::color!(0x383930),
            iced::color!(0x36363d),
        ][seed as usize % 3];
        let bot_c = colors().bg_surface;
        let grad = gradient::Linear::new(Radians(std::f32::consts::PI))
            .add_stop(0.0, top_c)
            .add_stop(1.0, bot_c);
        container::Style {
            background: Some(Background::Gradient(Gradient::Linear(grad))),
            border: Border {
                color: colors().border_card,
                width: 1.0,
                radius: 18.0.into(),
            },
            ..Default::default()
        }
    }
}
