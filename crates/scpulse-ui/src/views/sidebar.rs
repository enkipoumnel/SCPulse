use super::truncate_str;
use crate::theme;
use crate::widgets::{self, IconKind};
use crate::{ActiveTab, Message, ScPulseUi};
use iced::widget::{button, column, container, horizontal_space, row, scrollable, text};
use iced::{Alignment, Background, Border, Element, Length, Padding};
use scpulse_core::PlaybackStatus;

pub(super) fn build_sidebar(app: &ScPulseUi) -> Element<'_, Message> {
    let is_playing = app.snapshot.status == PlaybackStatus::Playing;
    let sidebar_w = if app.window_width < 980.0 {
        188.0
    } else {
        222.0
    };
    let brand = row![
        widgets::brand_logo(is_playing, app.anim_phase),
        text("SCPulse").size(19).color(theme::TEXT_PRIMARY),
    ]
    .spacing(10)
    .align_y(Alignment::Center)
    .padding(Padding {
        top: 6.0,
        right: 8.0,
        bottom: 14.0,
        left: 8.0,
    });

    let mut nav = column![
        nav_item(
            IconKind::Home,
            "Главная".to_string(),
            None,
            app.active_tab == ActiveTab::Home,
            Message::SelectTab(ActiveTab::Home),
        ),
        nav_item(
            IconKind::Stream,
            "Лента".to_string(),
            (!app.stream_feed.is_empty()).then_some(app.stream_feed.len()),
            app.active_tab == ActiveTab::Stream,
            Message::SelectTab(ActiveTab::Stream),
        ),
        nav_item(
            IconKind::Heart,
            "Избранное".to_string(),
            (!app.liked_tracks.is_empty()).then_some(app.liked_tracks.len()),
            app.active_tab == ActiveTab::Likes,
            Message::SelectTab(ActiveTab::Likes),
        ),
        nav_item(
            IconKind::HeartFilled,
            "Артисты".to_string(),
            (!app.favorite_artists.is_empty()).then_some(app.favorite_artists.len()),
            app.active_tab == ActiveTab::Artists || app.active_tab == ActiveTab::Artist,
            Message::SelectTab(ActiveTab::Artists),
        ),
        nav_item(
            IconKind::Playlists,
            "Плейлисты".to_string(),
            (!app.playlists.is_empty()).then_some(app.playlists.len()),
            app.active_tab == ActiveTab::Playlists,
            Message::SelectTab(ActiveTab::Playlists),
        ),
        nav_item(
            IconKind::History,
            "История".to_string(),
            (!app.history_tracks.is_empty()).then_some(app.history_tracks.len()),
            app.active_tab == ActiveTab::History,
            Message::SelectTab(ActiveTab::History),
        ),
        nav_item(
            IconKind::Search,
            "Поиск".to_string(),
            (!app.search_results.is_empty()).then_some(app.search_results.len()),
            app.active_tab == ActiveTab::Search,
            Message::SelectTab(ActiveTab::Search),
        ),
    ]
    .spacing(4)
    .width(Length::Fill);

    nav = nav.push(
        container(horizontal_space())
            .height(Length::Fixed(1.0))
            .width(Length::Fill)
            .style(theme::divider_line),
    );

    let cache_mb = (app.cache_size_bytes as f64) / (1024.0 * 1024.0);
    nav = nav
        .push(
            container(text("Моя медиатека").size(12).color(theme::TEXT_MUTED)).padding(Padding {
                top: 10.0,
                right: 8.0,
                bottom: 4.0,
                left: 8.0,
            }),
        )
        .push(nav_item(
            IconKind::Sliders,
            if app.config.equalizer.enabled {
                format!("Эквалайзер ({})", app.config.equalizer.preset)
            } else {
                "Эквалайзер".to_string()
            },
            None,
            app.active_tab == ActiveTab::Equalizer,
            Message::SelectTab(ActiveTab::Equalizer),
        ))
        .push(nav_item(
            IconKind::Cache,
            format!("Офлайн-кэш ({cache_mb:.0} МБ)"),
            None,
            false,
            Message::SelectTab(ActiveTab::Settings),
        ))
        .push(nav_item(
            IconKind::Settings,
            "Настройки".to_string(),
            None,
            app.active_tab == ActiveTab::Settings,
            Message::SelectTab(ActiveTab::Settings),
        ));

    if !app.playlists.is_empty() {
        nav = nav.push(
            container(text("Ваши плейлисты").size(11).color(theme::TEXT_DIM)).padding(Padding {
                top: 10.0,
                right: 8.0,
                bottom: 4.0,
                left: 8.0,
            }),
        );
        for (idx, pl) in app.playlists.iter().take(6).enumerate() {
            let active = app.active_tab == ActiveTab::PlaylistDetail(idx);
            nav = nav.push(nav_item(
                IconKind::Playlists,
                truncate_str(&pl.title, 18),
                None,
                active,
                Message::SelectTab(ActiveTab::PlaylistDetail(idx)),
            ));
        }
    }

    let nav_scroll = scrollable(nav)
        .direction(theme::slim_v_direction())
        .height(Length::Fill)
        .style(theme::dark_scrollable);

    let (status_color, status_text, action_label, action_msg) = match &app.username {
        Some(user) => (
            theme::STATUS_GREEN,
            format!("@{user}"),
            if app.is_syncing {
                "Синхронизация…"
            } else {
                "Синхронизировать"
            },
            Message::SyncAccount,
        ),
        None => (
            theme::STATUS_AMBER,
            "SoundCloud не подключен".to_string(),
            "Войти в SoundCloud",
            Message::LoginWithWebView,
        ),
    };

    let source_card = container(
        column![
            row![
                container(horizontal_space())
                    .width(Length::Fixed(7.0))
                    .height(Length::Fixed(7.0))
                    .style(move |_| container::Style {
                        background: Some(Background::Color(status_color)),
                        border: Border {
                            radius: 999.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }),
                column![
                    text("Источники").size(12).color(theme::TEXT_PRIMARY),
                    text(truncate_str(&status_text, 22))
                        .size(11)
                        .color(theme::TEXT_MUTED),
                ]
                .spacing(1),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            button(
                row![
                    widgets::icon(
                        if app.username.is_some() {
                            IconKind::Sync
                        } else {
                            IconKind::Plus
                        },
                        13.0,
                        theme::TEXT_SECONDARY,
                    ),
                    text(action_label).size(12),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .on_press(action_msg)
            .width(Length::Fill)
            .padding([8, 10])
            .style(theme::pill_subtle_button),
        ]
        .spacing(10),
    )
    .padding(10)
    .width(Length::Fill)
    .style(theme::card_box);

    let sidebar_col = column![brand, nav_scroll, source_card]
        .spacing(8)
        .height(Length::Fill);

    container(sidebar_col)
        .width(Length::Fixed(sidebar_w))
        .height(Length::Fill)
        .padding(12)
        .style(theme::sidebar_box)
        .into()
}

pub(super) fn nav_item<'a>(
    icon_kind: IconKind,
    label: String,
    badge_count: Option<usize>,
    active: bool,
    msg: Message,
) -> Element<'a, Message> {
    let icon_color = if active {
        theme::ACCENT_BRIGHT
    } else {
        theme::TEXT_MUTED
    };

    let mut content = row![
        widgets::icon(icon_kind, 15.0, icon_color),
        text(label).size(13),
        horizontal_space(),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    if let Some(count) = badge_count {
        content = content.push(text(count.to_string()).size(11).color(if active {
            theme::ACCENT_BRIGHT
        } else {
            theme::TEXT_DIM
        }));
    }

    button(content)
        .on_press(msg)
        .width(Length::Fill)
        .padding([7, 10])
        .style(theme::nav_button(active))
        .into()
}

// ── Center Area (Top Bar + Content) ──────────────────────────────────────────
