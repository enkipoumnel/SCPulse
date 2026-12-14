use super::{
    build_artist_view, build_artists_view, build_equalizer_view, build_for_you_hub_view,
    build_home_view, build_lyrics_body, build_playlists_view, build_queue_list,
    build_settings_view, build_track_list_view, tip,
};
use crate::theme;
use crate::widgets::{self, IconKind};
use crate::{search_input_id, ActiveTab, Message, ScPulseUi};
use iced::widget::{button, column, container, horizontal_space, row, text, text_input};
use iced::{Alignment, Element, Length};

pub(super) fn build_center_area(app: &ScPulseUi) -> Element<'_, Message> {
    let top_bar = build_top_bar(app);

    let mut content = column![top_bar]
        .spacing(14)
        .width(Length::Fill)
        .height(Length::Fill);

    if let Some(banner) = &app.status_banner {
        let top_banner_row = row![
            text(banner)
                .size(12)
                .color(theme::ACCENT_SOFT)
                .width(Length::Fill),
            button(widgets::icon(IconKind::Close, 12.0, theme::TEXT_SECONDARY))
                .on_press(Message::DismissBanner)
                .padding(4)
                .style(theme::ghost_icon_button(false)),
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .width(Length::Fill);

        let mut actions_row = row![].spacing(8).align_y(Alignment::Center);
        let mut has_actions = false;

        if app.pending_captcha.is_some() {
            has_actions = true;
            actions_row = actions_row.push(
                button(
                    text("Пройти CAPTCHA")
                        .size(12)
                        .wrapping(text::Wrapping::None),
                )
                .on_press(Message::SolvePendingCaptcha)
                .padding([5, 12])
                .style(theme::primary_button),
            );
        }

        match app.banner_action {
            crate::BannerAction::Relogin => {
                has_actions = true;
                actions_row = actions_row.push(
                    button(
                        text("Войти снова")
                            .size(12)
                            .wrapping(text::Wrapping::None),
                    )
                    .on_press(Message::LoginWithWebView)
                    .padding([5, 12])
                    .style(theme::hero_cta_button),
                );
            }
            crate::BannerAction::OpenInBrowser if app.snapshot.current_track.is_some() => {
                has_actions = true;
                actions_row = actions_row.push(
                    button(
                        row![
                            widgets::icon(IconKind::ExternalLink, 12.0, theme::TEXT_ON_ACCENT),
                            text("Открыть на SoundCloud")
                                .size(12)
                                .wrapping(text::Wrapping::None),
                        ]
                        .spacing(5)
                        .align_y(Alignment::Center),
                    )
                    .on_press(Message::OpenCurrentInBrowser)
                    .padding([5, 12])
                    .style(theme::hero_cta_button),
                );
            }
            _ => {}
        }

        let banner_body: Element<'_, Message> = if has_actions {
            column![top_banner_row, actions_row]
                .spacing(8)
                .width(Length::Fill)
                .into()
        } else {
            top_banner_row.into()
        };

        content = content.push(
            container(banner_body)
                .padding([8, 12])
                .width(Length::Fill)
                .style(theme::banner_box),
        );
    }

    let body: Element<'_, Message> = match app.active_tab {
        ActiveTab::Home => build_home_view(app),
        ActiveTab::ForYou => build_for_you_hub_view(app),
        ActiveTab::Likes => build_track_list_view(
            app,
            "Избранное",
            &app.liked_tracks,
            true,
            app.likes_filter.as_str(),
        ),
        ActiveTab::Stream => build_track_list_view(app, "Лента", &app.stream_feed, false, ""),
        ActiveTab::Search => build_track_list_view(
            app,
            &if app.last_search_query.is_empty() {
                "Поиск".to_string()
            } else if app.search_from_for_you {
                format!("Подборка: {}", app.last_search_query)
            } else {
                format!("Поиск: {}", app.last_search_query)
            },
            &app.search_results,
            false,
            "",
        ),
        ActiveTab::History => {
            build_track_list_view(app, "История прослушиваний", &app.history_tracks, false, "")
        }
        ActiveTab::Playlists => build_playlists_view(app),
        ActiveTab::PlaylistDetail(idx) => {
            if let Some(pl) = app.playlists.get(idx) {
                build_track_list_view(app, &pl.title, &pl.tracks, false, "")
            } else {
                text("Плейлист не найден")
                    .size(15)
                    .color(theme::TEXT_MUTED)
                    .into()
            }
        }
        ActiveTab::Queue => container(
            column![
                row![
                    text(format!("Очередь ({})", app.active_queue.len()))
                        .size(20)
                        .color(theme::TEXT_PRIMARY),
                    horizontal_space(),
                    button(text("Live Lyrics").size(12))
                        .on_press(Message::SelectTab(ActiveTab::Lyrics))
                        .padding([6, 12])
                        .style(theme::pill_subtle_button),
                ]
                .align_y(Alignment::Center),
                build_queue_list(app),
            ]
            .spacing(12)
            .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .into(),
        ActiveTab::Lyrics => container(
            column![
                row![
                    text("Live Lyrics").size(20).color(theme::TEXT_PRIMARY),
                    container(text("LIVE").size(10))
                        .padding([3, 8])
                        .style(theme::status_pill_accent),
                    horizontal_space(),
                    button(text(format!("Очередь ({})", app.active_queue.len())).size(12))
                        .on_press(Message::SelectTab(ActiveTab::Queue))
                        .padding([6, 12])
                        .style(theme::pill_subtle_button),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                container(build_lyrics_body(app, true))
                    .padding(18)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .style(theme::card_box),
            ]
            .spacing(12)
            .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .into(),
        ActiveTab::Artist => build_artist_view(app),
        ActiveTab::Artists => build_artists_view(app),
        ActiveTab::Equalizer => build_equalizer_view(app),
        ActiveTab::Settings => build_settings_view(app),
    };

    content = content.push(body);

    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding([14, 18])
        .into()
}

pub(super) fn build_top_bar(app: &ScPulseUi) -> Element<'_, Message> {
    let mut search_inner = row![
        widgets::icon(IconKind::Search, 15.0, theme::TEXT_MUTED),
        text_input(
            "Поиск треков, артистов или URL SoundCloud... (Ctrl+F)",
            &app.search_query,
        )
        .id(search_input_id())
        .on_input(Message::SearchQueryChanged)
        .on_submit(Message::SubmitSearch)
        .padding([6, 4])
        .size(13)
        .width(Length::Fill)
        .style(theme::search_input),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .padding([2, 12]);

    if !app.search_query.is_empty() {
        search_inner = search_inner.push(
            button(widgets::icon(IconKind::Close, 12.0, theme::TEXT_MUTED))
                .on_press(Message::ClearSearch)
                .padding(4)
                .style(theme::ghost_icon_button(false)),
        );
    }

    let search_box = container(search_inner)
        .width(Length::FillPortion(4))
        .style(theme::search_shell);

    let queue_active = if app.window_width < 1120.0 {
        app.active_tab == ActiveTab::Queue
    } else {
        app.show_right_panel
    };

    let queue_toggle = tip(
        button(widgets::icon(
            IconKind::Queue,
            14.0,
            if queue_active {
                theme::ACCENT_BRIGHT
            } else {
                theme::TEXT_MUTED
            },
        ))
        .on_press(Message::ToggleRightPanel)
        .padding(6)
        .style(theme::ghost_icon_button(queue_active)),
        "Очередь и панель справа",
    );

    let fullscreen_btn = tip(
        button(widgets::icon(IconKind::Expand, 14.0, theme::TEXT_MUTED))
            .on_press(Message::ToggleFullscreenPlayer)
            .padding(6)
            .style(theme::ghost_icon_button(false)),
        "Трек во весь экран",
    );

    let game_mode_btn = tip(
        button(
            container(widgets::icon(
                IconKind::GameMode,
                16.0,
                theme::TEXT_SECONDARY,
            ))
            .width(Length::Fixed(32.0))
            .height(Length::Fixed(32.0))
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
        )
        .on_press(Message::EnterGameMode)
        .padding(0)
        .style(theme::pill_subtle_button),
        "Game Mode — скрыть в трей (0% GPU)",
    );

    let account_btn: Element<'_, Message> = if let Some(user) = &app.username {
        let avatar_el: Element<'_, Message> = if let Some(handle) = app.user_avatar.as_ref() {
            widgets::track_cover(
                999,
                Some(handle),
                Length::Fixed(32.0),
                Length::Fixed(32.0),
                16.0,
            )
        } else {
            let initial = user
                .chars()
                .next()
                .map(|c| c.to_uppercase().to_string())
                .unwrap_or_else(|| "U".to_string());
            container(text(initial).size(13).color(theme::TEXT_ON_ACCENT))
                .width(Length::Fixed(32.0))
                .height(Length::Fixed(32.0))
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .style(theme::track_cover_box(999, 16.0))
                .into()
        };
        tip(
            button(avatar_el)
                .on_press(Message::SelectTab(ActiveTab::Settings))
                .padding(0)
                .style(theme::ghost_icon_button(false)),
            "Настройки аккаунта SoundCloud",
        )
    } else {
        button(text("Войти").size(12).wrapping(text::Wrapping::None))
            .on_press(Message::LoginWithWebView)
            .padding([7, 14])
            .style(theme::hero_cta_button)
            .into()
    };

    row![
        search_box,
        horizontal_space(),
        queue_toggle,
        fullscreen_btn,
        game_mode_btn,
        account_btn,
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

// ── Home Dashboard View (Hero + Для вас + Лента + Новые релизы) ──────────────
