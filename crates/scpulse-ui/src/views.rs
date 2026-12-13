use crate::theme;
use crate::widgets::{self, ArtStyle, IconKind};
use crate::{ActiveTab, Message, ScPulseUi};
use iced::widget::{
    button, column, container, horizontal_space, row, scrollable, slider, stack, text, text_input,
    toggler, vertical_space,
};
use iced::{Alignment, Color, Element, Length, Padding};
use scpulse_core::{format_duration_ms, OsdCorner, PlaybackStatus, RepeatMode, Track};

const PAGE_SIZE: usize = 50;

pub fn build_main_view(app: &ScPulseUi) -> Element<'_, Message> {
    let player_bar = build_player_bar(app);

    let workspace: Element<'_, Message> = if app.fullscreen_player {
        build_fullscreen_player(app)
    } else {
        let sidebar = build_sidebar(app);
        let center = build_center_area(app);

        let main_shell = container(row![sidebar, center].height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(theme::main_shell_box);

        if app.show_right_panel {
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
    let brand = row![
        widgets::icon(IconKind::BrandWave, 24.0, theme::ACCENT),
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

    // Bottom Sources / SoundCloud Account Card
    let (status_color, status_text, action_label, action_msg) = match &app.username {
        Some(user) => (
            theme::STATUS_GREEN,
            format!("@{user}"),
            "Синхронизировать",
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
                        background: Some(iced::Background::Color(status_color)),
                        border: iced::Border {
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
        .width(Length::Fixed(222.0))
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
        widgets::icon(icon_kind, 16.0, icon_color),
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
        .padding([8, 10])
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

        banner_row = banner_row.push(
            button(widgets::icon(IconKind::Close, 13.0, theme::TEXT_SECONDARY))
                .on_press(Message::DismissBanner)
                .padding(5)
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
    let search_box = container(
        row![
            widgets::icon(IconKind::Search, 15.0, theme::TEXT_MUTED),
            text_input(
                "Поиск треков, артистов или URL SoundCloud...",
                &app.search_query,
            )
            .on_input(Message::SearchQueryChanged)
            .on_submit(Message::SubmitSearch)
            .padding([6, 4])
            .size(13)
            .width(Length::Fill)
            .style(theme::search_input),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .padding([2, 12]),
    )
    .width(Length::FillPortion(4))
    .style(theme::search_shell);

    let queue_toggle = button(widgets::icon(
        IconKind::Queue,
        15.0,
        if app.show_right_panel {
            theme::ACCENT_BRIGHT
        } else {
            theme::TEXT_MUTED
        },
    ))
    .on_press(Message::ToggleRightPanel)
    .padding(8)
    .style(theme::ghost_icon_button(app.show_right_panel));

    let fullscreen_btn = button(widgets::icon(IconKind::Expand, 15.0, theme::TEXT_MUTED))
        .on_press(Message::ToggleFullscreenPlayer)
        .padding(8)
        .style(theme::ghost_icon_button(false));

    let game_mode_btn = button(
        row![
            widgets::icon(IconKind::GameMode, 15.0, theme::TEXT_SECONDARY),
            text("Game Mode").size(12),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .on_press(Message::EnterGameMode)
    .padding([7, 12])
    .style(theme::pill_subtle_button);

    let account_btn: Element<'_, Message> = if let Some(user) = &app.username {
        button(text(format!("@{user}")).size(12))
            .on_press(Message::SelectTab(ActiveTab::Settings))
            .padding([7, 12])
            .style(theme::pill_subtle_button)
            .into()
    } else {
        button(text("Войти").size(12))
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

    let (badge, title, subtitle, seed, is_liked) = if let Some(track) = featured.get(active_idx) {
        (
            "Новый релиз",
            truncate_str(&track.title, 34),
            truncate_str(&track.artist, 36),
            track.id,
            track.liked,
        )
    } else {
        (
            "SCPulse • Zero-VRAM Audio",
            "Откройте свою музыку".to_string(),
            "Войдите в SoundCloud или найдите трек через поиск сверху".to_string(),
            42,
            false,
        )
    };

    let mut dots = row![].spacing(6).align_y(Alignment::Center);
    let dot_count = featured.len().clamp(1, 5);
    for i in 0..dot_count {
        let is_active = i == active_idx;
        dots = dots.push(
            button(horizontal_space())
                .on_press(Message::SelectHero(i))
                .width(Length::Fixed(if is_active { 18.0 } else { 6.0 }))
                .height(Length::Fixed(6.0))
                .padding(0)
                .style(theme::carousel_dot(is_active)),
        );
    }

    let cta_row = row![
        button(
            row![
                widgets::icon(IconKind::Play, 13.0, theme::TEXT_ON_ACCENT),
                text("Слушать").size(13),
            ]
            .spacing(7)
            .align_y(Alignment::Center),
        )
        .on_press(Message::PlayHero)
        .padding([9, 20])
        .style(theme::hero_cta_button),
        button(widgets::icon(
            if is_liked {
                IconKind::HeartFilled
            } else {
                IconKind::Heart
            },
            15.0,
            if is_liked {
                theme::ACCENT_BRIGHT
            } else {
                theme::TEXT_PRIMARY
            },
        ))
        .on_press(Message::ToggleLikeCurrent)
        .padding(9)
        .style(theme::pill_subtle_button),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let overlay = column![
        text(badge).size(12).color(theme::ACCENT_BRIGHT),
        text(title).size(26).color(theme::TEXT_PRIMARY),
        text(subtitle).size(14).color(theme::TEXT_MUTED),
        vertical_space(),
        row![cta_row, horizontal_space(), dots].align_y(Alignment::End),
    ]
    .spacing(5)
    .padding(22)
    .width(Length::Fill)
    .height(Length::Fill);

    let bg = widgets::artwork_backdrop(
        ArtStyle::HeroFluid(seed),
        Length::Fill,
        Length::Fill,
        16.0,
    );

    container(stack![bg, overlay])
        .width(Length::Fill)
        .height(Length::Fixed(186.0))
        .style(theme::hero_card_box)
        .into()
}

fn build_for_you_section(app: &ScPulseUi) -> Element<'_, Message> {
    let header = row![
        text("Для вас").size(17).color(theme::TEXT_PRIMARY),
        widgets::icon(IconKind::ChevronRight, 15.0, theme::TEXT_MUTED),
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

    let mut card_row = row![].spacing(12).width(Length::Fill);
    for (idx, title, subtitle) in cards {
        let bg = widgets::artwork_backdrop(
            ArtStyle::MixCard(idx),
            Length::Fill,
            Length::Fill,
            14.0,
        );

        let play_badge = container(widgets::icon(IconKind::Play, 12.0, theme::TEXT_PRIMARY))
            .width(Length::Fixed(30.0))
            .height(Length::Fixed(30.0))
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .style(|_| container::Style {
                background: Some(iced::Background::Color(Color::from_rgba(
                    1.0, 1.0, 1.0, 0.16,
                ))),
                border: iced::Border {
                    color: Color::from_rgba(1.0, 1.0, 1.0, 0.22),
                    width: 1.0,
                    radius: 999.0.into(),
                },
                ..Default::default()
            });

        let fg = container(
            column![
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
            .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .style(theme::mix_card_overlay);

        card_row = card_row.push(
            button(stack![bg, fg])
                .on_press(Message::PlayMixCard(idx))
                .width(Length::FillPortion(1))
                .height(Length::Fixed(108.0))
                .padding(0)
                .style(theme::card_interactive_button),
        );
    }

    column![header, card_row].spacing(10).width(Length::Fill).into()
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
            15.0,
            theme::TEXT_MUTED
        ))
        .on_press(Message::SelectTab(ActiveTab::Likes))
        .padding(4)
        .style(theme::ghost_icon_button(false)),
    ]
    .align_y(Alignment::Center);

    let mut tiles = row![].spacing(12).width(Length::Fill);
    for (idx, track) in releases.iter().take(5).enumerate() {
        let art = widgets::artwork_backdrop(
            ArtStyle::TrackCover(track.id),
            Length::Fill,
            Length::Fixed(104.0),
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

    let cover = widgets::artwork_backdrop(
        ArtStyle::TrackCover(track.id),
        Length::Fixed(40.0),
        Length::Fixed(40.0),
        9.0,
    );

    let play_btn = button(widgets::icon(
        if is_playing_this {
            IconKind::Pause
        } else {
            IconKind::Play
        },
        12.0,
        if is_current {
            theme::TEXT_ON_ACCENT
        } else {
            theme::TEXT_PRIMARY
        },
    ))
    .on_press(if is_current {
        Message::TogglePlayPause
    } else {
        on_play.clone()
    })
    .width(Length::Fixed(30.0))
    .height(Length::Fixed(30.0))
    .padding(8)
    .style(theme::mini_play_circle(is_current));

    let meta = column![
        text(truncate_str(&track.title, 26))
            .size(13)
            .color(if is_current {
                theme::ACCENT_BRIGHT
            } else {
                theme::TEXT_PRIMARY
            }),
        text(truncate_str(&track.artist, 24))
            .size(11)
            .color(theme::TEXT_MUTED),
    ]
    .spacing(2)
    .width(Length::Fixed(158.0));

    let wave = widgets::waveform(
        track.id,
        progress,
        is_current,
        56,
        30.0,
        is_current.then_some(track.duration_ms),
    );

    let duration = text(track.duration_formatted())
        .size(11)
        .width(Length::Fixed(42.0))
        .color(theme::TEXT_MUTED);

    let heart_icon = widgets::icon(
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
    );

    let row_inner = row![cover, play_btn, meta, wave, duration, heart_icon]
        .spacing(12)
        .align_y(Alignment::Center);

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
                        widgets::icon(IconKind::Play, 12.0, theme::TEXT_ON_ACCENT),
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
                .padding(8)
                .style(theme::pill_subtle_button),
        );
    }

    let mut col = column![header_row].spacing(12).height(Length::Fill);

    if show_filter {
        let filter_input = text_input(
            "Фильтр по названию или артисту...",
            &app.likes_filter,
        )
        .on_input(Message::LikesFilterChanged)
        .padding([8, 12])
        .size(13)
        .style(theme::dark_input);
        col = col.push(filter_input);
    }

    if total_items == 0 {
        let hint = if app.username.is_none() && app.active_tab == ActiveTab::Likes {
            "Войдите в аккаунт SoundCloud, чтобы синхронизировать избранные треки и плейлисты."
        } else {
            "Здесь пока нет треков. Попробуйте поиск сверху или нажмите «Синхронизировать»."
        };
        col = col.push(
            container(text(hint).size(13).color(theme::TEXT_MUTED))
                .padding(24)
                .width(Length::Fill)
                .style(theme::card_box),
        );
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
            let cover = widgets::artwork_backdrop(
                ArtStyle::TrackCover(pl.id),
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

// ── Right Contextual Panel (Now Playing + Очередь + Источники) ───────────────

fn build_right_panel(app: &ScPulseUi) -> Element<'_, Message> {
    let now_playing_card = build_now_playing_card(app);
    let queue_card = build_queue_card(app);
    let sources_card = build_sources_card(app);

    column![now_playing_card, queue_card, sources_card]
        .spacing(10)
        .width(Length::Fixed(300.0))
        .height(Length::Fill)
        .into()
}

fn build_now_playing_card(app: &ScPulseUi) -> Element<'_, Message> {
    let (title, artist, duration_ms, seed) = match &app.snapshot.current_track {
        Some(t) => (
            truncate_str(&t.title, 26),
            truncate_str(&t.artist, 26),
            t.duration_ms,
            t.id,
        ),
        None => (
            "Ничего не играет".to_string(),
            "Выберите трек из ленты".to_string(),
            0,
            101,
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
        text("Сейчас играет").size(11).color(theme::TEXT_MUTED),
        horizontal_space(),
        button(widgets::icon(IconKind::Expand, 14.0, theme::TEXT_SECONDARY))
            .on_press(Message::ToggleFullscreenPlayer)
            .padding(5)
            .style(theme::ghost_icon_button(false)),
    ]
    .align_y(Alignment::Center);

    let cover = container(widgets::artwork_backdrop(
        ArtStyle::TrackCover(seed),
        Length::Fixed(86.0),
        Length::Fixed(86.0),
        14.0,
    ))
    .style(|_| container::Style {
        border: iced::Border {
            color: theme::BORDER_CARD,
            width: 1.0,
            radius: 14.0.into(),
        },
        ..Default::default()
    });

    let wave_row = row![
        text(format_duration_ms(active_pos_ms))
            .size(10)
            .color(theme::TEXT_MUTED),
        widgets::waveform(
            seed,
            progress,
            app.snapshot.current_track.is_some(),
            32,
            24.0,
            (duration_ms > 0).then_some(duration_ms),
        ),
        text(format_duration_ms(duration_ms))
            .size(10)
            .color(theme::TEXT_MUTED),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    let controls = row![
        button(widgets::icon(
            IconKind::Shuffle,
            13.0,
            if app.snapshot.shuffle {
                theme::ACCENT
            } else {
                theme::TEXT_MUTED
            },
        ))
        .on_press(Message::ToggleShuffle)
        .padding(6)
        .style(theme::ghost_icon_button(app.snapshot.shuffle)),
        button(widgets::icon(IconKind::Prev, 14.0, theme::TEXT_PRIMARY))
            .on_press(Message::Previous)
            .padding(6)
            .style(theme::ghost_icon_button(false)),
        button(widgets::icon(
            if is_playing {
                IconKind::Pause
            } else {
                IconKind::Play
            },
            14.0,
            theme::TEXT_ON_ACCENT,
        ))
        .on_press(Message::TogglePlayPause)
        .width(Length::Fixed(36.0))
        .height(Length::Fixed(36.0))
        .padding(10)
        .style(theme::play_circle_button),
        button(widgets::icon(IconKind::Next, 14.0, theme::TEXT_PRIMARY))
            .on_press(Message::Next)
            .padding(6)
            .style(theme::ghost_icon_button(false)),
        button(widgets::icon(
            IconKind::Repeat,
            13.0,
            if app.snapshot.repeat != RepeatMode::Off {
                theme::ACCENT
            } else {
                theme::TEXT_MUTED
            },
        ))
        .on_press(Message::CycleRepeat)
        .padding(6)
        .style(theme::ghost_icon_button(
            app.snapshot.repeat != RepeatMode::Off,
        )),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let card_fg = column![
        top_row,
        cover,
        column![
            text(title).size(14).color(theme::TEXT_PRIMARY),
            text(artist).size(12).color(theme::TEXT_MUTED),
        ]
        .spacing(2)
        .align_x(Alignment::Center),
        wave_row,
        controls,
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

fn build_queue_card(app: &ScPulseUi) -> Element<'_, Message> {
    let header = row![
        text("Очередь").size(14).color(theme::TEXT_PRIMARY),
        text(format!("{}", app.active_queue.len()))
            .size(11)
            .color(theme::TEXT_MUTED),
        horizontal_space(),
        button(widgets::icon(
            IconKind::Shuffle,
            13.0,
            if app.snapshot.shuffle {
                theme::ACCENT
            } else {
                theme::TEXT_MUTED
            },
        ))
        .on_press(Message::ToggleShuffle)
        .padding(5)
        .style(theme::ghost_icon_button(app.snapshot.shuffle)),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    let mut list = column![].spacing(4).width(Length::Fill);
    let current_id = app.snapshot.current_track.as_ref().map(|t| t.id);

    if app.active_queue.is_empty() {
        list = list.push(
            text("Очередь пуста. Запустите любой трек.")
                .size(12)
                .color(theme::TEXT_MUTED),
        );
    } else {
        // Show current + next tracks cleanly
        let start_idx = app
            .snapshot
            .queue_index
            .min(app.active_queue.len().saturating_sub(1));
        for (offset, track) in app.active_queue[start_idx..].iter().take(12).enumerate() {
            let actual_idx = start_idx + offset;
            let is_current = current_id == Some(track.id);
            let cover = widgets::artwork_backdrop(
                ArtStyle::TrackCover(track.id),
                Length::Fixed(32.0),
                Length::Fixed(32.0),
                7.0,
            );

            let row_item = row![
                cover,
                column![
                    text(truncate_str(&track.title, 22))
                        .size(12)
                        .color(if is_current {
                            theme::ACCENT_BRIGHT
                        } else {
                            theme::TEXT_PRIMARY
                        }),
                    text(truncate_str(&track.artist, 22))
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

    container(
        column![
            header,
            scrollable(list)
                .height(Length::Fill)
                .style(theme::dark_scrollable)
        ]
        .spacing(10)
        .height(Length::Fill),
    )
    .padding(14)
    .width(Length::Fill)
    .height(Length::Fill)
    .style(theme::panel_card)
    .into()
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

    let osd_badge = container(
        text(if app.config.osd_enabled {
            "Активен"
        } else {
            "Выкл"
        })
        .size(10),
    )
    .padding([3, 8])
    .style(if app.config.osd_enabled {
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
                text("Игровой OSD").size(12).color(theme::TEXT_SECONDARY),
                horizontal_space(),
                osd_badge,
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

// ── Fullscreen Track View («Трек во весь экран») ─────────────────────────────

fn build_fullscreen_player(app: &ScPulseUi) -> Element<'_, Message> {
    let (title, artist, duration_ms, seed, liked) = match &app.snapshot.current_track {
        Some(t) => (
            t.title.clone(),
            t.artist.clone(),
            t.duration_ms,
            t.id,
            t.liked,
        ),
        None => (
            "Ничего не играет".to_string(),
            "Выберите трек из вашей медиатеки".to_string(),
            0,
            42,
            false,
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
                widgets::icon(IconKind::Collapse, 15.0, theme::TEXT_SECONDARY),
                text("Свернуть").size(12),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .on_press(Message::ToggleFullscreenPlayer)
        .padding([7, 12])
        .style(theme::pill_subtle_button),
        horizontal_space(),
        container(text("Трек во весь экран").size(11))
            .padding([5, 12])
            .style(theme::status_pill_accent),
    ]
    .align_y(Alignment::Center);

    let cover = container(widgets::artwork_backdrop(
        ArtStyle::TrackCover(seed),
        Length::Fixed(210.0),
        Length::Fixed(210.0),
        22.0,
    ))
    .style(|_| container::Style {
        border: iced::Border {
            color: theme::BORDER_CARD,
            width: 1.5,
            radius: 22.0.into(),
        },
        ..Default::default()
    });

    let wave_row = row![
        text(format_duration_ms(active_pos_ms))
            .size(12)
            .color(theme::TEXT_SECONDARY),
        widgets::waveform(
            seed,
            progress,
            app.snapshot.current_track.is_some(),
            84,
            56.0,
            (duration_ms > 0).then_some(duration_ms),
        ),
        text(format_duration_ms(duration_ms))
            .size(12)
            .color(theme::TEXT_SECONDARY),
    ]
    .spacing(14)
    .align_y(Alignment::Center)
    .width(Length::Fixed(640.0));

    let controls = row![
        button(widgets::icon(
            IconKind::Shuffle,
            16.0,
            if app.snapshot.shuffle {
                theme::ACCENT
            } else {
                theme::TEXT_MUTED
            },
        ))
        .on_press(Message::ToggleShuffle)
        .padding(10)
        .style(theme::ghost_icon_button(app.snapshot.shuffle)),
        button(widgets::icon(IconKind::Prev, 18.0, theme::TEXT_PRIMARY))
            .on_press(Message::Previous)
            .padding(10)
            .style(theme::ghost_icon_button(false)),
        button(widgets::icon(
            if is_playing {
                IconKind::Pause
            } else {
                IconKind::Play
            },
            18.0,
            theme::TEXT_ON_ACCENT,
        ))
        .on_press(Message::TogglePlayPause)
        .width(Length::Fixed(52.0))
        .height(Length::Fixed(52.0))
        .padding(16)
        .style(theme::play_circle_button),
        button(widgets::icon(IconKind::Next, 18.0, theme::TEXT_PRIMARY))
            .on_press(Message::Next)
            .padding(10)
            .style(theme::ghost_icon_button(false)),
        button(widgets::icon(
            IconKind::Repeat,
            16.0,
            if app.snapshot.repeat != RepeatMode::Off {
                theme::ACCENT
            } else {
                theme::TEXT_MUTED
            },
        ))
        .on_press(Message::CycleRepeat)
        .padding(10)
        .style(theme::ghost_icon_button(
            app.snapshot.repeat != RepeatMode::Off,
        )),
        button(widgets::icon(
            if liked {
                IconKind::HeartFilled
            } else {
                IconKind::Heart
            },
            16.0,
            if liked {
                theme::ACCENT
            } else {
                theme::TEXT_MUTED
            },
        ))
        .on_press(Message::ToggleLikeCurrent)
        .padding(10)
        .style(theme::ghost_icon_button(liked)),
    ]
    .spacing(14)
    .align_y(Alignment::Center);

    let fg = column![
        top_row,
        vertical_space(),
        cover,
        column![
            text(title).size(26).color(theme::TEXT_PRIMARY),
            text(artist).size(15).color(theme::TEXT_SECONDARY),
        ]
        .spacing(4)
        .align_x(Alignment::Center),
        wave_row,
        controls,
        vertical_space(),
    ]
    .spacing(18)
    .align_x(Alignment::Center)
    .padding(24)
    .width(Length::Fill)
    .height(Length::Fill);

    let bg = widgets::artwork_backdrop(
        ArtStyle::HeroFluid(seed),
        Length::Fill,
        Length::Fill,
        16.0,
    );

    container(stack![bg, fg])
        .width(Length::Fill)
        .height(Length::Fill)
        .style(theme::hero_card_box)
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
                button(text("Войти через временный браузер").size(13))
                    .on_press(Message::LoginWithWebView)
                    .padding([8, 16])
                    .style(theme::hero_cta_button),
                button(text("Синхронизировать").size(13))
                    .on_press(Message::SyncAccount)
                    .padding([8, 14])
                    .style(theme::pill_subtle_button),
                button(text("Выйти").size(13))
                    .on_press(Message::Logout)
                    .padding([8, 14])
                    .style(theme::pill_subtle_button),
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

    let proxy_card = container(
        column![
            text("Сетевой прокси (игры идут напрямую)").size(16),
            text("Оставьте пустым для системного прокси Windows или укажите адрес, например http://127.0.0.1:7897.")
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
                .label("Discord Rich Presence (требуется перезапуск)")
                .on_toggle(Message::ToggleDiscordRpc)
                .style(theme::accent_toggler),
            toggler(app.config.autostart_minimized)
                .label("Автозапуск с Windows свёрнутым в трей (Game Mode)")
                .on_toggle(Message::ToggleAutostart)
                .style(theme::accent_toggler),
            text("Горячие клавиши: Ctrl+Alt+Space (Пауза) • Ctrl+Alt+←/→ (Треки) • Ctrl+Alt+↑/↓ (Громкость) • Ctrl+Alt+L (Лайк)")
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
                button(text("Очистить кэш").size(12))
                    .on_press(Message::ClearAudioCache)
                    .padding([7, 14])
                    .style(theme::pill_subtle_button),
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
            text("Устройство вывода звука (WASAPI)").size(16),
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
    let (title, artist, duration_ms, liked, seed) = match &app.snapshot.current_track {
        Some(t) => (
            truncate_str(&t.title, 28),
            truncate_str(&t.artist, 26),
            t.duration_ms,
            t.liked,
            t.id,
        ),
        None => (
            "Ничего не играет".to_string(),
            "Выберите трек или Ctrl+Alt+Space".to_string(),
            0,
            false,
            7,
        ),
    };

    let cover = widgets::artwork_backdrop(
        ArtStyle::TrackCover(seed),
        Length::Fixed(44.0),
        Length::Fixed(44.0),
        10.0,
    );

    let left_info = row![
        cover,
        column![
            text(title).size(13).color(theme::TEXT_PRIMARY),
            text(artist).size(11).color(theme::TEXT_MUTED),
        ]
        .spacing(2)
        .width(Length::Fixed(180.0)),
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
        .padding(7)
        .style(theme::ghost_icon_button(liked)),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let is_playing = app.snapshot.status == PlaybackStatus::Playing;
    let controls_row = row![
        button(widgets::icon(
            IconKind::Shuffle,
            14.0,
            if app.snapshot.shuffle {
                theme::ACCENT
            } else {
                theme::TEXT_MUTED
            },
        ))
        .on_press(Message::ToggleShuffle)
        .padding(7)
        .style(theme::ghost_icon_button(app.snapshot.shuffle)),
        button(widgets::icon(IconKind::Prev, 15.0, theme::TEXT_PRIMARY))
            .on_press(Message::Previous)
            .padding(7)
            .style(theme::ghost_icon_button(false)),
        button(widgets::icon(
            if is_playing {
                IconKind::Pause
            } else {
                IconKind::Play
            },
            15.0,
            theme::TEXT_ON_ACCENT,
        ))
        .on_press(Message::TogglePlayPause)
        .width(Length::Fixed(38.0))
        .height(Length::Fixed(38.0))
        .padding(11)
        .style(theme::play_circle_button),
        button(widgets::icon(IconKind::Next, 15.0, theme::TEXT_PRIMARY))
            .on_press(Message::Next)
            .padding(7)
            .style(theme::ghost_icon_button(false)),
        button(widgets::icon(
            IconKind::Repeat,
            14.0,
            if app.snapshot.repeat != RepeatMode::Off {
                theme::ACCENT
            } else {
                theme::TEXT_MUTED
            },
        ))
        .on_press(Message::CycleRepeat)
        .padding(7)
        .style(theme::ghost_icon_button(
            app.snapshot.repeat != RepeatMode::Off,
        )),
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
    .color(theme::TEXT_MUTED);

    let center_block = row![controls_row, seek_slider, time_label]
        .spacing(14)
        .align_y(Alignment::Center)
        .width(Length::Fill);

    let right_controls = row![
        widgets::icon(IconKind::Volume, 15.0, theme::TEXT_MUTED),
        slider(0.0..=1.0, app.snapshot.volume, Message::VolumeChanged)
            .step(0.01_f32)
            .width(Length::Fixed(96.0))
            .style(theme::accent_slider),
        button(widgets::icon(
            IconKind::Queue,
            15.0,
            if app.show_right_panel {
                theme::ACCENT
            } else {
                theme::TEXT_MUTED
            },
        ))
        .on_press(Message::ToggleRightPanel)
        .padding(7)
        .style(theme::ghost_icon_button(app.show_right_panel)),
        button(widgets::icon(
            IconKind::Sliders,
            15.0,
            if app.active_tab == ActiveTab::Settings {
                theme::ACCENT
            } else {
                theme::TEXT_MUTED
            },
        ))
        .on_press(Message::SelectTab(ActiveTab::Settings))
        .padding(7)
        .style(theme::ghost_icon_button(
            app.active_tab == ActiveTab::Settings,
        )),
        button(widgets::icon(
            IconKind::Expand,
            15.0,
            if app.fullscreen_player {
                theme::ACCENT
            } else {
                theme::TEXT_MUTED
            },
        ))
        .on_press(Message::ToggleFullscreenPlayer)
        .padding(7)
        .style(theme::ghost_icon_button(app.fullscreen_player)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let bar = row![left_info, center_block, right_controls]
        .spacing(18)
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
