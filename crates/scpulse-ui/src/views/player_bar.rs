use super::{open_artist_msg, tip, truncate_str};
use crate::theme;
use crate::widgets::{self, IconKind};
use crate::{ActiveTab, Message, RightPanelMode, ScPulseUi};
use iced::widget::{button, column, container, row, slider, text};
use iced::{Alignment, Element, Length};
use scpulse_core::{format_duration_ms, PlaybackStatus, RepeatMode};

pub(super) fn build_player_bar(app: &ScPulseUi) -> Element<'_, Message> {
    let (title, artist, duration_ms, liked, seed, art_handle) = match &app.snapshot.current_track {
        Some(t) => (
            truncate_str(&t.title, 28),
            truncate_str(&t.artist, 26),
            t.duration_ms,
            t.liked,
            t.id,
            app.artwork_cache.get(&t.id),
        ),
        None => (
            "Ничего не играет".to_string(),
            "Выберите трек или Ctrl+Alt+Space".to_string(),
            0,
            false,
            7,
            None,
        ),
    };

    let cover = widgets::track_cover(
        seed,
        art_handle,
        Length::Fixed(44.0),
        Length::Fixed(44.0),
        10.0,
    );

    let is_compact_bar = app.window_width < 920.0;
    let bar_artist_text = truncate_str(&artist, if is_compact_bar { 16 } else { 26 });
    let bar_artist_el: Element<'_, Message> = if let Some(cur) = &app.snapshot.current_track {
        button(text(bar_artist_text).size(11))
            .on_press(open_artist_msg(cur))
            .padding(0)
            .style(theme::artist_link_button)
            .into()
    } else {
        text(bar_artist_text)
            .size(11)
            .color(theme::TEXT_MUTED)
            .into()
    };

    let left_info = row![
        cover,
        column![
            text(truncate_str(&title, if is_compact_bar { 18 } else { 28 }))
                .size(13)
                .color(theme::TEXT_PRIMARY),
            bar_artist_el,
        ]
        .spacing(2)
        .width(Length::Fixed(if is_compact_bar { 126.0 } else { 180.0 })),
        button(widgets::icon(
            if liked {
                IconKind::HeartFilled
            } else {
                IconKind::Heart
            },
            15.0,
            if liked {
                theme::ACCENT
            } else {
                theme::TEXT_MUTED
            },
        ))
        .on_press(Message::ToggleLikeCurrent)
        .padding(5)
        .style(theme::ghost_icon_button(liked)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let is_playing = app.snapshot.status == PlaybackStatus::Playing;
    let is_buffering = app.snapshot.status == PlaybackStatus::Buffering;
    let play_center: Element<'_, Message> = if is_buffering {
        text("…").size(18).color(theme::TEXT_ON_ACCENT).into()
    } else {
        widgets::icon(
            if is_playing {
                IconKind::Pause
            } else {
                IconKind::Play
            },
            15.0,
            theme::TEXT_ON_ACCENT,
        )
    };
    let controls_row = row![
        tip(
            button(widgets::icon(
                IconKind::Shuffle,
                14.0,
                if app.snapshot.shuffle {
                    theme::ACCENT_BRIGHT
                } else {
                    theme::TEXT_MUTED
                },
            ))
            .on_press(Message::ToggleShuffle)
            .padding(5)
            .style(theme::ghost_icon_button(app.snapshot.shuffle)),
            "Перемешать",
        ),
        tip(
            button(widgets::icon(IconKind::Prev, 15.0, theme::TEXT_PRIMARY))
                .on_press(Message::Previous)
                .padding(5)
                .style(theme::ghost_icon_button(false)),
            "Предыдущий трек",
        ),
        tip(
            button(
                container(play_center)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
            )
            .on_press(Message::TogglePlayPause)
            .width(Length::Fixed(38.0))
            .height(Length::Fixed(38.0))
            .padding(0)
            .style(theme::play_circle_button),
            if is_buffering {
                "Загрузка потока…"
            } else if is_playing {
                "Пауза (Ctrl+Space)"
            } else {
                "Играть (Ctrl+Space)"
            },
        ),
        tip(
            button(widgets::icon(IconKind::Next, 15.0, theme::TEXT_PRIMARY))
                .on_press(Message::Next)
                .padding(5)
                .style(theme::ghost_icon_button(false)),
            "Следующий трек",
        ),
        tip(
            button(widgets::icon(
                IconKind::Repeat,
                14.0,
                if app.snapshot.repeat != RepeatMode::Off {
                    theme::ACCENT_BRIGHT
                } else {
                    theme::TEXT_MUTED
                },
            ))
            .on_press(Message::CycleRepeat)
            .padding(5)
            .style(theme::ghost_icon_button(
                app.snapshot.repeat != RepeatMode::Off,
            )),
            match app.snapshot.repeat {
                RepeatMode::Off => "Повтор: выкл",
                RepeatMode::All => "Повтор: все треки",
                RepeatMode::One => "Повтор: текущий трек",
            },
        ),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    let max_ms = duration_ms.max(1);
    let active_pos_ms = app
        .seek_preview_ms
        .unwrap_or(app.display_position_ms)
        .min(max_ms);

    let seek_slider = slider(
        0.0..=(max_ms as f32),
        active_pos_ms as f32,
        Message::SeekDragging,
    )
    .on_release(Message::SeekCommit)
    .step(1000.0_f32)
    .width(Length::Fill)
    .style(theme::accent_slider);

    let time_label = text(format!(
        "{} / {}",
        format_duration_ms(active_pos_ms),
        format_duration_ms(duration_ms)
    ))
    .size(11)
    .wrapping(text::Wrapping::None)
    .color(theme::TEXT_MUTED);

    let center_block = row![controls_row, seek_slider, time_label]
        .spacing(14)
        .align_y(Alignment::Center)
        .width(Length::Fill);

    let lyrics_active = if app.window_width < 1120.0 {
        app.active_tab == ActiveTab::Lyrics
    } else {
        app.show_right_panel && app.right_panel_mode == RightPanelMode::Lyrics
    };
    let queue_active_bar = if app.window_width < 1120.0 {
        app.active_tab == ActiveTab::Queue
    } else {
        app.show_right_panel && app.right_panel_mode == RightPanelMode::Queue
    };
    let right_controls = row![
        widgets::icon(IconKind::Volume, 14.0, theme::TEXT_MUTED),
        slider(0.0..=1.0, app.snapshot.volume, Message::VolumeChanged)
            .step(0.01_f32)
            .width(Length::Fixed(92.0))
            .style(theme::accent_slider),
        tip(
            button(widgets::icon(
                IconKind::Lyrics,
                14.0,
                if lyrics_active {
                    theme::ACCENT_BRIGHT
                } else {
                    theme::TEXT_MUTED
                },
            ))
            .on_press(Message::SetRightPanelMode(if lyrics_active {
                RightPanelMode::Queue
            } else {
                RightPanelMode::Lyrics
            }))
            .padding(5)
            .style(theme::ghost_icon_button(lyrics_active)),
            "Live Lyrics",
        ),
        tip(
            button(widgets::icon(
                IconKind::Queue,
                14.0,
                if queue_active_bar {
                    theme::ACCENT_BRIGHT
                } else {
                    theme::TEXT_MUTED
                },
            ))
            .on_press(Message::ToggleRightPanel)
            .padding(5)
            .style(theme::ghost_icon_button(queue_active_bar)),
            "Очередь",
        ),
        tip(
            button(widgets::icon(
                IconKind::Sliders,
                14.0,
                if app.active_tab == ActiveTab::Settings {
                    theme::ACCENT_BRIGHT
                } else {
                    theme::TEXT_MUTED
                },
            ))
            .on_press(Message::SelectTab(ActiveTab::Settings))
            .padding(5)
            .style(theme::ghost_icon_button(
                app.active_tab == ActiveTab::Settings,
            )),
            "Настройки",
        ),
        tip(
            button(widgets::icon(
                IconKind::Expand,
                14.0,
                if app.fullscreen_player {
                    theme::ACCENT_BRIGHT
                } else {
                    theme::TEXT_MUTED
                },
            ))
            .on_press(Message::ToggleFullscreenPlayer)
            .padding(5)
            .style(theme::ghost_icon_button(app.fullscreen_player)),
            "Трек во весь экран (Esc)",
        ),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    let bar = row![left_info, center_block, right_controls]
        .spacing(16)
        .align_y(Alignment::Center)
        .padding([10, 16]);

    container(bar)
        .width(Length::Fill)
        .height(Length::Fixed(72.0))
        .style(theme::player_bar_box)
        .into()
}
