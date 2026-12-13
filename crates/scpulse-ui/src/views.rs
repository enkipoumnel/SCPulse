use crate::media::LyricsState;
use crate::theme;
use crate::widgets::{self, IconKind};
use crate::{search_input_id, ActiveTab, Message, RightPanelMode, ScPulseUi};
use iced::widget::{
    button, column, container, horizontal_space, row, scrollable, slider, stack, text, text_input,
    toggler, tooltip, vertical_space,
};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding};
use scpulse_core::{format_duration_ms, OsdCorner, PlaybackStatus, RepeatMode, Track};

pub(crate) const PAGE_SIZE: usize = 25;

fn tip<'a>(content: impl Into<Element<'a, Message>>, label: &'a str) -> Element<'a, Message> {
    tooltip(
        content,
        container(text(label).size(11).color(theme::TEXT_PRIMARY))
            .padding([5, 9])
            .style(theme::tooltip_box),
        tooltip::Position::Top,
    )
    .gap(6)
    .into()
}

pub fn build_main_view(app: &ScPulseUi) -> Element<'_, Message> {
    let player_bar = build_player_bar(app);
    let show_right = app.show_right_panel && app.window_width >= 1120.0;

    let workspace: Element<'_, Message> = if app.fullscreen_player {
        build_fullscreen_player(app)
    } else {
        let sidebar = build_sidebar(app);
        let center = build_center_area(app);

        let main_shell = container(row![sidebar, center].height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(theme::main_shell_box);

        if show_right {
            let right_panel = build_right_panel(app);
            row![main_shell, right_panel]
                .spacing(10)
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        } else {
            main_shell.into()
        }
    };

    let root = column![workspace, player_bar]
        .spacing(10)
        .padding(10)
        .width(Length::Fill)
        .height(Length::Fill);

    container(root)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(theme::app_root)
        .into()
}

// ── Left Sidebar ─────────────────────────────────────────────────────────────

fn build_sidebar(app: &ScPulseUi) -> Element<'_, Message> {
    let is_playing = app.snapshot.status == PlaybackStatus::Playing;
    let sidebar_w = if app.window_width < 980.0 { 188.0 } else { 222.0 };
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

fn nav_item<'a>(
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
        content = content.push(
            text(count.to_string())
                .size(11)
                .color(if active {
                    theme::ACCENT_BRIGHT
                } else {
                    theme::TEXT_DIM
                }),
        );
    }

    button(content)
        .on_press(msg)
        .width(Length::Fill)
        .padding([7, 10])
        .style(theme::nav_button(active))
        .into()
}

// ── Center Area (Top Bar + Content) ──────────────────────────────────────────

fn build_center_area(app: &ScPulseUi) -> Element<'_, Message> {
    let top_bar = build_top_bar(app);

    let mut content = column![top_bar]
        .spacing(14)
        .width(Length::Fill)
        .height(Length::Fill);

    if let Some(banner) = &app.status_banner {
        let mut banner_row = row![
            text(banner).size(12).color(theme::ACCENT_SOFT),
            horizontal_space(),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        if app.pending_captcha.is_some() {
            banner_row = banner_row.push(
                button(text("Пройти CAPTCHA").size(12))
                    .on_press(Message::SolvePendingCaptcha)
                    .padding([5, 12])
                    .style(theme::primary_button),
            );
        }

        if banner.contains("401") || banner.contains("expired") {
            banner_row = banner_row.push(
                button(text("Войти снова").size(12))
                    .on_press(Message::LoginWithWebView)
                    .padding([5, 12])
                    .style(theme::hero_cta_button),
            );
        } else if (banner.contains("антибот") || banner.contains("CAPTCHA"))
            && app.snapshot.current_track.is_some()
        {
            banner_row = banner_row.push(
                button(
                    row![
                        widgets::icon(IconKind::ExternalLink, 12.0, theme::TEXT_ON_ACCENT),
                        text("Открыть на SoundCloud").size(12),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::OpenCurrentInBrowser)
                .padding([5, 12])
                .style(theme::hero_cta_button),
            );
        }

        banner_row = banner_row.push(
            button(widgets::icon(IconKind::Close, 12.0, theme::TEXT_SECONDARY))
                .on_press(Message::DismissBanner)
                .padding(4)
                .style(theme::ghost_icon_button(false)),
        );

        content = content.push(
            container(banner_row)
                .padding([8, 12])
                .width(Length::Fill)
                .style(theme::banner_box),
        );
    }

    let body: Element<'_, Message> = match app.active_tab {
        ActiveTab::Home => build_home_view(app),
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
        ActiveTab::Settings => build_settings_view(app),
    };

    content = content.push(body);

    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding([14, 18])
        .into()
}

