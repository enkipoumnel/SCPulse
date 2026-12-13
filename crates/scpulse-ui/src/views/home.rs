use super::{build_waveform_track_row, tip, truncate_str};
use crate::theme;
use crate::widgets::{self, IconKind};
use crate::{ActiveTab, Message, ScPulseUi};
use iced::widget::{
    button, column, container, horizontal_space, row, scrollable, text, vertical_space,
};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding};

pub(super) fn build_home_view(app: &ScPulseUi) -> Element<'_, Message> {
    let hero = build_hero_banner(app);
    let for_you = build_for_you_section(app);
    let feed = build_home_feed_section(app);
    let releases = build_releases_section(app);

    widgets::smooth_scroll_area(
        scrollable(
            column![hero, for_you, feed, releases]
                .spacing(20)
                .width(Length::Fill)
                .padding(Padding {
                    top: 0.0,
                    right: 6.0,
                    bottom: 12.0,
                    left: 0.0,
                }),
        )
        .id(crate::main_scroll_id())
        .direction(theme::slim_v_direction())
        .on_scroll(Message::MainScrolled)
        .height(Length::Fill)
        .style(theme::dark_scrollable),
        Message::SmoothWheel,
    )
}

pub(super) fn build_hero_banner(app: &ScPulseUi) -> Element<'_, Message> {
    let current_id = app.snapshot.current_track.as_ref().map(|t| t.id);
    let is_wave_active = current_id.is_some_and(|cid| app.wave_tracks.iter().any(|t| t.id == cid));
    let is_wave_playing = is_wave_active && app.snapshot.status == scpulse_core::PlaybackStatus::Playing;

    let display_track = if is_wave_active {
        app.snapshot.current_track.as_ref()
    } else {
        app.wave_tracks.first()
    };

    let seed = display_track.map(|t| t.id).unwrap_or(777);
    let art_handle = display_track.and_then(|t| app.artwork_cache.get(&t.id));

    let badge = if is_wave_playing {
        "• В эфире • Моя волна"
    } else {
        "• Моя волна • по вашим лайкам"
    };

    let subtitle = if is_wave_active {
        if let Some(cur) = &app.snapshot.current_track {
            format!(
                "Сейчас на волне: {} — {}",
                truncate_str(&cur.artist, 22),
                truncate_str(&cur.title, 28)
            )
        } else {
            "Персональный поток рекомендаций по вашим лайкам".to_string()
        }
    } else if app.wave_loading {
        "Подбираем свежие треки по вашим лайкам…".to_string()
    } else if !app.wave_tracks.is_empty() {
        format!(
            "Подобрано {} треков на основе ваших {} лайков — бесконечный поток",
            app.wave_tracks.len(),
            app.liked_tracks.len()
        )
    } else if !app.liked_tracks.is_empty() {
        format!(
            "Персональные рекомендации на основе ваших {} лайков",
            app.liked_tracks.len()
        )
    } else {
        "Ставьте лайки трекам, чтобы настроить «Мою волну»".to_string()
    };

    let cta_label = if app.wave_loading {
        "Подбираем…"
    } else if is_wave_playing {
        "Пауза"
    } else if is_wave_active {
        "Продолжить волну"
    } else {
        "Запустить волну"
    };

    let cta_row = row![
        button(
            row![
                widgets::icon(
                    if is_wave_playing {
                        IconKind::Pause
                    } else {
                        IconKind::Play
                    },
                    12.0,
                    theme::TEXT_ON_ACCENT,
                ),
                text(cta_label).size(13),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .on_press(if is_wave_active {
            Message::TogglePlayPause
        } else {
            Message::StartMyWave(false)
        })
        .padding([9, 20])
        .style(theme::hero_cta_button),
        tip(
            button(
                row![
                    widgets::icon(IconKind::Sync, 12.0, theme::TEXT_PRIMARY),
                    text("Обновить волну").size(12),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .on_press(Message::StartMyWave(true))
            .padding([8, 14])
            .style(theme::pill_subtle_button),
            "Собрать новые рекомендации по другим лайкнутым трекам",
        ),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let left_col = column![
        text(badge).size(12).color(theme::ACCENT_BRIGHT),
        text("Моя волна").size(30).color(theme::TEXT_PRIMARY),
        text(subtitle).size(13).color(theme::TEXT_SECONDARY),
        vertical_space(),
        cta_row,
    ]
    .spacing(6)
    .width(Length::Fill)
    .height(Length::Fill);

    let content: Element<'_, Message> = if app.window_width < 880.0 {
        container(left_col)
            .padding(20)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    } else {
        let wave_bars = widgets::waveform(
            seed.wrapping_add(31),
            None,
            if is_wave_playing { 0.65 } else { 0.35 },
            true,
            is_wave_playing,
            app.anim_phase,
            28,
            64.0,
        );
        let hero_art = widgets::track_cover(
            seed,
            art_handle,
            Length::Fixed(128.0),
            Length::Fixed(128.0),
            18.0,
        );
        row![
            left_col,
            container(wave_bars).width(Length::Fixed(120.0)),
            hero_art
        ]
        .spacing(18)
        .align_y(Alignment::Center)
        .padding(22)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    };

    container(content)
        .width(Length::Fill)
        .height(Length::Fixed(186.0))
        .style(theme::hero_gradient_box(seed))
        .into()
}

pub(super) fn build_for_you_section(app: &ScPulseUi) -> Element<'_, Message> {
    let header = row![
        button(
            row![
                text("Для вас").size(17).color(theme::TEXT_PRIMARY),
                widgets::icon(IconKind::ChevronRight, 14.0, theme::ACCENT_BRIGHT),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        )
        .on_press(Message::SelectTab(ActiveTab::ForYou))
        .padding([2, 4])
        .style(theme::ghost_icon_button(false)),
        horizontal_space(),
        button(text("Все жанры и подборки ›").size(12))
            .on_press(Message::SelectTab(ActiveTab::ForYou))
            .padding([4, 10])
            .style(theme::artist_link_button),
    ]
    .spacing(4)
    .align_y(Alignment::Center);

    let cards = [
        (
            0u8,
            "Мой микс",
            if app.liked_tracks.is_empty() {
                "На основе вкусов".to_string()
            } else {
                format!("{} любимых треков", app.liked_tracks.len())
            },
            app.liked_tracks.first(),
        ),
        (
            1u8,
            "Открытия",
            if app.stream_feed.is_empty() {
                "Новые артисты".to_string()
            } else {
                format!("{} в ленте", app.stream_feed.len())
            },
            app.stream_feed
                .first()
                .or_else(|| app.wave_tracks.first()),
        ),
        (
            2u8,
            "Недавние",
            if app.history_tracks.is_empty() {
                "История треков".to_string()
            } else {
                format!("{} прослушано", app.history_tracks.len())
            },
            app.history_tracks.first(),
        ),
        (
            3u8,
            "Плейлисты",
            if app.playlists.is_empty() {
                "Ваша коллекция".to_string()
            } else {
                format!("{} плейлистов", app.playlists.len())
            },
            app.playlists.first().and_then(|p| p.tracks.first()),
        ),
    ];

    let mut card_els: Vec<Element<'_, Message>> = Vec::with_capacity(4);
    for (idx, title, subtitle, sample_track) in cards {
        let play_badge = container(widgets::icon(IconKind::Play, 11.0, theme::TEXT_PRIMARY))
            .width(Length::Fixed(30.0))
            .height(Length::Fixed(30.0))
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .style(|_| container::Style {
                background: Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.16))),
                border: Border {
                    color: Color::from_rgba(1.0, 1.0, 1.0, 0.24),
                    width: 1.0,
                    radius: 999.0.into(),
                },
                ..Default::default()
            });

        let card_thumb = widgets::track_cover(
            sample_track.map(|t| t.id).unwrap_or((idx as u64 + 1) * 17),
            sample_track.and_then(|t| app.artwork_cache.get(&t.id)),
            Length::Fixed(46.0),
            Length::Fixed(46.0),
            10.0,
        );

        let fg = column![
            row![card_thumb, horizontal_space()].align_y(Alignment::Center),
            vertical_space(),
            row![
                column![
                    text(title).size(14).color(theme::TEXT_PRIMARY),
                    text(subtitle).size(11).color(theme::TEXT_SECONDARY),
                ]
                .spacing(2)
                .width(Length::Fill),
                play_badge,
            ]
            .spacing(8)
            .align_y(Alignment::End),
        ]
        .spacing(8)
        .padding(12)
        .width(Length::Fill)
        .height(Length::Fill);

        card_els.push(
            button(fg)
                .on_press(Message::PlayMixCard(idx))
                .width(Length::FillPortion(1))
                .height(Length::Fixed(130.0))
                .padding(0)
                .style(theme::mix_card_button(idx))
                .into(),
        );
    }

    // Responsive: 2x2 grid on narrow/tiled windows so titles never squish vertically!
    let [c0, c1, c2, c3]: [Element<'_, Message>; 4] = match card_els.try_into() {
        Ok(arr) => arr,
        Err(_) => return column![header].spacing(10).width(Length::Fill).into(),
    };
    let grid: Element<'_, Message> = if app.window_width < 1040.0 {
        column![
            row![c0, c1].spacing(10).width(Length::Fill),
            row![c2, c3].spacing(10).width(Length::Fill),
        ]
        .spacing(10)
        .width(Length::Fill)
        .into()
    } else {
        row![c0, c1, c2, c3].spacing(12).width(Length::Fill).into()
    };

    column![header, grid].spacing(10).width(Length::Fill).into()
}

