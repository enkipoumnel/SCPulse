use crate::theme;
use crate::{ActiveTab, Message, ScPulseUi};
use iced::widget::{
    button, column, container, horizontal_space, row, scrollable, slider, text, text_input,
    toggler,
};
use iced::{Alignment, Element, Length};
use scpulse_core::{format_duration_ms, OsdCorner, PlaybackStatus, RepeatMode, Track};

const PAGE_SIZE: usize = 50;

pub fn build_main_view(app: &ScPulseUi) -> Element<'_, Message> {
    let top_bar = build_top_bar(app);
    let sidebar = build_sidebar(app);
    let center = build_center_content(app);
    let player_bar = build_player_bar(app);

    let middle = row![sidebar, center].height(Length::Fill);

    let layout = column![top_bar, middle, player_bar]
        .width(Length::Fill)
        .height(Length::Fill);

    container(layout)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(theme::app_root)
        .into()
}

fn build_top_bar(app: &ScPulseUi) -> Element<'_, Message> {
    let brand = container(text("SCPulse").size(16))
        .padding([5, 12])
        .style(theme::badge_orange);

    let search = text_input(
        "Search SoundCloud tracks or paste https://soundcloud.com/... URL",
        &app.search_query,
    )
    .on_input(Message::SearchQueryChanged)
    .on_submit(Message::SubmitSearch)
    .padding([8, 12])
    .size(14)
    .width(Length::FillPortion(3))
    .style(theme::dark_input);

    let account_btn: Element<'_, Message> = if let Some(user) = &app.username {
        button(text(format!("@{user}")).size(13))
            .on_press(Message::SelectTab(ActiveTab::Settings))
            .padding([7, 12])
            .style(theme::subtle_button)
            .into()
    } else {
        button(text("Sign In").size(13))
            .on_press(Message::LoginWithWebView)
            .padding([7, 14])
            .style(theme::primary_button)
            .into()
    };

    let game_mode_btn = button(text("Game Mode (Hide to Tray)").size(13))
        .on_press(Message::EnterGameMode)
        .padding([7, 14])
        .style(theme::subtle_button);

    let content = row![brand, search, account_btn, game_mode_btn]
        .spacing(12)
        .align_y(Alignment::Center)
        .padding([10, 16]);

    container(content)
        .width(Length::Fill)
        .style(theme::top_bar_box)
        .into()
}

fn build_sidebar(app: &ScPulseUi) -> Element<'_, Message> {
    let mut nav = column![
        text("LIBRARY").size(11).color(theme::TEXT_MUTED),
        nav_item(
            format!("♥  Likes ({})", app.liked_tracks.len()),
            app.active_tab == ActiveTab::Likes,
            Message::SelectTab(ActiveTab::Likes),
        ),
        nav_item(
            format!("Playlists ({})", app.playlists.len()),
            app.active_tab == ActiveTab::Playlists,
            Message::SelectTab(ActiveTab::Playlists),
        ),
        nav_item(
            "Stream Feed".to_string(),
            app.active_tab == ActiveTab::Stream,
            Message::SelectTab(ActiveTab::Stream),
        ),
        nav_item(
            format!("Search ({})", app.search_results.len()),
            app.active_tab == ActiveTab::Search,
            Message::SelectTab(ActiveTab::Search),
        ),
        nav_item(
            format!("History ({})", app.history_tracks.len()),
            app.active_tab == ActiveTab::History,
            Message::SelectTab(ActiveTab::History),
        ),
        nav_item(
            "Settings".to_string(),
            app.active_tab == ActiveTab::Settings,
            Message::SelectTab(ActiveTab::Settings),
        ),
    ]
    .spacing(5)
    .width(Length::Fill);

    if !app.playlists.is_empty() {
        nav = nav.push(
            container(text("YOUR PLAYLISTS").size(11).color(theme::TEXT_MUTED)).padding(
                iced::Padding {
                    top: 14.0,
                    right: 0.0,
                    bottom: 4.0,
                    left: 0.0,
                },
            ),
        );
        for (idx, pl) in app.playlists.iter().take(12).enumerate() {
            let active = app.active_tab == ActiveTab::PlaylistDetail(idx);
            nav = nav.push(nav_item(
                format!("•  {}", truncate_str(&pl.title, 20)),
                active,
                Message::SelectTab(ActiveTab::PlaylistDetail(idx)),
            ));
        }
    }

    let scroll = scrollable(nav)
        .height(Length::Fill)
        .style(theme::dark_scrollable);

    container(scroll)
        .width(Length::Fixed(215.0))
        .height(Length::Fill)
        .padding([14, 12])
        .style(theme::sidebar_box)
        .into()
}

