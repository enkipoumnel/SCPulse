use iced::gradient::{self, Gradient};
use iced::widget::{button, container, scrollable, slider, text_input, toggler};
use iced::{Background, Border, Color, Radians, Theme};

// ── Core Dark-Lavender Palette (Reference Aesthetic) ─────────────────────────
pub const BG_CANVAS: Color = Color::from_rgb(10.0 / 255.0, 8.0 / 255.0, 16.0 / 255.0);
pub const BG_APP: Color = Color::from_rgb(15.0 / 255.0, 12.0 / 255.0, 23.0 / 255.0);
pub const BG_SIDEBAR: Color = Color::from_rgb(19.0 / 255.0, 16.0 / 255.0, 28.0 / 255.0);
pub const BG_SURFACE: Color = Color::from_rgb(24.0 / 255.0, 20.0 / 255.0, 36.0 / 255.0);
pub const BG_SURFACE_ELEVATED: Color = Color::from_rgb(33.0 / 255.0, 27.0 / 255.0, 48.0 / 255.0);
pub const BG_SURFACE_ACTIVE: Color = Color::from_rgb(44.0 / 255.0, 34.0 / 255.0, 66.0 / 255.0);
pub const BG_PLAYER_BAR: Color = Color::from_rgb(20.0 / 255.0, 16.0 / 255.0, 31.0 / 255.0);

pub const ACCENT: Color = Color::from_rgb(181.0 / 255.0, 137.0 / 255.0, 1.0);
pub const ACCENT_BRIGHT: Color = Color::from_rgb(212.0 / 255.0, 184.0 / 255.0, 1.0);
pub const ACCENT_SOFT: Color = Color::from_rgb(228.0 / 255.0, 215.0 / 255.0, 1.0);
pub const ACCENT_HOVER: Color = Color::from_rgb(196.0 / 255.0, 158.0 / 255.0, 1.0);
pub const ACCENT_PRESSED: Color = Color::from_rgb(155.0 / 255.0, 107.0 / 255.0, 242.0 / 255.0);
pub const ACCENT_PILL_BG: Color = Color::from_rgba(181.0 / 255.0, 137.0 / 255.0, 1.0, 0.16);
pub const ACCENT_GLOW_BG: Color = Color::from_rgba(181.0 / 255.0, 137.0 / 255.0, 1.0, 0.24);

pub const TEXT_PRIMARY: Color = Color::from_rgb(246.0 / 255.0, 243.0 / 255.0, 252.0 / 255.0);
pub const TEXT_SECONDARY: Color = Color::from_rgb(206.0 / 255.0, 198.0 / 255.0, 224.0 / 255.0);
pub const TEXT_MUTED: Color = Color::from_rgb(167.0 / 255.0, 157.0 / 255.0, 192.0 / 255.0);
pub const TEXT_DIM: Color = Color::from_rgb(139.0 / 255.0, 128.0 / 255.0, 166.0 / 255.0);
pub const TEXT_ON_ACCENT: Color = Color::from_rgb(19.0 / 255.0, 14.0 / 255.0, 31.0 / 255.0);

pub const BORDER_SUBTLE: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.075);
pub const BORDER_CARD: Color = Color::from_rgba(181.0 / 255.0, 137.0 / 255.0, 1.0, 0.18);
pub const BORDER_ACCENT: Color = Color::from_rgba(181.0 / 255.0, 137.0 / 255.0, 1.0, 0.50);

pub const STATUS_GREEN: Color = Color::from_rgb(74.0 / 255.0, 222.0 / 255.0, 128.0 / 255.0);
pub const STATUS_GREEN_BG: Color =
    Color::from_rgba(74.0 / 255.0, 222.0 / 255.0, 128.0 / 255.0, 0.14);
pub const STATUS_AMBER: Color = Color::from_rgb(251.0 / 255.0, 191.0 / 255.0, 36.0 / 255.0);

// ── Container Styles (Zero Shadow for tiny-skia correctness) ─────────────────

