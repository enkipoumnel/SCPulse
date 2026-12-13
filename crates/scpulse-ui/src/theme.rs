use iced::widget::{button, container, scrollable, slider, text_input, toggler};
use iced::{Background, Border, Color, Shadow, Theme, Vector};

// ── Core Dark-Lavender Palette (Reference Aesthetic) ─────────────────────────
pub const BG_CANVAS: Color = Color::from_rgb(10.0 / 255.0, 8.0 / 255.0, 16.0 / 255.0);
pub const BG_APP: Color = Color::from_rgb(15.0 / 255.0, 12.0 / 255.0, 23.0 / 255.0);
pub const BG_SIDEBAR: Color = Color::from_rgb(19.0 / 255.0, 16.0 / 255.0, 28.0 / 255.0);
pub const BG_SURFACE: Color = Color::from_rgb(24.0 / 255.0, 20.0 / 255.0, 36.0 / 255.0);
pub const BG_SURFACE_ELEVATED: Color = Color::from_rgb(33.0 / 255.0, 27.0 / 255.0, 48.0 / 255.0);
pub const BG_SURFACE_ACTIVE: Color = Color::from_rgb(44.0 / 255.0, 34.0 / 255.0, 66.0 / 255.0);
pub const BG_PLAYER_BAR: Color = Color::from_rgb(20.0 / 255.0, 16.0 / 255.0, 31.0 / 255.0);

pub const ACCENT: Color = Color::from_rgb(181.0 / 255.0, 137.0 / 255.0, 255.0 / 255.0);
pub const ACCENT_BRIGHT: Color = Color::from_rgb(212.0 / 255.0, 184.0 / 255.0, 255.0 / 255.0);
pub const ACCENT_SOFT: Color = Color::from_rgb(228.0 / 255.0, 215.0 / 255.0, 255.0 / 255.0);
pub const ACCENT_HOVER: Color = Color::from_rgb(196.0 / 255.0, 158.0 / 255.0, 255.0 / 255.0);
pub const ACCENT_PRESSED: Color = Color::from_rgb(155.0 / 255.0, 107.0 / 255.0, 242.0 / 255.0);
pub const ACCENT_PILL_BG: Color = Color::from_rgba(181.0 / 255.0, 137.0 / 255.0, 255.0 / 255.0, 0.16);
pub const ACCENT_GLOW_BG: Color = Color::from_rgba(181.0 / 255.0, 137.0 / 255.0, 255.0 / 255.0, 0.24);

pub const TEXT_PRIMARY: Color = Color::from_rgb(244.0 / 255.0, 241.0 / 255.0, 250.0 / 255.0);
pub const TEXT_SECONDARY: Color = Color::from_rgb(198.0 / 255.0, 190.0 / 255.0, 217.0 / 255.0);
pub const TEXT_MUTED: Color = Color::from_rgb(136.0 / 255.0, 126.0 / 255.0, 160.0 / 255.0);
pub const TEXT_DIM: Color = Color::from_rgb(93.0 / 255.0, 84.0 / 255.0, 115.0 / 255.0);
pub const TEXT_ON_ACCENT: Color = Color::from_rgb(19.0 / 255.0, 14.0 / 255.0, 31.0 / 255.0);

pub const BORDER_SUBTLE: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.065);
pub const BORDER_CARD: Color = Color::from_rgba(181.0 / 255.0, 137.0 / 255.0, 255.0 / 255.0, 0.12);
pub const BORDER_ACCENT: Color = Color::from_rgba(181.0 / 255.0, 137.0 / 255.0, 255.0 / 255.0, 0.45);

pub const STATUS_GREEN: Color = Color::from_rgb(74.0 / 255.0, 222.0 / 255.0, 128.0 / 255.0);
pub const STATUS_GREEN_BG: Color = Color::from_rgba(74.0 / 255.0, 222.0 / 255.0, 128.0 / 255.0, 0.14);
pub const STATUS_AMBER: Color = Color::from_rgb(251.0 / 255.0, 191.0 / 255.0, 36.0 / 255.0);

// ── Container Styles ─────────────────────────────────────────────────────────

pub fn app_root(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BG_CANVAS)),
        text_color: Some(TEXT_PRIMARY),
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