fn nav_item<'a>(label: String, active: bool, msg: Message) -> Element<'a, Message> {
    button(text(label).size(13))
        .on_press(msg)
        .width(Length::Fill)
        .padding([8, 10])
        .style(theme::nav_button(active))
        .into()
}

fn build_center_content(app: &ScPulseUi) -> Element<'_, Message> {
    let body: Element<'_, Message> = match app.active_tab {
        ActiveTab::Likes => build_track_list_view(
            app,
            "Liked Tracks",
            &app.liked_tracks,
            true,
            app.likes_filter.as_str(),
        ),
        ActiveTab::Stream => build_track_list_view(app, "Stream Feed", &app.stream_feed, false, ""),
        ActiveTab::Search => build_track_list_view(
            app,
            &format!("Search Results: {}", app.last_search_query),
            &app.search_results,
            false,
            "",
        ),
        ActiveTab::History => {
            build_track_list_view(app, "Recently Played", &app.history_tracks, false, "")
        }
        ActiveTab::Playlists => build_playlists_view(app),
        ActiveTab::PlaylistDetail(idx) => {
            if let Some(pl) = app.playlists.get(idx) {
                build_track_list_view(app, &pl.title, &pl.tracks, false, "")
            } else {
                text("Playlist not found").size(15).into()
            }
        }
        ActiveTab::Settings => build_settings_view(app),
    };

    let mut content = column![].spacing(10).width(Length::Fill).height(Length::Fill);

    if let Some(banner) = &app.status_banner {
        let mut banner_row = row![text(banner).size(13).color(theme::ACCENT_ORANGE), horizontal_space()]
            .spacing(10)
            .align_y(Alignment::Center);

        if app.pending_captcha.is_some() {
            banner_row = banner_row.push(
                button(text("Solve CAPTCHA & Sync Like").size(12))
                    .on_press(Message::SolvePendingCaptcha)
                    .padding([5, 12])
                    .style(theme::primary_button),
            );
        }

        banner_row = banner_row.push(
            button(text("X").size(12))
                .on_press(Message::DismissBanner)
                .style(theme::ghost_icon_button(false)),
        );

        content = content.push(
            container(banner_row)
                .padding([8, 12])
                .width(Length::Fill)
                .style(theme::card_box),
        );
    }

    content = content.push(body);

    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding([16, 20])
        .into()
}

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
        text(format!("{heading} ({total_items})")).size(20),
        horizontal_space(),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    if total_items > 0 {
        header_row = header_row
            .push(
                button(text("Play All").size(13))
                    .on_press(Message::PlayActiveListFrom(0))
                    .padding([7, 14])
                    .style(theme::primary_button),
            )
            .push(
                button(text("Shuffle").size(13))
                    .on_press(Message::ShufflePlayActiveList)
                    .padding([7, 12])
                    .style(theme::subtle_button),
            );
    }

    if app.active_tab == ActiveTab::Likes || app.active_tab == ActiveTab::Stream {
        header_row = header_row.push(
            button(text("Sync").size(13))
                .on_press(Message::SyncAccount)
                .padding([7, 12])
                .style(theme::subtle_button),
        );
    }

    let mut col = column![header_row].spacing(10).height(Length::Fill);

    if show_filter {
        let filter_input = text_input("Filter likes by title or artist...", &app.likes_filter)
            .on_input(Message::LikesFilterChanged)
            .padding([7, 12])
            .size(13)
            .style(theme::dark_input);
        col = col.push(filter_input);
    }

    if total_items == 0 {
        let hint = if app.username.is_none() && app.active_tab == ActiveTab::Likes {
            "Sign in with your SoundCloud account to sync your Likes and Playlists."
        } else {
            "No tracks to show yet. Try searching above or clicking Sync."
        };
        col = col.push(
            container(text(hint).size(14).color(theme::TEXT_MUTED))
                .padding(24)
                .width(Length::Fill)
                .style(theme::card_box),
        );
        return col.into();
    }

    let current_track_id = app.snapshot.current_track.as_ref().map(|t| t.id);
    let mut rows = column![].spacing(5).width(Length::Fill);

    for (display_idx, (orig_idx, track)) in filtered[start..end].iter().enumerate() {
        let is_current = current_track_id == Some(track.id);
        let idx_label = if is_current {
            ">".to_string()
        } else {
            format!("{}", start + display_idx + 1)
        };

        let title_col = column![
            text(truncate_str(&track.title, 62)).size(14).color(
                if is_current {
                    theme::ACCENT_ORANGE
                } else {
                    theme::TEXT_PRIMARY
                }
            ),
            text(truncate_str(&track.artist, 54))
                .size(12)
                .color(theme::TEXT_MUTED),
        ]
        .spacing(2)
        .width(Length::Fill);

        let heart = if track.liked { "♥" } else { "♡" };
        let row_content = row![
            text(idx_label)
                .size(13)
                .width(Length::Fixed(32.0))
                .color(if is_current {
                    theme::ACCENT_ORANGE
                } else {
                    theme::TEXT_MUTED
                }),
            title_col,
            text(heart)
                .size(14)
                .width(Length::Fixed(24.0))
                .color(if track.liked {
                    theme::ACCENT_ORANGE
                } else {
                    theme::TEXT_MUTED
                }),
            text(track.duration_formatted())
                .size(12)
                .width(Length::Fixed(52.0))
                .color(theme::TEXT_MUTED),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        rows = rows.push(
            button(row_content)
                .on_press(Message::PlayActiveListFrom(*orig_idx))
                .width(Length::Fill)
                .padding([8, 12])
                .style(theme::track_row_button(is_current)),
        );
    }

    let list_scroll = scrollable(rows)
        .height(Length::Fill)
        .style(theme::dark_scrollable);
    col = col.push(list_scroll);

    if total_pages > 1 {
        let pager = row![
            button(text("← Prev Page").size(12))
                .on_press_maybe((page > 0).then_some(Message::SetPage(page.saturating_sub(1))))
                .padding([5, 10])
                .style(theme::subtle_button),
            text(format!("Page {} / {}", page + 1, total_pages))
                .size(12)
                .color(theme::TEXT_MUTED),
            button(text("Next Page →").size(12))
                .on_press_maybe((page + 1 < total_pages).then_some(Message::SetPage(page + 1)))
                .padding([5, 10])
                .style(theme::subtle_button),
        ]
        .spacing(12)
        .align_y(Alignment::Center);
        col = col.push(pager);
    }

    col.into()
}