pub fn app_root(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BG_CANVAS)),
        text_color: Some(TEXT_PRIMARY),
        border: Border {
            color: BORDER_CARD,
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

pub fn main_shell_box(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BG_APP)),
        border: Border {
            color: BORDER_SUBTLE,
            width: 1.0,
            radius: 16.0.into(),
        },
        ..Default::default()
    }
}

pub fn sidebar_box(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BG_SIDEBAR)),
        border: Border {
            color: BORDER_SUBTLE,
            width: 1.0,
            radius: iced::border::Radius {
                top_left: 16.0,
                top_right: 0.0,
                bottom_right: 0.0,
                bottom_left: 16.0,
            },
        },
        ..Default::default()
    }
}

pub fn panel_card(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BG_SURFACE)),
        border: Border {
            color: BORDER_SUBTLE,
            width: 1.0,
            radius: 16.0.into(),
        },
        ..Default::default()
    }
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
        background: Some(Background::Color(BG_SURFACE)),
        border: Border {
            color: BORDER_SUBTLE,
            width: 1.0,
            radius: 14.0.into(),
        },
        ..Default::default()
    }
}

/// Lush multi-stop linear gradient for the Hero Banner (native tiny-skia clipped gradient).
pub fn hero_gradient_box(seed: u64) -> impl Fn(&Theme) -> container::Style {
    move |_theme| {
        let (c1, c2, c3) = match seed % 4 {
            0 => (
                Color::from_rgb(20.0 / 255.0, 14.0 / 255.0, 34.0 / 255.0),
                Color::from_rgb(46.0 / 255.0, 26.0 / 255.0, 74.0 / 255.0),
                Color::from_rgb(112.0 / 255.0, 68.0 / 255.0, 168.0 / 255.0),
            ),
            1 => (
                Color::from_rgb(18.0 / 255.0, 16.0 / 255.0, 36.0 / 255.0),
                Color::from_rgb(40.0 / 255.0, 30.0 / 255.0, 82.0 / 255.0),
                Color::from_rgb(96.0 / 255.0, 66.0 / 255.0, 158.0 / 255.0),
            ),
            2 => (
                Color::from_rgb(24.0 / 255.0, 14.0 / 255.0, 32.0 / 255.0),
                Color::from_rgb(60.0 / 255.0, 28.0 / 255.0, 74.0 / 255.0),
                Color::from_rgb(132.0 / 255.0, 74.0 / 255.0, 148.0 / 255.0),
            ),
            _ => (
                Color::from_rgb(16.0 / 255.0, 18.0 / 255.0, 34.0 / 255.0),
                Color::from_rgb(36.0 / 255.0, 32.0 / 255.0, 76.0 / 255.0),
                Color::from_rgb(104.0 / 255.0, 72.0 / 255.0, 162.0 / 255.0),
            ),
        };
        let grad = gradient::Linear::new(Radians(2.05))
            .add_stop(0.0, c1)
            .add_stop(0.55, c2)
            .add_stop(1.0, c3);
        container::Style {
            background: Some(Background::Gradient(Gradient::Linear(grad))),
            border: Border {
                color: BORDER_CARD,
                width: 1.0,
                radius: 16.0.into(),
            },
            ..Default::default()
        }
    }
}

/// Atmospheric gradient button for the 4 "Для вас" Mix Cards.
pub fn mix_card_button(idx: u8) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let (c1, c2) = match idx % 4 {
            0 => (
                Color::from_rgb(32.0 / 255.0, 22.0 / 255.0, 56.0 / 255.0),
                Color::from_rgb(92.0 / 255.0, 56.0 / 255.0, 142.0 / 255.0),
            ),
            1 => (
                Color::from_rgb(42.0 / 255.0, 22.0 / 255.0, 48.0 / 255.0),
                Color::from_rgb(126.0 / 255.0, 66.0 / 255.0, 96.0 / 255.0),
            ),
            2 => (
                Color::from_rgb(20.0 / 255.0, 28.0 / 255.0, 46.0 / 255.0),
                Color::from_rgb(56.0 / 255.0, 72.0 / 255.0, 114.0 / 255.0),
            ),
            _ => (
                Color::from_rgb(30.0 / 255.0, 20.0 / 255.0, 50.0 / 255.0),
                Color::from_rgb(78.0 / 255.0, 48.0 / 255.0, 128.0 / 255.0),
            ),
        };
        let grad = gradient::Linear::new(Radians(2.4))
            .add_stop(0.0, c1)
            .add_stop(1.0, c2);
        let border_color = match status {
            button::Status::Hovered => BORDER_ACCENT,
            _ => BORDER_CARD,
        };
        button::Style {
            background: Some(Background::Gradient(Gradient::Linear(grad))),
            text_color: TEXT_PRIMARY,
            border: Border {
                color: border_color,
                width: 1.0,
                radius: 14.0.into(),
            },
            ..Default::default()
        }
    }
}