fn build_top_bar(app: &ScPulseUi) -> Element<'_, Message> {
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

    let is_compact = app.window_width < 1040.0;
    let game_mode_btn: Element<'_, Message> = if is_compact {
        button(widgets::icon(IconKind::GameMode, 14.0, theme::TEXT_SECONDARY))
            .on_press(Message::EnterGameMode)
            .padding(6)
            .style(theme::ghost_icon_button(false))
            .into()
    } else {
        button(
            row![
                widgets::icon(IconKind::GameMode, 13.0, theme::TEXT_SECONDARY),
                text("Game Mode").size(12),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .on_press(Message::EnterGameMode)
        .padding([6, 12])
        .style(theme::pill_subtle_button)
        .into()
    };

    let account_btn: Element<'_, Message> = if let Some(user) = &app.username {
        let label = if is_compact {
            format!("@{}", truncate_str(user, 10))
        } else {
            format!("@{user}")
        };
        button(text(label).size(12).wrapping(text::Wrapping::None))
            .on_press(Message::SelectTab(ActiveTab::Settings))
            .padding([7, 12])
            .style(theme::pill_subtle_button)
            .into()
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

fn build_home_view(app: &ScPulseUi) -> Element<'_, Message> {
    let hero = build_hero_banner(app);
    let for_you = build_for_you_section(app);
    let feed = build_home_feed_section(app);
    let releases = build_releases_section(app);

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
    .height(Length::Fill)
    .style(theme::dark_scrollable)
    .into()
}

fn build_hero_banner(app: &ScPulseUi) -> Element<'_, Message> {
    let featured = app.home_featured_tracks();
    let count = featured.len().max(1);
    let active_idx = app.hero_index.min(count - 1);

    let featured_track = featured.get(active_idx).cloned();
    let (badge, title, subtitle, seed, is_liked, art_handle) =
        if let Some(ref track) = featured_track {
            (
                "Новый релиз",
                truncate_str(&track.title, 34),
                truncate_str(&track.artist, 36),
                track.id,
                track.liked,
                app.artwork_cache.get(&track.id),
            )
        } else {
            (
                "SCPulse • Zero-VRAM Audio",
                "Откройте свою музыку".to_string(),
                "Войдите в SoundCloud или найдите трек через поиск сверху".to_string(),
                0,
                false,
                None,
            )
        };

    let mut dots = row![].spacing(6).align_y(Alignment::Center);
    let dot_count = featured.len().clamp(1, 5);
    if dot_count > 1 {
        dots = dots.push(
            button(text("‹").size(14))
                .on_press(Message::HeroStep(-1))
                .padding([2, 6])
                .style(theme::ghost_icon_button(false)),
        );
    }
    for i in 0..dot_count {
        let is_active = i == active_idx;
        dots = dots.push(
            button(horizontal_space())
                .on_press(Message::SelectHero(i))
                .width(Length::Fixed(if is_active { 20.0 } else { 8.0 }))
                .height(Length::Fixed(8.0))
                .padding(0)
                .style(theme::carousel_dot(is_active)),
        );
    }
    if dot_count > 1 {
        dots = dots.push(
            button(text("›").size(14))
                .on_press(Message::HeroStep(1))
                .padding([2, 6])
                .style(theme::ghost_icon_button(false)),
        );
    }

    let cta_row = row![
        button(
            row![
                widgets::icon(IconKind::Play, 12.0, theme::TEXT_ON_ACCENT),
                text("Слушать").size(13),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .on_press(Message::PlayHero)
        .padding([8, 18])
        .style(theme::hero_cta_button),
        tip(
            button(widgets::icon(
                if is_liked {
                    IconKind::HeartFilled
                } else {
                    IconKind::Heart
                },
                14.0,
                if is_liked {
                    theme::ACCENT_BRIGHT
                } else {
                    theme::TEXT_PRIMARY
                },
            ))
            .on_press_maybe(featured_track.map(Message::ToggleLikeTrack))
            .padding(8)
            .style(theme::pill_subtle_button),
            if is_liked {
                "Убрать из избранного"
            } else {
                "Добавить в избранное"
            },
        ),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let left_col = column![
        text(badge).size(12).color(theme::ACCENT_BRIGHT),
        text(title).size(26).color(theme::TEXT_PRIMARY),
        text(subtitle).size(13).color(theme::TEXT_SECONDARY),
        vertical_space(),
        row![cta_row, horizontal_space(), dots].align_y(Alignment::End),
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
        let hero_art = widgets::track_cover(
            seed,
            art_handle,
            Length::Fixed(136.0),
            Length::Fixed(136.0),
            16.0,
        );
        row![left_col, hero_art]
            .spacing(20)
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

fn build_for_you_section(app: &ScPulseUi) -> Element<'_, Message> {
    let header = row![
        text("Для вас").size(17).color(theme::TEXT_PRIMARY),
        widgets::icon(IconKind::ChevronRight, 14.0, theme::TEXT_MUTED),
        horizontal_space(),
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
        ),
        (
            1u8,
            "Открытия",
            if app.stream_feed.is_empty() {
                "Новые артисты".to_string()
            } else {
                format!("{} в ленте", app.stream_feed.len())
            },
        ),
        (
            2u8,
            "Недавние",
            if app.history_tracks.is_empty() {
                "История треков".to_string()
            } else {
                format!("{} прослушано", app.history_tracks.len())
            },
        ),
        (
            3u8,
            "Плейлисты",
            if app.playlists.is_empty() {
                "Ваша коллекция".to_string()
            } else {
                format!("{} плейлистов", app.playlists.len())
            },
        ),
    ];

    let mut card_els: Vec<Element<'_, Message>> = Vec::with_capacity(4);
    for (idx, title, subtitle) in cards {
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

        let fg = column![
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
        .padding(12)
        .width(Length::Fill)
        .height(Length::Fill);

        card_els.push(
            button(fg)
                .on_press(Message::PlayMixCard(idx))
                .width(Length::FillPortion(1))
                .height(Length::Fixed(100.0))
                .padding(0)
                .style(theme::mix_card_button(idx))
                .into(),
        );
    }

    // Responsive: 2x2 grid on narrow/tiled windows so titles never squish vertically!
    let mut it = card_els.into_iter();
    let (c0, c1, c2, c3) = (
        it.next().unwrap(),
        it.next().unwrap(),
        it.next().unwrap(),
        it.next().unwrap(),
    );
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

fn build_home_feed_section(app: &ScPulseUi) -> Element<'_, Message> {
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

        return column![header, empty].spacing(10).width(Length::Fill).into();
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

fn build_releases_section(app: &ScPulseUi) -> Element<'_, Message> {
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
        let art = widgets::track_cover(
            track.id,
            app.artwork_cache.get(&track.id),
            Length::Fill,
            Length::Fixed(108.0),
            12.0,
        );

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

    column![header, tiles].spacing(10).width(Length::Fill).into()
}

// ── Signature Waveform Track Row ─────────────────────────────────────────────

fn build_waveform_track_row<'a>(
    app: &'a ScPulseUi,
    track: &'a Track,
    is_current: bool,
    on_play: Message,
) -> Element<'a, Message> {
    let is_playing_this = is_current && app.snapshot.status == PlaybackStatus::Playing;
    let progress = if is_current && track.duration_ms > 0 {
        let pos = app.seek_preview_ms.unwrap_or(app.display_position_ms);
        (pos as f32 / track.duration_ms as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };

    let cover = widgets::track_cover(
        track.id,
        app.artwork_cache.get(&track.id),
        Length::Fixed(42.0),
        Length::Fixed(42.0),
        9.0,
    );

    let play_btn = button(
        container(widgets::icon(
            if is_playing_this {
                IconKind::Pause
            } else {
                IconKind::Play
            },
            11.0,
            if is_current {
                theme::TEXT_ON_ACCENT
            } else {
                theme::TEXT_PRIMARY
            },
        ))
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center),
    )
    .on_press(if is_current {
        Message::TogglePlayPause
    } else {
        on_play.clone()
    })
    .width(Length::Fixed(30.0))
    .height(Length::Fixed(30.0))
    .padding(0)
    .style(theme::mini_play_circle(is_current));

    let is_narrow = app.window_width < 840.0;
    let meta = column![
        text(truncate_str(&track.title, if is_narrow { 32 } else { 26 }))
            .size(13)
            .color(if is_current {
                theme::ACCENT_BRIGHT
            } else {
                theme::TEXT_PRIMARY
            }),
        text(truncate_str(&track.artist, if is_narrow { 28 } else { 24 }))
            .size(11)
            .color(theme::TEXT_MUTED),
    ]
    .spacing(2)
    .width(if is_narrow {
        Length::Fill
    } else {
        Length::Fixed(158.0)
    });

    let duration = text(track.duration_formatted())
        .size(11)
        .wrapping(text::Wrapping::None)
        .width(Length::Fixed(42.0))
        .color(theme::TEXT_MUTED);

    let heart_btn = tip(
        button(widgets::icon(
            if track.liked {
                IconKind::HeartFilled
            } else {
                IconKind::Heart
            },
            14.0,
            if track.liked {
                theme::ACCENT
            } else {
                theme::TEXT_MUTED
            },
        ))
        .on_press(Message::ToggleLikeTrack(track.clone()))
        .padding(6)
        .style(theme::ghost_icon_button(track.liked)),
        if track.liked {
            "Убрать из избранного"
        } else {
            "Добавить в избранное"
        },
    );

    let row_inner = if is_narrow {
        row![cover, play_btn, meta, duration, heart_btn]
            .spacing(10)
            .align_y(Alignment::Center)
    } else {
        let real_wf = app.waveform_cache.get(&track.id).map(|v| v.as_slice());
        let bars = if app.window_width < 1040.0 { 44 } else { 64 };
        let wave = widgets::waveform(
            track.id,
            real_wf,
            progress,
            is_current,
            is_playing_this,
            app.anim_phase,
            bars,
            30.0,
        );
        row![cover, play_btn, meta, wave, duration, heart_btn]
            .spacing(12)
            .align_y(Alignment::Center)
    };

    button(row_inner)
        .on_press(on_play)
        .width(Length::Fill)
        .padding([6, 10])
        .style(theme::track_row_button(is_current))
        .into()
}

// ── Track List View (Likes, Stream, Search, History, Playlist Detail) ────────

fn build_track_list_view<'a>(
    app: &'a ScPulseUi,
    heading: &str,
    source_tracks: &'a [Track],
    show_filter: bool,
    filter_query: &str,
) -> Element<'a, Message> {
    let filter_trimmed = filter_query.trim();
    let filtered: Vec<(usize, &'a Track)> = if filter_trimmed.is_empty() {
        source_tracks.iter().enumerate().collect()
    } else {
        let filter_lower = filter_trimmed.to_ascii_lowercase();
        source_tracks
            .iter()
            .enumerate()
            .filter(|(_, t)| {
                t.title.to_ascii_lowercase().contains(&filter_lower)
                    || t.artist.to_ascii_lowercase().contains(&filter_lower)
            })
            .collect()
    };

    let total_items = filtered.len();
    let total_pages = (total_items + PAGE_SIZE - 1).max(1) / PAGE_SIZE;
    let page = app.list_page.min(total_pages.saturating_sub(1));
    let start = page * PAGE_SIZE;
    let end = (start + PAGE_SIZE).min(total_items);

    let mut header_row = row![
        text(heading.to_string()).size(20).color(theme::TEXT_PRIMARY),
        container(text(format!("{total_items}")).size(11))
            .padding([3, 8])
            .style(theme::status_pill_accent),
        horizontal_space(),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    if total_items > 0 {
        header_row = header_row
            .push(
                button(
                    row![
                        widgets::icon(IconKind::Play, 11.0, theme::TEXT_ON_ACCENT),
                        text("Слушать").size(12),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::PlayActiveListFrom(0))
                .padding([7, 14])
                .style(theme::hero_cta_button),
            )
            .push(
                button(
                    row![
                        widgets::icon(IconKind::Shuffle, 13.0, theme::TEXT_SECONDARY),
                        text("Микс").size(12),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::ShufflePlayActiveList)
                .padding([7, 12])
                .style(theme::pill_subtle_button),
            );
    }

    if app.active_tab == ActiveTab::Likes || app.active_tab == ActiveTab::Stream {
        header_row = header_row.push(
            button(widgets::icon(IconKind::Sync, 14.0, theme::TEXT_SECONDARY))
                .on_press(Message::SyncAccount)
                .padding(7)
                .style(theme::pill_subtle_button),
        );
    }

    let mut col = column![header_row].spacing(12).height(Length::Fill);

    if show_filter {
        let mut filter_row = row![
            text_input("Фильтр по названию или артисту...", &app.likes_filter)
                .on_input(Message::LikesFilterChanged)
                .padding([8, 12])
                .size(13)
                .width(Length::Fill)
                .style(theme::dark_input),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        if !app.likes_filter.is_empty() {
            filter_row = filter_row.push(
                button(widgets::icon(IconKind::Close, 13.0, theme::TEXT_MUTED))
                    .on_press(Message::ClearLikesFilter)
                    .padding(7)
                    .style(theme::subtle_button),
            );
        }
        col = col.push(filter_row);
    }

    if app.active_tab == ActiveTab::Search && app.is_searching {
        col = col.push(
            container(
                column![
                    text(format!("Ищем «{}» на SoundCloud…", app.last_search_query))
                        .size(15)
                        .color(theme::ACCENT_BRIGHT),
                    text("Загружаем треки, обложки и аудиоволны")
                        .size(12)
                        .color(theme::TEXT_MUTED),
                ]
                .spacing(6)
                .align_x(Alignment::Center),
            )
            .padding([36, 24])
            .width(Length::Fill)
            .align_x(Alignment::Center)
            .style(theme::card_box),
        );
        return col.into();
    }

    if total_items == 0 {
        let (icon_kind, empty_title, hint, cta_label, cta_msg) = match app.active_tab {
            ActiveTab::Likes if app.username.is_none() => (
                IconKind::Heart,
                "Войдите, чтобы увидеть Избранное",
                "Авторизуйтесь в SoundCloud — ваши лайки и плейлисты синхронизируются автоматически.",
                "Войти в SoundCloud",
                Message::LoginWithWebView,
            ),
            ActiveTab::Likes => (
                IconKind::Heart,
                "В Избранном пока пусто",
                "Нажмите «Синхронизировать», чтобы подтянуть лайки с аккаунта SoundCloud, или ставьте ♥ любимым трекам.",
                "Синхронизировать",
                Message::SyncAccount,
            ),
            ActiveTab::Stream => (
                IconKind::Stream,
                "Лента пока пуста",
                "Синхронизируйте аккаунт, чтобы загрузить свежие треки от артистов, на которых вы подписаны.",
                "Синхронизировать",
                Message::SyncAccount,
            ),
            ActiveTab::Search => (
                IconKind::Search,
                "Начните поиск по SoundCloud",
                "Введите название трека, имя артиста или вставьте прямую ссылку https://soundcloud.com/...",
                "На главную",
                Message::SelectTab(ActiveTab::Home),
            ),
            _ => (
                IconKind::History,
                "Здесь пока нет треков",
                "Запустите любой трек из поиска или ленты — он появится здесь автоматически.",
                "На главную",
                Message::SelectTab(ActiveTab::Home),
            ),
        };

        let icon_badge = container(widgets::icon(icon_kind, 26.0, theme::ACCENT_BRIGHT))
            .width(Length::Fixed(56.0))
            .height(Length::Fixed(56.0))
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .style(theme::status_pill_accent);

        let empty_card = container(
            column![
                icon_badge,
                text(empty_title).size(16).color(theme::TEXT_PRIMARY),
                text(hint).size(12).color(theme::TEXT_MUTED),
                button(text(cta_label).size(12))
                    .on_press(cta_msg)
                    .padding([8, 18])
                    .style(theme::hero_cta_button),
            ]
            .spacing(10)
            .align_x(Alignment::Center),
        )
        .padding([36, 24])
        .width(Length::Fill)
        .align_x(Alignment::Center)
        .style(theme::card_box);

        col = col.push(empty_card);
        return col.into();
    }

    let current_track_id = app.snapshot.current_track.as_ref().map(|t| t.id);
    let mut rows = column![].spacing(4).width(Length::Fill);

    for (orig_idx, track) in &filtered[start..end] {
        let is_current = current_track_id == Some(track.id);
        rows = rows.push(build_waveform_track_row(
            app,
            track,
            is_current,
            Message::PlayActiveListFrom(*orig_idx),
        ));
    }

    col = col.push(
        scrollable(rows)
            .height(Length::Fill)
            .style(theme::dark_scrollable),
    );

    if total_pages > 1 {
        let pager = row![
            button(text("← Назад").size(12))
                .on_press_maybe((page > 0).then_some(Message::SetPage(page.saturating_sub(1))))
                .padding([6, 12])
                .style(theme::pill_subtle_button),
            text(format!("Страница {} из {}", page + 1, total_pages))
                .size(12)
                .color(theme::TEXT_MUTED),
            button(text("Далее →").size(12))
                .on_press_maybe((page + 1 < total_pages).then_some(Message::SetPage(page + 1)))
                .padding([6, 12])
                .style(theme::pill_subtle_button),
        ]
        .spacing(12)
        .align_y(Alignment::Center);
        col = col.push(pager);
    }

    col.into()
}

// ── Playlists View ───────────────────────────────────────────────────────────

fn build_playlists_view(app: &ScPulseUi) -> Element<'_, Message> {
    let header = row![
        text("Плейлисты").size(20).color(theme::TEXT_PRIMARY),
        container(text(format!("{}", app.playlists.len())).size(11))
            .padding([3, 8])
            .style(theme::status_pill_accent),
        horizontal_space(),
        button(
            row![
                widgets::icon(IconKind::Sync, 13.0, theme::TEXT_SECONDARY),
                text("Синхронизировать").size(12),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .on_press(Message::SyncAccount)
        .padding([7, 12])
        .style(theme::pill_subtle_button),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let mut list = column![].spacing(8).width(Length::Fill);
    if app.playlists.is_empty() {
        list = list.push(
            container(
                text("Нет синхронизированных плейлистов. Войдите в SoundCloud и нажмите «Синхронизировать».")
                    .size(13)
                    .color(theme::TEXT_MUTED),
            )
            .padding(22)
            .width(Length::Fill)
            .style(theme::card_box),
        );
    } else {
        for (idx, pl) in app.playlists.iter().enumerate() {
            let cover = widgets::track_cover(
                pl.id,
                pl.tracks.first().and_then(|t| app.artwork_cache.get(&t.id)),
                Length::Fixed(46.0),
                Length::Fixed(46.0),
                10.0,
            );
            let item = row![
                cover,
                column![
                    text(&pl.title).size(14).color(theme::TEXT_PRIMARY),
                    text(format!("{} • {} треков", pl.author, pl.track_count))
                        .size(12)
                        .color(theme::TEXT_MUTED),
                ]
                .spacing(3)
                .width(Length::Fill),
                button(text("Открыть").size(12))
                    .on_press(Message::SelectTab(ActiveTab::PlaylistDetail(idx)))
                    .padding([6, 14])
                    .style(theme::pill_subtle_button),
            ]
            .align_y(Alignment::Center)
            .spacing(12);

            list = list.push(
                container(item)
                    .padding([10, 14])
                    .width(Length::Fill)
                    .style(theme::card_box),
            );
        }
    }

    column![
        header,
        scrollable(list)
            .height(Length::Fill)
            .style(theme::dark_scrollable)
    ]
    .spacing(12)
    .height(Length::Fill)
    .into()
}

// ── Right Contextual Panel (Now Playing + Очередь / Live Lyrics + Статус) ────

fn build_right_panel(app: &ScPulseUi) -> Element<'_, Message> {
    let now_playing_card = build_now_playing_card(app);
    let middle_card = build_queue_or_lyrics_card(app);
    let sources_card = build_sources_card(app);

    column![now_playing_card, middle_card, sources_card]
        .spacing(10)
        .width(Length::Fixed(304.0))
        .height(Length::Fill)
        .into()
}

fn build_now_playing_card(app: &ScPulseUi) -> Element<'_, Message> {
    let (title, artist, duration_ms, seed, art_handle, real_wf) = match &app.snapshot.current_track
    {
        Some(t) => (
            truncate_str(&t.title, 26),
            truncate_str(&t.artist, 26),
            t.duration_ms,
            t.id,
            app.artwork_cache.get(&t.id),
            app.waveform_cache.get(&t.id).map(|v| v.as_slice()),
        ),
        None => (
            "Ничего не играет".to_string(),
            "Выберите трек из ленты".to_string(),
            0,
            101,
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

    let mut top_row = row![
        text("Сейчас играет").size(11).color(theme::TEXT_MUTED),
        horizontal_space(),
    ]
    .spacing(4)
    .align_y(Alignment::Center);

    if app.snapshot.current_track.is_some() {
        top_row = top_row.push(tip(
            button(widgets::icon(
                IconKind::ExternalLink,
                13.0,
                theme::TEXT_SECONDARY,
            ))
            .on_press(Message::OpenCurrentInBrowser)
            .padding(4)
            .style(theme::ghost_icon_button(false)),
            "Открыть на SoundCloud",
        ));
    }

    top_row = top_row.push(tip(
        button(widgets::icon(IconKind::Expand, 13.0, theme::TEXT_SECONDARY))
            .on_press(Message::ToggleFullscreenPlayer)
            .padding(4)
            .style(theme::ghost_icon_button(false)),
        "Трек во весь экран",
    ));

    let cover = widgets::track_cover(
        seed,
        art_handle,
        Length::Fixed(116.0),
        Length::Fixed(116.0),
        16.0,
    );

    let wave_visual = widgets::waveform(
        seed,
        real_wf,
        progress,
        app.snapshot.current_track.is_some(),
        is_playing,
        app.anim_phase,
        42,
        26.0,
    );
    let interactive_wave: Element<'_, Message> = if duration_ms > 0 {
        let scrub = slider(
            0.0..=(duration_ms as f32),
            active_pos_ms as f32,
            Message::SeekDragging,
        )
        .on_release(Message::SeekCommit)
        .step(1000.0_f32)
        .width(Length::Fill)
        .height(26.0)
        .style(theme::transparent_seek_slider);
        stack![wave_visual, scrub].width(Length::Fill).into()
    } else {
        wave_visual
    };

    let wave_row = row![
        text(format_duration_ms(active_pos_ms))
            .size(10)
            .wrapping(text::Wrapping::None)
            .color(theme::TEXT_MUTED),
        interactive_wave,
        text(format_duration_ms(duration_ms))
            .size(10)
            .wrapping(text::Wrapping::None)
            .color(theme::TEXT_MUTED),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    let card_fg = column![
        top_row,
        cover,
        column![
            text(title).size(15).color(theme::TEXT_PRIMARY),
            text(artist).size(12).color(theme::TEXT_MUTED),
        ]
        .spacing(2)
        .align_x(Alignment::Center),
        wave_row,
    ]
    .spacing(10)
    .align_x(Alignment::Center)
    .padding(14)
    .width(Length::Fill);

    container(card_fg)
        .width(Length::Fill)
        .style(theme::panel_card)
        .into()
}

fn build_queue_or_lyrics_card(app: &ScPulseUi) -> Element<'_, Message> {
    let queue_active = app.right_panel_mode == RightPanelMode::Queue;
    let lyrics_active = app.right_panel_mode == RightPanelMode::Lyrics;

    let mut tab_bar = row![
        button(text(format!("Очередь ({})", app.active_queue.len())).size(12))
            .on_press(Message::SetRightPanelMode(RightPanelMode::Queue))
            .padding([5, 10])
            .style(theme::nav_button(queue_active)),
        button(text("Live Lyrics").size(12))
            .on_press(Message::SetRightPanelMode(RightPanelMode::Lyrics))
            .padding([5, 10])
            .style(theme::nav_button(lyrics_active)),
        horizontal_space(),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    if lyrics_active {
        tab_bar = tab_bar.push(
            container(text("LIVE").size(9))
                .padding([3, 7])
                .style(theme::status_pill_accent),
        );
    }

    let body: Element<'_, Message> = match app.right_panel_mode {
        RightPanelMode::Queue => build_queue_list(app),
        RightPanelMode::Lyrics => build_lyrics_body(app, false),
    };

    container(column![tab_bar, body].spacing(10).height(Length::Fill))
        .padding(14)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(theme::panel_card)
        .into()
}

fn build_queue_list(app: &ScPulseUi) -> Element<'_, Message> {
    let mut list = column![].spacing(4).width(Length::Fill);
    let current_id = app.snapshot.current_track.as_ref().map(|t| t.id);

    if app.active_queue.is_empty() {
        list = list.push(
            text("Очередь пуста. Запустите любой трек.")
                .size(12)
                .color(theme::TEXT_MUTED),
        );
    } else {
        let start_idx = app
            .snapshot
            .queue_index
            .min(app.active_queue.len().saturating_sub(1));
        for (offset, track) in app.active_queue[start_idx..].iter().take(15).enumerate() {
            let actual_idx = start_idx + offset;
            let is_current = current_id == Some(track.id);
            let cover = widgets::track_cover(
                track.id,
                app.artwork_cache.get(&track.id),
                Length::Fixed(32.0),
                Length::Fixed(32.0),
                7.0,
            );

            let row_item = row![
                cover,
                column![
                    text(truncate_str(&track.title, 21))
                        .size(12)
                        .color(if is_current {
                            theme::ACCENT_BRIGHT
                        } else {
                            theme::TEXT_PRIMARY
                        }),
                    text(truncate_str(&track.artist, 21))
                        .size(10)
                        .color(theme::TEXT_MUTED),
                ]
                .spacing(1)
                .width(Length::Fill),
                text(track.duration_formatted())
                    .size(10)
                    .color(theme::TEXT_DIM),
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            list = list.push(
                button(row_item)
                    .on_press(Message::PlayQueueAt(actual_idx))
                    .width(Length::Fill)
                    .padding([5, 6])
                    .style(theme::queue_row_button(is_current)),
            );
        }
    }

    scrollable(list)
        .height(Length::Fill)
        .style(theme::dark_scrollable)
        .into()
}

fn build_lyrics_body(app: &ScPulseUi, large: bool) -> Element<'_, Message> {
    let active_size = if large { 20.0 } else { 14.0 };
    let normal_size = if large { 15.0 } else { 12.0 };
    let pos_ms = app.seek_preview_ms.unwrap_or(app.display_position_ms);

    match &app.lyrics_state {
        LyricsState::Idle => container(
            text("Запустите трек, чтобы увидеть Live Lyrics.")
                .size(normal_size)
                .color(theme::TEXT_MUTED),
        )
        .padding([12, 4])
        .into(),
        LyricsState::Loading => container(
            text("Ищем текст песни...")
                .size(normal_size)
                .color(theme::ACCENT_BRIGHT),
        )
        .padding([12, 4])
        .into(),
        LyricsState::NotFound => container(
            text("Текст для этого трека не найден в LRCLIB.")
                .size(normal_size)
                .color(theme::TEXT_MUTED),
        )
        .padding([12, 4])
        .into(),
        LyricsState::Plain(lines) => {
            let mut col = column![].spacing(8).width(Length::Fill);
            for line in lines {
                col = col.push(text(line).size(normal_size).color(theme::TEXT_SECONDARY));
            }
            scrollable(col)
                .height(Length::Fill)
                .style(theme::dark_scrollable)
                .into()
        }
        LyricsState::Synced(lines) => {
            let active_idx = lines
                .iter()
                .rposition(|l| l.time_ms <= pos_ms + 300)
                .unwrap_or(0);

            // Show a focused rolling window around the active lyric line (matches the reference!)
            let window_before = if large { 4 } else { 3 };
            let window_after = if large { 6 } else { 5 };
            let start = active_idx.saturating_sub(window_before);
            let end = (active_idx + window_after + 1).min(lines.len());

            let mut col = column![].spacing(if large { 12 } else { 8 }).width(Length::Fill);
            for (idx, line) in lines.iter().enumerate().take(end).skip(start) {
                let is_active = idx == active_idx;
                let line_color = if is_active {
                    theme::ACCENT_BRIGHT
                } else if idx < active_idx {
                    theme::TEXT_DIM
                } else {
                    theme::TEXT_MUTED
                };

                let item: Element<'_, Message> = if is_active {
                    row![
                        container(horizontal_space())
                            .width(Length::Fixed(3.0))
                            .height(Length::Fixed(if large { 24.0 } else { 18.0 }))
                            .style(|_| container::Style {
                                background: Some(Background::Color(theme::ACCENT)),
                                border: Border {
                                    radius: 999.0.into(),
                                    ..Default::default()
                                },
                                ..Default::default()
                            }),
                        text(&line.text).size(active_size).color(line_color),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center)
                    .into()
                } else {
                    text(&line.text).size(normal_size).color(line_color).into()
                };

                col = col.push(
                    button(item)
                        .on_press(Message::SeekToMs(line.time_ms))
                        .width(Length::Fill)
                        .padding([3, 4])
                        .style(|_, status| button::Style {
                            background: if matches!(status, button::Status::Hovered) {
                                Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.04)))
                            } else {
                                None
                            },
                            border: Border {
                                radius: 8.0.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        }),
                );
            }

            scrollable(col)
                .height(Length::Fill)
                .style(theme::dark_scrollable)
                .into()
        }
    }
}

fn build_sources_card(app: &ScPulseUi) -> Element<'_, Message> {
    let sc_badge = if app.username.is_some() {
        container(text("Подключено").size(10))
            .padding([3, 8])
            .style(theme::status_pill_connected)
    } else {
        container(text("Не подключен").size(10))
            .padding([3, 8])
            .style(theme::status_pill_muted)
    };

    let cache_mb = (app.cache_size_bytes as f64) / (1024.0 * 1024.0);
    let cache_badge = container(text(format!("{cache_mb:.1} МБ")).size(10))
        .padding([3, 8])
        .style(if app.config.offline_cache_enabled {
            theme::status_pill_accent
        } else {
            theme::status_pill_muted
        });

    let rpc_badge = container(
        text(if app.config.discord_rpc_enabled {
            "Активен"
        } else {
            "Выкл"
        })
        .size(10),
    )
    .padding([3, 8])
    .style(if app.config.discord_rpc_enabled {
        theme::status_pill_connected
    } else {
        theme::status_pill_muted
    });

    container(
        column![
            row![
                text("Статус").size(13).color(theme::TEXT_PRIMARY),
                horizontal_space(),
                button(widgets::icon(IconKind::Settings, 14.0, theme::TEXT_MUTED))
                    .on_press(Message::SelectTab(ActiveTab::Settings))
                    .padding(4)
                    .style(theme::ghost_icon_button(false)),
            ]
            .align_y(Alignment::Center),
            row![
                text("SoundCloud").size(12).color(theme::TEXT_SECONDARY),
                horizontal_space(),
                sc_badge,
            ]
            .align_y(Alignment::Center),
            row![
                text("Zero-Ping Кэш").size(12).color(theme::TEXT_SECONDARY),
                horizontal_space(),
                cache_badge,
            ]
            .align_y(Alignment::Center),
            row![
                text("Discord RPC").size(12).color(theme::TEXT_SECONDARY),
                horizontal_space(),
                rpc_badge,
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(8),
    )
    .padding(14)
    .width(Length::Fill)
    .style(theme::panel_card)
    .into()
}

// ── Fullscreen Track View («Трек во весь экран» + Live Lyrics) ───────────────

fn build_fullscreen_player(app: &ScPulseUi) -> Element<'_, Message> {
    let (title, artist, duration_ms, seed, liked, art_handle, real_wf) =
        match &app.snapshot.current_track {
            Some(t) => (
                t.title.clone(),
                t.artist.clone(),
                t.duration_ms,
                t.id,
                t.liked,
                app.artwork_cache.get(&t.id),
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
            .style(theme::status_pill_accent),
    ]
    .align_y(Alignment::Center);

    let cover = widgets::track_cover(
        seed,
        art_handle,
        Length::Fixed(220.0),
        Length::Fixed(220.0),
        22.0,
    );

    let full_wave_visual = widgets::waveform(
        seed,
        real_wf,
        progress,
        app.snapshot.current_track.is_some(),
        is_playing,
        app.anim_phase,
        64,
        48.0,
    );
    let full_wave: Element<'_, Message> = if duration_ms > 0 {
        let scrub = slider(
            0.0..=(duration_ms as f32),
            active_pos_ms as f32,
            Message::SeekDragging,
        )
        .on_release(Message::SeekCommit)
        .step(1000.0_f32)
        .width(Length::Fill)
        .height(48.0)
        .style(theme::transparent_seek_slider);
        stack![full_wave_visual, scrub].width(Length::Fill).into()
    } else {
        full_wave_visual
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
                theme::ACCENT_BRIGHT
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
        .style(theme::play_circle_button),
        button(widgets::icon(IconKind::Next, 17.0, theme::TEXT_PRIMARY))
            .on_press(Message::Next)
            .padding(8)
            .style(theme::ghost_icon_button(false)),
        button(widgets::icon(
            IconKind::Repeat,
            15.0,
            if app.snapshot.repeat != RepeatMode::Off {
                theme::ACCENT_BRIGHT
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
                theme::ACCENT_BRIGHT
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

    let left_player = column![
        vertical_space(),
        cover,
        column![
            text(title).size(24).color(theme::TEXT_PRIMARY),
            text(artist).size(14).color(theme::TEXT_SECONDARY),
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
                text("Live Lyrics").size(14).color(theme::ACCENT_BRIGHT),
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
    .style(theme::panel_card);

    let body = row![left_player, right_lyrics]
        .spacing(24)
        .width(Length::Fill)
        .height(Length::Fill);

    let fg = column![top_row, body]
        .spacing(18)
        .padding(24)
        .width(Length::Fill)
        .height(Length::Fill);

    container(fg)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(theme::hero_gradient_box(seed))
        .into()
}

// ── Settings View ────────────────────────────────────────────────────────────

fn build_settings_view(app: &ScPulseUi) -> Element<'_, Message> {
    let account_status = match &app.username {
        Some(u) => format!("Подключен как @{u}"),
        None => "Аккаунт не подключен".to_string(),
    };

    let account_card = container(
        column![
            row![
                text("Аккаунт SoundCloud").size(16).color(theme::TEXT_PRIMARY),
                horizontal_space(),
                container(text(account_status).size(11))
                    .padding([4, 10])
                    .style(if app.username.is_some() {
                        theme::status_pill_connected
                    } else {
                        theme::status_pill_muted
                    }),
            ]
            .align_y(Alignment::Center),
            row![
                button(text("Войти через браузер").size(13))
                    .on_press(Message::LoginWithWebView)
                    .padding([8, 16])
                    .style(theme::hero_cta_button),
                button(text(if app.is_syncing {
                    "Синхронизация…"
                } else {
                    "Синхронизировать"
                })
                .size(13))
                .on_press_maybe((!app.is_syncing).then_some(Message::SyncAccount))
                .padding([8, 14])
                .style(theme::pill_subtle_button),
                button(text(if app.confirm_logout {
                    "Подтвердить выход?"
                } else {
                    "Выйти"
                })
                .size(13))
                .on_press(Message::Logout)
                .padding([8, 14])
                .style(if app.confirm_logout {
                    theme::danger_button
                } else {
                    theme::pill_subtle_button
                }),
            ]
            .spacing(8),
            row![
                text_input("Или вставьте oauth_token вручную...", &app.manual_token_input)
                    .on_input(Message::ManualTokenChanged)
                    .padding([8, 12])
                    .size(13)
                    .style(theme::dark_input),
                button(text("Сохранить токен").size(13))
                    .on_press(Message::SubmitManualToken)
                    .padding([8, 14])
                    .style(theme::subtle_button),
            ]
            .spacing(8),
        ]
        .spacing(12),
    )
    .padding(16)
    .width(Length::Fill)
    .style(theme::card_box);

    let proxy_dirty = app.proxy_input.trim() != app.config.proxy_url.as_deref().unwrap_or("");
    let mut proxy_header = row![
        text("Сетевой прокси (игры идут напрямую)").size(16),
        horizontal_space(),
    ]
    .align_y(Alignment::Center);
    if proxy_dirty {
        proxy_header = proxy_header.push(
            container(text("Не сохранено").size(10))
                .padding([3, 8])
                .style(theme::status_pill_accent),
        );
    }

    let proxy_card = container(
        column![
            proxy_header,
            text("Оставьте пустым для системного прокси или укажите адрес, например http://127.0.0.1:7897.")
                .size(12)
                .color(theme::TEXT_MUTED),
            row![
                text_input("http://127.0.0.1:7897 или пусто", &app.proxy_input)
                    .on_input(Message::ProxyInputChanged)
                    .padding([8, 12])
                    .size(13)
                    .style(theme::dark_input),
                button(text("Сохранить").size(13))
                    .on_press(Message::SaveProxy)
                    .padding([8, 16])
                    .style(theme::primary_button),
            ]
            .spacing(8),
        ]
        .spacing(10),
    )
    .padding(16)
    .width(Length::Fill)
    .style(theme::card_box);

    let corner_row = row![
        text("Угол OSD:").size(13).color(theme::TEXT_MUTED),
        corner_btn("Сверху справа", OsdCorner::TopRight, app.config.osd_corner),
        corner_btn("Снизу справа", OsdCorner::BottomRight, app.config.osd_corner),
        corner_btn("Сверху слева", OsdCorner::TopLeft, app.config.osd_corner),
        corner_btn("Снизу слева", OsdCorner::BottomLeft, app.config.osd_corner),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let gaming_card = container(
        column![
            text("Игровые интеграции и горячие клавиши").size(16),
            toggler(app.config.autoplay_station)
                .label("Автоплей радио SoundCloud (Track Station) после окончания очереди")
                .on_toggle(Message::ToggleAutoplay)
                .style(theme::accent_toggler),
            toggler(app.config.osd_enabled)
                .label("Игровой OSD-оверлей (0% GPU, прозрачен для кликов, не забирает фокус)")
                .on_toggle(Message::ToggleOsd)
                .style(theme::accent_toggler),
            corner_row,
            toggler(app.config.discord_rpc_enabled)
                .label("Discord Rich Presence (Linux + Windows, требуется перезапуск)")
                .on_toggle(Message::ToggleDiscordRpc)
                .style(theme::accent_toggler),
            toggler(app.config.autostart_minimized)
                .label("Автозапуск с системой в фоновом режиме (Game Mode)")
                .on_toggle(Message::ToggleAutostart)
                .style(theme::accent_toggler),
            text("Внутри окна: Ctrl+F (Поиск) • Ctrl+Space (Пауза) • Ctrl+←/→ (Перемотка ±5с) • Esc (Свернуть)")
                .size(12)
                .color(theme::TEXT_SECONDARY),
            text("Глобальные хоткеи (Windows): Ctrl+Alt+Space (Пауза) • Ctrl+Alt+←/→ (Треки) • Ctrl+Alt+↑/↓ (Громкость) • Ctrl+Alt+L (Лайк)")
                .size(12)
                .color(theme::TEXT_MUTED),
        ]
        .spacing(10),
    )
    .padding(16)
    .width(Length::Fill)
    .style(theme::card_box);

    let cache_mb = (app.cache_size_bytes as f64) / (1024.0 * 1024.0);
    let cache_card = container(
        column![
            text("Zero-Ping офлайн-кэш аудио").size(16),
            toggler(app.config.offline_cache_enabled)
                .label("Кэшировать прослушанные треки на диск (0 нагрузки на сеть и пинг в матчах)")
                .on_toggle(Message::ToggleOfflineCache)
                .style(theme::accent_toggler),
            row![
                text(format!(
                    "Занято на диске: {cache_mb:.1} МБ / {} МБ (автоочистка LRU)",
                    app.config.offline_cache_max_mb
                ))
                .size(13)
                .color(theme::TEXT_MUTED),
                horizontal_space(),
                button(text(if app.confirm_clear_cache {
                    "Точно очистить?"
                } else {
                    "Очистить кэш"
                })
                .size(12))
                .on_press(Message::ClearAudioCache)
                .padding([7, 14])
                .style(if app.confirm_clear_cache {
                    theme::danger_button
                } else {
                    theme::pill_subtle_button
                }),
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(10),
    )
    .padding(16)
    .width(Length::Fill)
    .style(theme::card_box);

    let mut device_list = column![
        button(text("Системное устройство по умолчанию").size(13))
            .on_press(Message::SelectOutputDevice(None))
            .padding([7, 12])
            .width(Length::Fill)
            .style(if app.config.output_device.is_none() {
                theme::primary_button
            } else {
                theme::subtle_button
            })
    ]
    .spacing(6);

    for dev in &app.output_devices {
        let is_selected = app.config.output_device.as_deref() == Some(dev.as_str());
        device_list = device_list.push(
            button(text(dev).size(13))
                .on_press(Message::SelectOutputDevice(Some(dev.clone())))
                .padding([7, 12])
                .width(Length::Fill)
                .style(if is_selected {
                    theme::primary_button
                } else {
                    theme::subtle_button
                }),
        );
    }

    let audio_device_card = container(
        column![
            text("Устройство вывода звука").size(16),
            text("Направляйте музыку в наушники, колонки или виртуальный кабель для OBS/Discord.")
                .size(12)
                .color(theme::TEXT_MUTED),
            device_list,
        ]
        .spacing(10),
    )
    .padding(16)
    .width(Length::Fill)
    .style(theme::card_box);

    scrollable(
        column![
            text("Настройки").size(20).color(theme::TEXT_PRIMARY),
            account_card,
            audio_device_card,
            cache_card,
            proxy_card,
            gaming_card,
        ]
        .spacing(12)
        .padding(Padding {
            top: 0.0,
            right: 6.0,
            bottom: 12.0,
            left: 0.0,
        }),
    )
    .height(Length::Fill)
    .style(theme::dark_scrollable)
    .into()
}

fn corner_btn<'a>(label: &'a str, target: OsdCorner, current: OsdCorner) -> Element<'a, Message> {
    button(text(label).size(12))
        .on_press(Message::SetOsdCorner(target))
        .padding([5, 10])
        .style(if target == current {
            theme::primary_button
        } else {
            theme::subtle_button
        })
        .into()
}

// ── Bottom Floating-Style Player Bar ─────────────────────────────────────────

fn build_player_bar(app: &ScPulseUi) -> Element<'_, Message> {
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
    let left_info = row![
        cover,
        column![
            text(truncate_str(&title, if is_compact_bar { 18 } else { 28 }))
                .size(13)
                .color(theme::TEXT_PRIMARY),
            text(truncate_str(&artist, if is_compact_bar { 16 } else { 26 }))
                .size(11)
                .color(theme::TEXT_MUTED),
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

fn truncate_str(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}