fn build_playlists_view(app: &ScPulseUi) -> Element<'_, Message> {
    let header = row![
        text(format!("Playlists ({})", app.playlists.len())).size(20),
        horizontal_space(),
        button(text("Sync").size(13))
            .on_press(Message::SyncAccount)
            .padding([7, 12])
            .style(theme::subtle_button),
    ]
    .align_y(Alignment::Center);

    let mut list = column![].spacing(8).width(Length::Fill);
    if app.playlists.is_empty() {
        list = list.push(
            container(
                text("No synced playlists yet. Sign in and click Sync.")
                    .size(14)
                    .color(theme::TEXT_MUTED),
            )
            .padding(20)
            .width(Length::Fill)
            .style(theme::card_box),
        );
    } else {
        for (idx, pl) in app.playlists.iter().enumerate() {
            let item = row![
                column![
                    text(&pl.title).size(15),
                    text(format!("{} • {} tracks", pl.author, pl.track_count))
                        .size(12)
                        .color(theme::TEXT_MUTED),
                ]
                .spacing(3)
                .width(Length::Fill),
                button(text("Open").size(13))
                    .on_press(Message::SelectTab(ActiveTab::PlaylistDetail(idx)))
                    .padding([6, 12])
                    .style(theme::subtle_button),
            ]
            .align_y(Alignment::Center)
            .spacing(10);

            list = list.push(
                container(item)
                    .padding([12, 14])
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

fn build_settings_view(app: &ScPulseUi) -> Element<'_, Message> {
    let account_status = match &app.username {
        Some(u) => format!("Connected as @{u}"),
        None => "Not signed in".to_string(),
    };

    let account_card = container(
        column![
            text("SoundCloud Account").size(16),
            text(account_status).size(13).color(theme::TEXT_MUTED),
            row![
                button(text("Login via Temporary Browser Window").size(13))
                    .on_press(Message::LoginWithWebView)
                    .padding([8, 14])
                    .style(theme::primary_button),
                button(text("Sync Likes & Playlists").size(13))
                    .on_press(Message::SyncAccount)
                    .padding([8, 14])
                    .style(theme::subtle_button),
                button(text("Logout").size(13))
                    .on_press(Message::Logout)
                    .padding([8, 14])
                    .style(theme::subtle_button),
            ]
            .spacing(8),
            row![
                text_input("Or paste oauth_token manually...", &app.manual_token_input)
                    .on_input(Message::ManualTokenChanged)
                    .padding([7, 10])
                    .size(13)
                    .style(theme::dark_input),
                button(text("Save Token").size(13))
                    .on_press(Message::SubmitManualToken)
                    .padding([7, 12])
                    .style(theme::subtle_button),
            ]
            .spacing(8),
        ]
        .spacing(10),
    )
    .padding(16)
    .width(Length::Fill)
    .style(theme::card_box);

    let proxy_card = container(
        column![
            text("Network Proxy (Keep Games Direct)").size(16),
            text("Leave empty to use Windows System Proxy automatically, or pin e.g. http://127.0.0.1:7897.")
                .size(12)
                .color(theme::TEXT_MUTED),
            row![
                text_input("http://127.0.0.1:7897 or empty for System Proxy", &app.proxy_input)
                    .on_input(Message::ProxyInputChanged)
                    .padding([7, 10])
                    .size(13)
                    .style(theme::dark_input),
                button(text("Save Proxy").size(13))
                    .on_press(Message::SaveProxy)
                    .padding([7, 14])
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
        text("OSD Corner:").size(13).color(theme::TEXT_MUTED),
        corner_btn("Top Right", OsdCorner::TopRight, app.config.osd_corner),
        corner_btn("Bottom Right", OsdCorner::BottomRight, app.config.osd_corner),
        corner_btn("Top Left", OsdCorner::TopLeft, app.config.osd_corner),
        corner_btn("Bottom Left", OsdCorner::BottomLeft, app.config.osd_corner),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let gaming_card = container(
        column![
            text("Gaming Integrations & Performance").size(16),
            toggler(app.config.autoplay_station)
                .label("Autoplay SoundCloud Radio (Track Station) when queue ends")
                .on_toggle(Message::ToggleAutoplay),
            toggler(app.config.osd_enabled)
                .label("In-Game Click-Through OSD Toast (0% GPU, never steals focus)")
                .on_toggle(Message::ToggleOsd),
            corner_row,
            toggler(app.config.discord_rpc_enabled)
                .label("Discord Rich Presence (requires restart to toggle)")
                .on_toggle(Message::ToggleDiscordRpc),
            toggler(app.config.autostart_minimized)
                .label("Start automatically with Windows minimized to Tray (Game Mode)")
                .on_toggle(Message::ToggleAutostart),
            text("Global Hotkeys: Ctrl+Alt+Space (Play/Pause) • Ctrl+Alt+Left/Right (Prev/Next) • Ctrl+Alt+Up/Down (Volume) • Ctrl+Alt+L (Like)")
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
            text("Zero-Ping Offline Audio Cache").size(16),
            toggler(app.config.offline_cache_enabled)
                .label("Cache played tracks on disk (0 network/ping impact on replay in online matches)")
                .on_toggle(Message::ToggleOfflineCache),
            row![
                text(format!(
                    "Disk usage: {:.1} MB / {} MB (auto LRU cleanup)",
                    cache_mb, app.config.offline_cache_max_mb
                ))
                .size(13)
                .color(theme::TEXT_MUTED),
                horizontal_space(),
                button(text("Clear Audio Cache").size(12))
                    .on_press(Message::ClearAudioCache)
                    .padding([6, 12])
                    .style(theme::subtle_button),
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(10),
    )
    .padding(16)
    .width(Length::Fill)
    .style(theme::card_box);

    let mut device_list = column![
        button(text("Default System Audio Device").size(13))
            .on_press(Message::SelectOutputDevice(None))
            .padding([6, 12])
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
                .padding([6, 12])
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
            text("Audio Output Device (WASAPI)").size(16),
            text("Route music to headphones, speakers, or a virtual cable for OBS/Discord.")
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
            text("Settings").size(20),
            account_card,
            audio_device_card,
            cache_card,
            proxy_card,
            gaming_card
        ]
        .spacing(12),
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

fn build_player_bar(app: &ScPulseUi) -> Element<'_, Message> {
    let (title, artist, duration_ms, liked) = match &app.snapshot.current_track {
        Some(t) => (
            truncate_str(&t.title, 34),
            truncate_str(&t.artist, 30),
            t.duration_ms,
            t.liked,
        ),
        None => (
            "No track playing".to_string(),
            "Select a track or press Ctrl+Alt+Space".to_string(),
            0,
            false,
        ),
    };

    let left_info = row![
        column![
            text(title).size(14),
            text(artist).size(12).color(theme::TEXT_MUTED),
        ]
        .spacing(2)
        .width(Length::Fixed(240.0)),
        button(text(if liked { "♥" } else { "♡" }).size(16))
            .on_press(Message::ToggleLikeCurrent)
            .padding([4, 8])
            .style(theme::ghost_icon_button(liked)),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    let play_icon = match app.snapshot.status {
        PlaybackStatus::Playing => "||",
        PlaybackStatus::Buffering => "...",
        _ => "|>",
    };

    let repeat_label = match app.snapshot.repeat {
        RepeatMode::Off => "RPT",
        RepeatMode::All => "RPT ALL",
        RepeatMode::One => "RPT 1",
    };

    let controls_row = row![
        button(text("SHF").size(11))
            .on_press(Message::ToggleShuffle)
            .padding([5, 8])
            .style(theme::ghost_icon_button(app.snapshot.shuffle)),
        button(text("|<").size(13))
            .on_press(Message::Previous)
            .padding([6, 10])
            .style(theme::subtle_button),
        button(text(play_icon).size(14))
            .on_press(Message::TogglePlayPause)
            .padding([6, 16])
            .style(theme::primary_button),
        button(text(">|").size(13))
            .on_press(Message::Next)
            .padding([6, 10])
            .style(theme::subtle_button),
        button(text(repeat_label).size(11))
            .on_press(Message::CycleRepeat)
            .padding([5, 8])
            .style(theme::ghost_icon_button(
                app.snapshot.repeat != RepeatMode::Off
            )),
    ]
    .spacing(8)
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
    .style(theme::volume_slider);

    let progress_row = row![
        text(format_duration_ms(active_pos_ms))
            .size(11)
            .color(theme::TEXT_MUTED),
        seek_slider,
        text(format_duration_ms(duration_ms))
            .size(11)
            .color(theme::TEXT_MUTED),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .width(Length::Fill);

    let center_controls = column![controls_row, progress_row]
        .spacing(6)
        .align_x(Alignment::Center)
        .width(Length::Fill);

    let vol_pct = (app.snapshot.volume * 100.0).round() as u32;
    let right_volume = row![
        text(format!("VOL {vol_pct:>3}%"))
            .size(12)
            .color(theme::TEXT_MUTED),
        slider(0.0..=1.0, app.snapshot.volume, Message::VolumeChanged)
            .step(0.01_f32)
            .width(Length::Fixed(110.0))
            .style(theme::volume_slider),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let bar = row![left_info, center_controls, right_volume]
        .spacing(16)
        .align_y(Alignment::Center)
        .padding([10, 16]);

    container(bar)
        .width(Length::Fill)
        .height(Length::Fixed(82.0))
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
