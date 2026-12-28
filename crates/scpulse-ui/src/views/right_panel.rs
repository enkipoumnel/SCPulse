use super::{open_artist_msg, tip, truncate_str};
use crate::theme;
use crate::widgets::{self, IconKind};
use crate::{ActiveTab, Message, RightPanelMode, ScPulseUi};
use iced::widget::{button, column, container, horizontal_space, row, scrollable, text};
use iced::{Alignment, Background, Border, Color, Element, Length};
use scpulse_core::lyrics::LyricsState;
use scpulse_core::{format_duration_ms, PlaybackStatus};

pub(super) fn build_right_panel(app: &ScPulseUi) -> Element<'_, Message> {
    let now_playing_card = build_now_playing_card(app);
    let middle_card = build_queue_or_lyrics_card(app);
    let sources_card = build_sources_card(app);

    column![
        now_playing_card,
        super::divider(),
        middle_card,
        super::divider(),
        sources_card
    ]
    .width(Length::Fixed(288.0))
    .height(Length::Fill)
    .into()
}

pub(super) fn build_now_playing_card(app: &ScPulseUi) -> Element<'_, Message> {
    let (title, artist, duration_ms, seed, art_handle, real_wf) = match &app.snapshot.current_track
    {
        Some(t) => (
            truncate_str(&t.title, 44),
            truncate_str(&t.artist, 26),
            t.duration_ms,
            t.id,
            app.hd_artwork_for(t.id),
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

    let mut top_row = row![horizontal_space(),]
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
        Length::Fixed(56.0),
        Length::Fixed(56.0),
        16.0,
    );

    let interactive_wave: Element<'_, Message> = if duration_ms > 0 {
        widgets::interactive_waveform(
            seed,
            real_wf,
            progress,
            app.snapshot.current_track.is_some(),
            is_playing,
            app.anim_phase,
            42,
            26.0,
            duration_ms,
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
            42,
            26.0,
        )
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

    let artist_el: Element<'_, Message> = if let Some(cur) = &app.snapshot.current_track {
        button(super::metadata_text(artist).size(12))
            .on_press(open_artist_msg(cur))
            .padding(0)
            .style(theme::artist_link_button)
            .into()
    } else {
        super::metadata_text(artist)
            .size(12)
            .color(theme::TEXT_MUTED)
            .into()
    };

    let card_fg = column![
        container(top_row)
            .height(50)
            .align_y(Alignment::Center)
            .padding([0, 14]),
        super::divider(),
        column![
            text("Сейчас играет").size(13).font(super::BOLD),
            row![
                cover,
                column![
                    artist_el,
                    super::metadata_text(title)
                        .size(13)
                        .color(theme::TEXT_PRIMARY)
                ]
                .spacing(3)
                .width(Length::Fill)
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            wave_row
        ]
        .spacing(10)
        .padding(14)
    ]
    .width(Length::Fill);

    container(card_fg)
        .width(Length::Fill)
        .style(theme::panel_card)
        .into()
}

pub(super) fn build_queue_or_lyrics_card(app: &ScPulseUi) -> Element<'_, Message> {
    let queue_active = app.right_panel_mode == RightPanelMode::Queue;
    let lyrics_active = app.right_panel_mode == RightPanelMode::Lyrics;

    let tab = |label: String, active: bool, mode| {
        let line = container(horizontal_space()).height(2).style(move |_| {
            theme::surface(if active {
                theme::colors().accent
            } else {
                theme::colors().border_subtle
            })
        });
        button(
            column![
                text(label).size(12).color(if active {
                    theme::TEXT_PRIMARY
                } else {
                    theme::TEXT_MUTED
                }),
                line
            ]
            .spacing(8),
        )
        .width(Length::Fill)
        .padding(0)
        .style(theme::ghost_icon_button(false))
        .on_press(Message::SetRightPanelMode(mode))
    };
    let tab_bar = row![
        tab(
            format!("Очередь ({})", app.active_queue.len()),
            queue_active,
            RightPanelMode::Queue
        ),
        tab(
            "Live Lyrics (LRCLIB)".into(),
            lyrics_active,
            RightPanelMode::Lyrics
        )
    ]
    .spacing(6);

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

pub(super) fn build_queue_list(app: &ScPulseUi) -> Element<'_, Message> {
    let mut list = column![].spacing(4).width(Length::Fill);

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
        let pages = (app.active_queue.len() - start_idx).div_ceil(crate::views::PAGE_SIZE);
        let page = app.queue_page.min(pages - 1);
        if pages > 1 {
            list = list.push(
                row![
                    button(text("←"))
                        .on_press_maybe(
                            (page > 0).then_some(Message::QueuePage(page.saturating_sub(1)))
                        )
                        .style(theme::pill_subtle_button),
                    text(format!("{} / {}", page + 1, pages)).size(12),
                    button(text("→"))
                        .on_press_maybe((page + 1 < pages).then_some(Message::QueuePage(page + 1)))
                        .style(theme::pill_subtle_button)
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            );
        }
        for (offset, track) in app.active_queue[start_idx..]
            .iter()
            .enumerate()
            .skip(page * crate::views::PAGE_SIZE)
            .take(crate::views::PAGE_SIZE)
        {
            let actual_idx = start_idx + offset;
            let is_current = actual_idx == start_idx;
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
                    super::metadata_text(truncate_str(&track.title, 21))
                        .size(12)
                        .color(if is_current {
                            theme::colors().accent_bright
                        } else {
                            theme::TEXT_PRIMARY
                        }),
                    super::metadata_text(truncate_str(&track.artist, 21))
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

            let item = iced::widget::mouse_area(
                button(row_item)
                    .on_press(Message::PlayQueueAt(actual_idx))
                    .width(Length::Fill)
                    .padding([5, 6])
                    .style(theme::queue_row_button(is_current)),
            )
            .on_right_press(Message::QueueMenu(actual_idx));
            list = list.push(super::extras::draggable(
                app,
                None,
                actual_idx,
                track.id,
                item.into(),
            ));
        }
    }

    scrollable(list)
        .direction(theme::slim_v_direction())
        .height(Length::Fill)
        .style(theme::dark_scrollable)
        .into()
}