pub fn hero_card_box(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BG_SURFACE)),
        border: Border {
            color: BORDER_CARD,
            width: 1.0,
            radius: 16.0.into(),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.35),
            offset: Vector::new(0.0, 8.0),
            blur_radius: 20.0,
        },
        ..Default::default()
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
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.45),
            offset: Vector::new(0.0, 6.0),
            blur_radius: 18.0,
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
            color: Color::from_rgba(74.0 / 255.0, 222.0 / 255.0, 128.0 / 255.0, 0.25),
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

pub fn mix_card_overlay(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(
            12.0 / 255.0,
            9.0 / 255.0,
            20.0 / 255.0,
            0.52,
        ))),
        border: Border {
            color: BORDER_SUBTLE,
            width: 1.0,
            radius: 14.0.into(),
        },
        ..Default::default()
    }
}

// ── Button Styles ────────────────────────────────────────────────────────────

/// Soft lilac-white pill CTA button (matches "▶ Слушать" in the hero banner).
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

/// Primary lavender accent button (Play All, Save, active pills).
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

/// Circular lavender Play/Pause button (matches bottom player bar & Now Playing card).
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

/// Small translucent circular play button (matches track rows & "Для вас" cards).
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
                _ => Color::from_rgba(1.0, 1.0, 1.0, 0.11),
            }
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: if active { TEXT_ON_ACCENT } else { TEXT_PRIMARY },
            border: Border {
                color: if active {
                    Color::TRANSPARENT
                } else {
                    Color::from_rgba(1.0, 1.0, 1.0, 0.14)
                },
                width: if active { 0.0 } else { 1.0 },
                radius: 999.0.into(),
            },
            ..Default::default()
        }
    }
}

/// Subtle elevated dark surface button.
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

/// Pill-shaped subtle button (matches "+ Добавить источник", account pill, etc.).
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

/// Sidebar navigation pill button.
pub fn nav_button(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = if active {
            BG_SURFACE_ACTIVE
        } else if matches!(status, button::Status::Hovered) {
            Color::from_rgba(1.0, 1.0, 1.0, 0.045)
        } else {
            Color::TRANSPARENT
        };
        let text_color = if active {
            TEXT_PRIMARY
        } else if matches!(status, button::Status::Hovered) {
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

/// Track row container button (sleek dark row with subtle lavender highlight when playing).
pub fn track_row_button(is_playing: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = if is_playing {
            Color::from_rgba(181.0 / 255.0, 137.0 / 255.0, 255.0 / 255.0, 0.10)
        } else if matches!(status, button::Status::Hovered) {
            Color::from_rgba(1.0, 1.0, 1.0, 0.04)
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

/// Queue row button (right panel).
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

/// Transparent icon button with hover halo.
pub fn ghost_icon_button(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = match status {
            button::Status::Hovered => Color::from_rgba(1.0, 1.0, 1.0, 0.08),
            button::Status::Pressed => Color::from_rgba(1.0, 1.0, 1.0, 0.12),
            _ => Color::TRANSPARENT,
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: if active { ACCENT } else { TEXT_MUTED },
            border: Border {
                radius: 999.0.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

/// Mix / Release card button (transparent wrapper so custom canvas art shines).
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

/// Carousel dot button.
pub fn carousel_dot(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = if active {
            ACCENT
        } else if matches!(status, button::Status::Hovered) {
            TEXT_SECONDARY
        } else {
            Color::from_rgba(1.0, 1.0, 1.0, 0.25)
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

pub fn accent_slider(_theme: &Theme, status: slider::Status) -> slider::Style {
    let handle_radius = match status {
        slider::Status::Hovered | slider::Status::Dragged => 6.5,
        _ => 5.0,
    };
    slider::Style {
        rail: slider::Rail {
            backgrounds: (
                Background::Color(ACCENT),
                Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.12)),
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

pub fn dark_scrollable(_theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let scroller_color = match status {
        scrollable::Status::Hovered { .. } | scrollable::Status::Dragged { .. } => ACCENT,
        _ => Color::from_rgba(181.0 / 255.0, 137.0 / 255.0, 255.0 / 255.0, 0.22),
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