/// Deterministic rich gradient cover art square for tracks & playlists.
pub fn track_cover_box(seed: u64, radius: f32) -> impl Fn(&Theme) -> container::Style {
    move |_theme| {
        let palettes: [(Color, Color); 6] = [
            (
                Color::from_rgb(48.0 / 255.0, 28.0 / 255.0, 82.0 / 255.0),
                Color::from_rgb(142.0 / 255.0, 92.0 / 255.0, 214.0 / 255.0),
            ),
            (
                Color::from_rgb(28.0 / 255.0, 38.0 / 255.0, 76.0 / 255.0),
                Color::from_rgb(94.0 / 255.0, 118.0 / 255.0, 206.0 / 255.0),
            ),
            (
                Color::from_rgb(66.0 / 255.0, 26.0 / 255.0, 62.0 / 255.0),
                Color::from_rgb(176.0 / 255.0, 88.0 / 255.0, 146.0 / 255.0),
            ),
            (
                Color::from_rgb(36.0 / 255.0, 30.0 / 255.0, 64.0 / 255.0),
                Color::from_rgb(122.0 / 255.0, 102.0 / 255.0, 186.0 / 255.0),
            ),
            (
                Color::from_rgb(44.0 / 255.0, 24.0 / 255.0, 72.0 / 255.0),
                Color::from_rgb(98.0 / 255.0, 134.0 / 255.0, 202.0 / 255.0),
            ),
            (
                Color::from_rgb(54.0 / 255.0, 28.0 / 255.0, 56.0 / 255.0),
                Color::from_rgb(168.0 / 255.0, 102.0 / 255.0, 118.0 / 255.0),
            ),
        ];
        let (c1, c2) = palettes[(seed as usize) % palettes.len()];
        let grad = gradient::Linear::new(Radians(2.35))
            .add_stop(0.0, c1)
            .add_stop(1.0, c2);
        container::Style {
            background: Some(Background::Gradient(Gradient::Linear(grad))),
            border: Border {
                color: BORDER_CARD,
                width: 1.0,
                radius: radius.into(),
            },
            ..Default::default()
        }
    }
}

pub fn player_bar_box(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BG_PLAYER_BAR)),
        border: Border {
            color: BORDER_CARD,
            width: 1.0,
            radius: 16.0.into(),
        },
        ..Default::default()
    }
}

pub fn banner_box(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BG_SURFACE_ACTIVE)),
        border: Border {
            color: BORDER_ACCENT,
            width: 1.0,
            radius: 12.0.into(),
        },
        ..Default::default()
    }
}

pub fn status_pill_connected(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(STATUS_GREEN_BG)),
        text_color: Some(STATUS_GREEN),
        border: Border {
            color: Color::from_rgba(74.0 / 255.0, 222.0 / 255.0, 128.0 / 255.0, 0.28),
            width: 1.0,
            radius: 10.0.into(),
        },
        ..Default::default()
    }
}

pub fn status_pill_accent(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(ACCENT_PILL_BG)),
        text_color: Some(ACCENT_BRIGHT),
        border: Border {
            color: BORDER_CARD,
            width: 1.0,
            radius: 10.0.into(),
        },
        ..Default::default()
    }
}

