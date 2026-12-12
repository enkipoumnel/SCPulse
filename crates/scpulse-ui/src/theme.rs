use iced::widget::{button, container, progress_bar, scrollable, slider, text_input};
use iced::{Background, Border, Color, Theme};

pub const BG_APP: Color = Color::from_rgb(13.0 / 255.0, 14.0 / 255.0, 18.0 / 255.0);
pub const BG_SIDEBAR: Color = Color::from_rgb(18.0 / 255.0, 19.0 / 255.0, 26.0 / 255.0);
pub const BG_CARD: Color = Color::from_rgb(25.0 / 255.0, 27.0 / 255.0, 36.0 / 255.0);
pub const BG_CARD_ACTIVE: Color = Color::from_rgb(35.0 / 255.0, 31.0 / 255.0, 40.0 / 255.0);
pub const BG_HOVER: Color = Color::from_rgb(34.0 / 255.0, 37.0 / 255.0, 51.0 / 255.0);
pub const BG_PLAYER_BAR: Color = Color::from_rgb(16.0 / 255.0, 17.0 / 255.0, 23.0 / 255.0);

pub const ACCENT_ORANGE: Color = Color::from_rgb(1.0, 85.0 / 255.0, 0.0);
pub const ACCENT_ORANGE_HOVER: Color = Color::from_rgb(1.0, 110.0 / 255.0, 36.0 / 255.0);

pub const TEXT_PRIMARY: Color = Color::from_rgb(242.0 / 255.0, 244.0 / 255.0, 248.0 / 255.0);
pub const TEXT_MUTED: Color = Color::from_rgb(142.0 / 255.0, 149.0 / 255.0, 168.0 / 255.0);
pub const BORDER_SUBTLE: Color = Color::from_rgb(38.0 / 255.0, 42.0 / 255.0, 56.0 / 255.0);

pub fn app_root(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BG_APP)),
        text_color: Some(TEXT_PRIMARY),
        ..Default::default()
    }
}

pub fn sidebar_box(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BG_SIDEBAR)),
        border: Border {
            color: BORDER_SUBTLE,
            width: 1.0,
            radius: 0.0.into(),
        },
        ..Default::default()
    }
}

pub fn top_bar_box(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BG_SIDEBAR)),
        border: Border {
            color: BORDER_SUBTLE,
            width: 1.0,
            radius: 0.0.into(),
        },
        ..Default::default()
    }
}

pub fn player_bar_box(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BG_PLAYER_BAR)),
        border: Border {
            color: BORDER_SUBTLE,
            width: 1.0,
            radius: 0.0.into(),
        },
        ..Default::default()
    }
}

pub fn card_box(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BG_CARD)),
        border: Border {
            color: BORDER_SUBTLE,
            width: 1.0,
            radius: 10.0.into(),
        },
        ..Default::default()
    }
}

pub fn badge_orange(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(ACCENT_ORANGE)),
        text_color: Some(Color::WHITE),
        border: Border {
            radius: 6.0.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn primary_button(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => ACCENT_ORANGE_HOVER,
        button::Status::Pressed => Color::from_rgb(0.85, 0.28, 0.0),
        _ => ACCENT_ORANGE,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: Color::WHITE,
        border: Border {
            radius: 8.0.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn subtle_button(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => BG_HOVER,
        button::Status::Pressed => BG_CARD_ACTIVE,
        _ => BG_CARD,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: TEXT_PRIMARY,
        border: Border {
            color: BORDER_SUBTLE,
            width: 1.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

pub fn nav_button(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = if active {
            BG_CARD_ACTIVE
        } else if matches!(status, button::Status::Hovered) {
            BG_HOVER
        } else {
            Color::TRANSPARENT
        };
        let text_color = if active { ACCENT_ORANGE } else { TEXT_PRIMARY };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color,
            border: Border {
                color: if active {
                    ACCENT_ORANGE
                } else {
                    Color::TRANSPARENT
                },
                width: if active { 1.0 } else { 0.0 },
                radius: 8.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn track_row_button(is_playing: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = if is_playing {
            BG_CARD_ACTIVE
        } else if matches!(status, button::Status::Hovered) {
            BG_HOVER
        } else {
            BG_CARD
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: TEXT_PRIMARY,
            border: Border {
                color: if is_playing {
                    ACCENT_ORANGE
                } else {
                    Color::TRANSPARENT
                },
                width: if is_playing { 1.0 } else { 0.0 },
                radius: 8.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn ghost_icon_button(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = match status {
            button::Status::Hovered => BG_HOVER,
            _ => Color::TRANSPARENT,
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: if active { ACCENT_ORANGE } else { TEXT_MUTED },
            border: Border {
                radius: 6.0.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub fn dark_input(_theme: &Theme, status: text_input::Status) -> text_input::Style {
    let border_color = match status {
        text_input::Status::Focused => ACCENT_ORANGE,
        text_input::Status::Hovered => TEXT_MUTED,
        _ => BORDER_SUBTLE,
    };
    text_input::Style {
        background: Background::Color(BG_APP),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 8.0.into(),
        },
        icon: TEXT_MUTED,
        placeholder: TEXT_MUTED,
        value: TEXT_PRIMARY,
        selection: ACCENT_ORANGE,
    }
}

pub fn orange_progress(_theme: &Theme) -> progress_bar::Style {
    progress_bar::Style {
        background: Background::Color(BG_HOVER),
        bar: Background::Color(ACCENT_ORANGE),
        border: Border {
            radius: 3.0.into(),
            ..Default::default()
        },
    }
}

pub fn volume_slider(_theme: &Theme, _status: slider::Status) -> slider::Style {
    slider::Style {
        rail: slider::Rail {
            backgrounds: (
                Background::Color(ACCENT_ORANGE),
                Background::Color(BG_HOVER),
            ),
            width: 4.0,
            border: Border {
                radius: 2.0.into(),
                ..Default::default()
            },
        },
        handle: slider::Handle {
            shape: slider::HandleShape::Circle { radius: 6.0 },
            background: Background::Color(Color::WHITE),
            border_width: 1.5,
            border_color: ACCENT_ORANGE,
        },
    }
}

pub fn dark_scrollable(_theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let scroller_color = match status {
        scrollable::Status::Hovered { .. } | scrollable::Status::Dragged { .. } => ACCENT_ORANGE,
        _ => BORDER_SUBTLE,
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