pub(super) fn build_home_feed_section(app: &ScPulseUi) -> Element<'_, Message> {
    let header = row![
        text("Лента").size(17).color(theme::TEXT_PRIMARY),
        horizontal_space(),
        button(text("Смотреть все").size(12))
            .on_press(Message::SelectTab(if !app.stream_feed.is_empty() {
                ActiveTab::Stream
            } else {
                ActiveTab::Likes
            }))
            .padding([5, 10])
            .style(theme::ghost_icon_button(false)),
    ]
    .align_y(Alignment::Center);

    let feed_tracks = app.home_feed_tracks();
    if feed_tracks.is_empty() {
        let empty = container(
            row![
                column![
                    text("Лента пока пуста").size(14).color(theme::TEXT_PRIMARY),
                    text("Войдите в аккаунт SoundCloud или нажмите «Синхронизировать», чтобы загрузить треки с визуализацией волн.")
                        .size(12)
                        .color(theme::TEXT_MUTED),
                ]
                .spacing(4)
                .width(Length::Fill),
                button(text("Войти").size(12))
                    .on_press(Message::LoginWithWebView)
                    .padding([8, 16])
                    .style(theme::hero_cta_button),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        )
        .padding(16)
        .width(Length::Fill)
        .style(theme::card_box);

        return column![header, empty]
            .spacing(10)
            .width(Length::Fill)
            .into();
    }

    let current_id = app.snapshot.current_track.as_ref().map(|t| t.id);
    let mut list = column![].spacing(4).width(Length::Fill);

    for (idx, track) in feed_tracks.iter().take(5).enumerate() {
        let is_current = current_id == Some(track.id);
        list = list.push(build_waveform_track_row(
            app,
            track,
            is_current,
            Message::PlayFeedTrack(idx),
        ));
    }

    column![header, list].spacing(8).width(Length::Fill).into()
}