pub(super) fn build_lyrics_body(app: &ScPulseUi, large: bool) -> Element<'_, Message> {
    let active_size = if large { 20.0 } else { 14.0 };
    let normal_size = if large { 15.0 } else { 12.0 };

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
                .color(theme::colors().accent_bright),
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
                col = col.push(
                    super::metadata_text(line)
                        .size(normal_size)
                        .color(theme::TEXT_SECONDARY),
                );
            }
            scrollable(col)
                .height(Length::Fill)
                .style(theme::dark_scrollable)
                .into()
        }
        LyricsState::Synced(lines) => {
            let focus = app.lyrics_focus_idx;
            let spacing = if large { 14 } else { 9 };
            let bar_max_h = if large { 24.0 } else { 18.0 };

            let mut col = column![]
                .spacing(spacing)
                .padding(iced::Padding {
                    top: if large { 140.0 } else { 70.0 },
                    right: 8.0,
                    bottom: if large { 140.0 } else { 70.0 },
                    left: 0.0,
                })
                .width(Length::Fill);

            let active_accent = if large {
                app.snapshot
                    .current_track
                    .as_ref()
                    .map(|t| app.cover_accent_for(t.id))
                    .unwrap_or(theme::colors().accent)
            } else {
                theme::colors().accent
            };
            let active_text_accent = Color::from_rgb(
                (active_accent.r + (1.0 - active_accent.r) * 0.35).clamp(0.0, 1.0),
                (active_accent.g + (1.0 - active_accent.g) * 0.35).clamp(0.0, 1.0),
                (active_accent.b + (1.0 - active_accent.b) * 0.35).clamp(0.0, 1.0),
            );

            let pos = app.seek_preview_ms.unwrap_or(app.display_position_ms);
            let active = lines.partition_point(|l| l.time_ms <= pos).checked_sub(1);
            for (idx, line) in lines.iter().enumerate() {
                let dist = (idx as f32 - focus).abs();
                // Smooth cubic ease-out proximity [0.0..=1.0] for Apple-Music-style line transitions
                let raw_prox = (1.0 - dist).clamp(0.0, 1.0);
                let prox = raw_prox * raw_prox * (3.0 - 2.0 * raw_prox);

                let font_size = normal_size + (active_size - normal_size) * prox;
                let base_color = if (idx as f32) < focus {
                    theme::TEXT_DIM
                } else {
                    theme::TEXT_MUTED
                };
                let line_color = lerp_color(base_color, active_text_accent, prox);

                let bar_h = (bar_max_h * prox).max(0.0);
                let bar_alpha = prox;

                let label: Element<'_, Message> = if app.config.karaoke
                    && active == Some(idx)
                    && !line.words.is_empty()
                {
                    let word = line
                        .words
                        .partition_point(|(ms, _)| *ms <= pos)
                        .checked_sub(1);
                    let spans = line
                        .words
                        .iter()
                        .enumerate()
                        .map(|(i, (_, s))| {
                            iced::widget::span::<Message, _>(s.as_str()).color(if word == Some(i) {
                                active_accent
                            } else {
                                theme::TEXT_SECONDARY
                            })
                        })
                        .collect::<Vec<_>>();
                    iced::widget::rich_text(spans).size(font_size).into()
                } else {
                    super::metadata_text(&line.text)
                        .size(font_size)
                        .color(line_color)
                        .into()
                };
                let item: Element<'_, Message> = if bar_h > 1.5 {
                    row![
                        container(horizontal_space())
                            .width(Length::Fixed(3.0))
                            .height(Length::Fixed(bar_h))
                            .style(move |_| container::Style {
                                background: Some(Background::Color(Color {
                                    a: bar_alpha,
                                    ..active_accent
                                })),
                                border: Border {
                                    radius: 999.0.into(),
                                    ..Default::default()
                                },
                                ..Default::default()
                            }),
                        label,
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center)
                    .into()
                } else {
                    label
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
                .id(crate::lyrics_scroll_id())
                .direction(theme::slim_v_direction())
                .height(Length::Fill)
                .style(theme::dark_scrollable)
                .into()
        }
    }
}

fn lerp_color(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
}

pub(super) fn build_sources_card(app: &ScPulseUi) -> Element<'_, Message> {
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
