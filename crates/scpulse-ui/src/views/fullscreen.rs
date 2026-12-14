use super::{build_lyrics_body, open_artist_msg};
use crate::theme;
use crate::widgets::{self, IconKind};
use crate::{Message, ScPulseUi};
use iced::widget::{
    button, column, container, horizontal_space, image, row, stack, text, vertical_space,
};
use iced::{Alignment, Color, ContentFit, Element, Length};
use scpulse_core::{format_duration_ms, PlaybackStatus, RepeatMode};

pub(super) fn build_fullscreen_player(app: &ScPulseUi) -> Element<'_, Message> {
    let (title, artist, duration_ms, seed, liked, art_handle, real_wf) =
        match &app.snapshot.current_track {
            Some(t) => (
                t.title.clone(),
                t.artist.clone(),
                t.duration_ms,
                t.id,
                t.liked,
                app.hd_artwork_for(t.id),
                app.waveform_cache.get(&t.id).map(|v| v.as_slice()),
            ),
            None => (
                "Ничего не играет".to_string(),
                "Выберите трек из вашей медиатеки".to_string(),
                0,
                0,
                false,
                None,
                None,
            ),
        };

    let active_pos_ms = app
        .seek_preview_ms
        .unwrap_or(app.display_position_ms)
        .min(duration_ms.max(1));
    let progress = if duration_ms > 0 {
        (active_pos_ms as f32 / duration_ms as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let is_playing = app.snapshot.status == PlaybackStatus::Playing;
    let accent = app.cover_accent_for(seed);
    let accent_bright = Color::from_rgb(
        (accent.r + (1.0 - accent.r) * 0.30).clamp(0.0, 1.0),
        (accent.g + (1.0 - accent.g) * 0.30).clamp(0.0, 1.0),
        (accent.b + (1.0 - accent.b) * 0.30).clamp(0.0, 1.0),
    );
    let blurred_bg = app.blurred_artwork_for(seed);

    let top_row = row![
        button(
            row![
                widgets::icon(IconKind::Collapse, 14.0, theme::TEXT_SECONDARY),
                text("Свернуть").size(12),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .on_press(Message::ToggleFullscreenPlayer)
        .padding([7, 12])
        .style(theme::pill_subtle_button),
        horizontal_space(),
        container(text("Трек во весь экран • Live Lyrics").size(11))
            .padding([5, 12])
            .style(theme::status_pill_custom(accent)),
    ]
    .align_y(Alignment::Center);

    let cover = widgets::track_cover(
        seed,
        art_handle,
        Length::Fixed(220.0),
        Length::Fixed(220.0),
        22.0,
    );

    let full_wave: Element<'_, Message> = if duration_ms > 0 {
        widgets::interactive_waveform_accent(
            seed,
            real_wf,
            progress,
            app.snapshot.current_track.is_some(),
            is_playing,
            app.anim_phase,
            72,
            48.0,
            duration_ms,
            Some(accent),
            Message::SeekDragging,
            Message::SeekCommit,
        )
    } else {
        widgets::waveform(
            seed,
            real_wf,
            progress,
            app.snapshot.current_track.is_some(),
            is_playing,
            app.anim_phase,
            72,
            48.0,
        )
    };

    let wave_row = row![
        text(format_duration_ms(active_pos_ms))
            .size(12)
            .wrapping(text::Wrapping::None)
            .color(theme::TEXT_SECONDARY),
        full_wave,
        text(format_duration_ms(duration_ms))
            .size(12)
            .wrapping(text::Wrapping::None)
            .color(theme::TEXT_SECONDARY),
    ]
    .spacing(12)
    .align_y(Alignment::Center)
    .width(Length::Fill);

    let controls = row![
        button(widgets::icon(
            IconKind::Shuffle,
            15.0,
            if app.snapshot.shuffle {
                accent_bright
            } else {
                theme::TEXT_MUTED
            },
        ))
        .on_press(Message::ToggleShuffle)
        .padding(8)
        .style(theme::ghost_icon_button(app.snapshot.shuffle)),
        button(widgets::icon(IconKind::Prev, 17.0, theme::TEXT_PRIMARY))
            .on_press(Message::Previous)
            .padding(8)
            .style(theme::ghost_icon_button(false)),
        button(
            container(widgets::icon(
                if is_playing {
                    IconKind::Pause
                } else {
                    IconKind::Play
                },
                18.0,
                theme::TEXT_ON_ACCENT,
            ))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
        )
        .on_press(Message::TogglePlayPause)
        .width(Length::Fixed(52.0))
        .height(Length::Fixed(52.0))
        .padding(0)
        .style(theme::play_circle_button_accent(accent)),
        button(widgets::icon(IconKind::Next, 17.0, theme::TEXT_PRIMARY))
            .on_press(Message::Next)
            .padding(8)
            .style(theme::ghost_icon_button(false)),
        button(widgets::icon(
            IconKind::Repeat,
            15.0,
            if app.snapshot.repeat != RepeatMode::Off {
                accent_bright
            } else {
                theme::TEXT_MUTED
            },
        ))
        .on_press(Message::CycleRepeat)
        .padding(8)
        .style(theme::ghost_icon_button(
            app.snapshot.repeat != RepeatMode::Off,
        )),
        button(widgets::icon(
            if liked {
                IconKind::HeartFilled
            } else {
                IconKind::Heart
            },
            15.0,
            if liked {
                accent_bright
            } else {
                theme::TEXT_MUTED
            },
        ))
        .on_press(Message::ToggleLikeCurrent)
        .padding(8)
        .style(theme::ghost_icon_button(liked)),
    ]
    .spacing(14)
    .align_y(Alignment::Center);

    let fs_artist_el: Element<'_, Message> = if let Some(cur) = &app.snapshot.current_track {
        button(text(artist).size(14))
            .on_press(open_artist_msg(cur))
            .padding(0)
            .style(theme::artist_link_button)
            .into()
    } else {
        text(artist).size(14).color(theme::TEXT_SECONDARY).into()
    };

    let left_player = column![
        vertical_space(),
        cover,
        column![
            text(title).size(24).color(theme::TEXT_PRIMARY),
            fs_artist_el,
        ]
        .spacing(4)
        .align_x(Alignment::Center),
        wave_row,
        controls,
        vertical_space(),
    ]
    .spacing(16)
    .align_x(Alignment::Center)
    .width(Length::FillPortion(5))
    .height(Length::Fill);

    let right_lyrics = container(
        column![
            row![
                text("Live Lyrics").size(14).color(accent_bright),
                horizontal_space(),
            ],
            build_lyrics_body(app, true),
        ]
        .spacing(14)
        .height(Length::Fill),
    )
    .padding(20)
    .width(Length::FillPortion(5))
    .height(Length::Fill)
    .style(theme::fullscreen_lyrics_card_accent(accent));

    let body = row![left_player, right_lyrics]
        .spacing(24)
        .width(Length::Fill)
        .height(Length::Fill);

    let fg = container(
        column![top_row, body]
            .spacing(18)
            .padding(24)
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill);

    let particles_layer = widgets::bass_nation_particles(
        app.bg_time,
        app.bass_travel,
        app.bass_energy,
        is_playing,
        seed,
        Some(accent),
        blurred_bg.is_some(),
    );

    if let Some(bg_handle) = blurred_bg {
        let blurred_layer = image(bg_handle.clone())
            .width(Length::Fill)
            .height(Length::Fill)
            .content_fit(ContentFit::Fill);
        stack![blurred_layer, particles_layer, fg]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    } else {
        stack![particles_layer, fg]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}

// ── Settings View ────────────────────────────────────────────────────────────