pub(super) fn build_releases_section(app: &ScPulseUi) -> Element<'_, Message> {
    let releases = app.home_release_tracks();
    if releases.is_empty() {
        return column![].into();
    }

    let header = row![
        text("Новые релизы").size(17).color(theme::TEXT_PRIMARY),
        horizontal_space(),
        button(widgets::icon(
            IconKind::ChevronRight,
            14.0,
            theme::TEXT_MUTED
        ))
        .on_press(Message::SelectTab(ActiveTab::Likes))
        .padding(4)
        .style(theme::ghost_icon_button(false)),
    ]
    .align_y(Alignment::Center);

    let mut tiles = row![].spacing(12).width(Length::Fill);
    let shown = releases.len().min(5);
    for (idx, track) in releases.iter().take(shown).enumerate() {
        let art = container(widgets::track_cover(
            track.id,
            app.artwork_cache.get(&track.id),
            Length::Fixed(108.0),
            Length::Fixed(108.0),
            12.0,
        ))
        .width(Length::Fill)
        .padding(Padding {
            top: 8.0,
            right: 0.0,
            bottom: 0.0,
            left: 0.0,
        })
        .align_x(Alignment::Center);

        let card_body = column![
            art,
            column![
                text(truncate_str(&track.title, 18))
                    .size(12)
                    .color(theme::TEXT_PRIMARY),
                text(truncate_str(&track.artist, 18))
                    .size(11)
                    .color(theme::TEXT_MUTED),
            ]
            .spacing(2)
            .padding([6, 8]),
        ]
        .width(Length::Fill);

        tiles = tiles.push(
            button(card_body)
                .on_press(Message::PlayReleaseTrack(idx))
                .width(Length::FillPortion(1))
                .padding(0)
                .style(theme::card_interactive_button),
        );
    }
    for _ in shown..5 {
        tiles = tiles.push(horizontal_space().width(Length::FillPortion(1)));
    }

    column![header, tiles]
        .spacing(10)
        .width(Length::Fill)
        .into()
}

// ── Signature Waveform Track Row ─────────────────────────────────────────────