pub fn status_pill_muted(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BG_SURFACE_ELEVATED)),
        text_color: Some(TEXT_MUTED),
        border: Border {
            color: BORDER_SUBTLE,
            width: 1.0,
            radius: 10.0.into(),
        },
        ..Default::default()
    }
}

pub fn divider_line(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BORDER_SUBTLE)),
        ..Default::default()
    }
}

pub fn tooltip_box(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BG_SURFACE_ELEVATED)),
        text_color: Some(TEXT_PRIMARY),
        border: Border {
            color: BORDER_CARD,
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
        background: Some(Background::Color(BG_SURFACE)),
        border: Border {
            color: BORDER_SUBTLE,
            width: 1.0,
            radius: 20.0.into(),
        },
        ..Default::default()
    }
}

// ── Button Styles ────────────────────────────────────────────────────────────

pub fn hero_cta_button(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => Color::WHITE,
        button::Status::Pressed => ACCENT_BRIGHT,
        _ => ACCENT_SOFT,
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
        button::Status::Hovered => ACCENT_HOVER,
        button::Status::Pressed => ACCENT_PRESSED,
        _ => ACCENT,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: TEXT_ON_ACCENT,
        border: Border {
            radius: 10.0.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn play_circle_button(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => ACCENT_BRIGHT,
        button::Status::Pressed => ACCENT_PRESSED,
        _ => ACCENT,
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

pub fn mini_play_circle(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = if active {
            match status {
                button::Status::Hovered => ACCENT_BRIGHT,
                _ => ACCENT,
            }
        } else {
            match status {
                button::Status::Hovered => ACCENT_GLOW_BG,
                button::Status::Pressed => ACCENT_PILL_BG,
                _ => Color::from_rgba(1.0, 1.0, 1.0, 0.12),
            }
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: if active { TEXT_ON_ACCENT } else { TEXT_PRIMARY },
            border: Border {
                color: if active {
                    Color::TRANSPARENT
                } else {
                    Color::from_rgba(1.0, 1.0, 1.0, 0.16)
                },
                width: if active { 0.0 } else { 1.0 },
                radius: 999.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn subtle_button(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => BG_SURFACE_ACTIVE,
        button::Status::Pressed => BG_SURFACE_ELEVATED,
        _ => BG_SURFACE_ELEVATED,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: TEXT_PRIMARY,
        border: Border {
            color: match status {
                button::Status::Hovered => BORDER_CARD,
                _ => BORDER_SUBTLE,
            },
            width: 1.0,
            radius: 10.0.into(),
        },
        ..Default::default()
    }
}

pub fn pill_subtle_button(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => BG_SURFACE_ACTIVE,
        button::Status::Pressed => BG_SURFACE,
        _ => BG_SURFACE_ELEVATED,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: TEXT_SECONDARY,
        border: Border {
            color: match status {
                button::Status::Hovered => BORDER_CARD,
                _ => BORDER_SUBTLE,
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
            BG_SURFACE_ACTIVE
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
                    BORDER_CARD
                } else {
                    Color::TRANSPARENT
                },
                width: if active { 1.0 } else { 0.0 },
                radius: 10.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn track_row_button(is_playing: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = if is_playing {
            Color::from_rgba(181.0 / 255.0, 137.0 / 255.0, 1.0, 0.12)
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
                    BORDER_CARD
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
            BG_SURFACE_ACTIVE
        } else if matches!(status, button::Status::Hovered) {
            BG_SURFACE_ELEVATED
        } else {
            Color::TRANSPARENT
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: TEXT_PRIMARY,
            border: Border {
                color: if is_playing {
                    BORDER_CARD
                } else {
                    Color::TRANSPARENT
                },
                width: if is_playing { 1.0 } else { 0.0 },
                radius: 10.0.into(),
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
                ACCENT_BRIGHT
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
        button::Status::Hovered => BORDER_ACCENT,
        _ => BORDER_SUBTLE,
    };
    button::Style {
        background: Some(Background::Color(BG_SURFACE)),
        text_color: TEXT_PRIMARY,
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 14.0.into(),
        },
        ..Default::default()
    }
}

#[allow(dead_code)]
pub fn carousel_dot(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = if active {
            ACCENT_BRIGHT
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
        selection: ACCENT_GLOW_BG,
    }
}

pub fn dark_input(_theme: &Theme, status: text_input::Status) -> text_input::Style {
    let border_color = match status {
        text_input::Status::Focused => ACCENT,
        text_input::Status::Hovered => BORDER_CARD,
        _ => BORDER_SUBTLE,
    };
    text_input::Style {
        background: Background::Color(BG_APP),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 10.0.into(),
        },
        icon: TEXT_MUTED,
        placeholder: TEXT_MUTED,
        value: TEXT_PRIMARY,
        selection: ACCENT_GLOW_BG,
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
                Background::Color(ACCENT),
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
            background: Background::Color(ACCENT_SOFT),
            border_width: 1.5,
            border_color: ACCENT,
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
            ACCENT
        } else {
            BG_SURFACE_ELEVATED
        },
        background_border_width: 1.0,
        background_border_color: if is_toggled { ACCENT } else { BORDER_SUBTLE },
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
        scrollable::Status::Hovered { .. } | scrollable::Status::Dragged { .. } => ACCENT,
        _ => Color::from_rgba(181.0 / 255.0, 137.0 / 255.0, 1.0, 0.24),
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
        button::Status::Hovered | button::Status::Pressed => ACCENT_BRIGHT,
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
                    (Color::from_rgb(201.0 / 255.0, 54.0 / 255.0, 80.0 / 255.0), Color::WHITE)
                } else {
                    (Color::from_rgba(181.0 / 255.0, 137.0 / 255.0, 1.0, 0.16), TEXT_PRIMARY)
                }
            }
            button::Status::Pressed => {
                if is_close {
                    (Color::from_rgb(168.0 / 255.0, 40.0 / 255.0, 64.0 / 255.0), Color::WHITE)
                } else {
                    (Color::from_rgba(181.0 / 255.0, 137.0 / 255.0, 1.0, 0.24), TEXT_PRIMARY)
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

/// Spotify-inspired atmospheric gradient header for the Artist Profile page.
pub fn artist_banner_box(seed: u64) -> impl Fn(&Theme) -> container::Style {
    move |_theme| {
        let palettes: [(Color, Color); 5] = [
            (
                Color::from_rgb(76.0 / 255.0, 96.0 / 255.0, 126.0 / 255.0),
                Color::from_rgb(24.0 / 255.0, 26.0 / 255.0, 40.0 / 255.0),
            ),
            (
                Color::from_rgb(86.0 / 255.0, 58.0 / 255.0, 134.0 / 255.0),
                Color::from_rgb(24.0 / 255.0, 18.0 / 255.0, 42.0 / 255.0),
            ),
            (
                Color::from_rgb(56.0 / 255.0, 88.0 / 255.0, 118.0 / 255.0),
                Color::from_rgb(20.0 / 255.0, 24.0 / 255.0, 38.0 / 255.0),
            ),
            (
                Color::from_rgb(104.0 / 255.0, 54.0 / 255.0, 108.0 / 255.0),
                Color::from_rgb(26.0 / 255.0, 18.0 / 255.0, 36.0 / 255.0),
            ),
            (
                Color::from_rgb(66.0 / 255.0, 74.0 / 255.0, 132.0 / 255.0),
                Color::from_rgb(20.0 / 255.0, 20.0 / 255.0, 38.0 / 255.0),
            ),
        ];
        let (top_c, bot_c) = palettes[(seed as usize) % palettes.len()];
        let grad = gradient::Linear::new(Radians(std::f32::consts::PI))
            .add_stop(0.0, top_c)
            .add_stop(1.0, bot_c);
        container::Style {
            background: Some(Background::Gradient(Gradient::Linear(grad))),
            border: Border {
                color: BORDER_CARD,
                width: 1.0,
                radius: 18.0.into(),
            },
            ..Default::default()
        }
    }
}
