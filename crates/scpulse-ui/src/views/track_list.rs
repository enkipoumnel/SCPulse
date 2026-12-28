use super::{open_artist_msg, truncate_str, PAGE_SIZE};
use crate::theme;
use crate::widgets::{self, IconKind};
use crate::{ActiveTab, Message, ScPulseUi};
use iced::widget::{
    button, column, container, horizontal_space, row, scrollable, text, text_input,
};
use iced::{Alignment, Element, Length};
use scpulse_core::{PlaybackStatus, Track};

pub(super) fn build_waveform_track_row<'a>(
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
        Length::Fixed(46.0),
        Length::Fixed(46.0),
        9.0,
    );

    let cover = button(cover)
        .padding(0)
        .on_press(if is_current {
            Message::TogglePlayPause
        } else {
            on_play.clone()
        })
        .style(theme::ghost_icon_button(false));

    let is_narrow = app.window_width < 840.0;
    let meta = column![
        super::metadata_text(truncate_str(&track.title, if is_narrow { 32 } else { 26 }))
            .size(13)
            .color(if is_current {
                theme::colors().accent_bright
            } else {
                theme::TEXT_PRIMARY
            }),
        button(
            super::metadata_text(truncate_str(&track.artist, if is_narrow { 28 } else { 24 }))
                .size(11),
        )
        .on_press_with(move || open_artist_msg(track))
        .padding(0)
        .style(theme::artist_link_button),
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

    let more = button(text("•••").size(11))
        .padding([7, 3])
        .on_press_with(move || Message::TrackMenu(Some(Box::new(track.clone()))))
        .style(theme::ghost_icon_button(false));
    let heart_btn = button(widgets::icon(
        if track.liked {
            IconKind::HeartFilled
        } else {
            IconKind::Heart
        },
        14.0,
        if track.liked {
            theme::colors().accent
        } else {
            theme::TEXT_MUTED
        },
    ))
    .on_press_with(move || Message::ToggleLikeTrack(track.clone()))
    .padding(6)
    .style(theme::ghost_icon_button(track.liked));

    let row_inner = if is_narrow {
        row![cover, meta, duration, heart_btn, more]
            .spacing(10)
            .align_y(Alignment::Center)
    } else {
        let real_wf = app.waveform_cache.get(&track.id).map(|v| v.as_slice());
        let bars = if is_current { 256 } else { 96 };
        let wave: Element<'_, Message> = if is_current && track.duration_ms > 0 {
            widgets::interactive_waveform(
                track.id,
                real_wf,
                progress,
                true,
                is_playing_this,
                app.anim_phase,
                bars,
                30.0,
                track.duration_ms,
                Message::SeekDragging,
                Message::SeekCommit,
            )
        } else {
            widgets::waveform(
                track.id,
                real_wf,
                progress,
                is_current,
                is_playing_this,
                app.anim_phase,
                bars,
                30.0,
            )
        };
        row![cover, meta, wave, duration, heart_btn, more]
            .spacing(12)
            .align_y(Alignment::Center)
    };

    if is_current {
        // Render active row as a container so clicking/dragging the waveform slider seeks cleanly
        // without an outer `button` swallowing pointer events!
        container(row_inner)
            .width(Length::Fill)
            .padding([7, 7])
            .into()
    } else {
        button(row_inner)
            .on_press(on_play)
            .width(Length::Fill)
            .padding([7, 7])
            .style(theme::track_row_button(false))
            .into()
    }
}

// ── Track List View (Likes, Stream, Search, History, Playlist Detail) ────────

pub(super) fn build_track_list_view<'a>(
    app: &'a ScPulseUi,
    heading: &str,
    source_tracks: &'a [Track],
    show_filter: bool,
) -> Element<'a, Message> {
    let filtered = if show_filter {
        app.filtered_likes()
    } else {
        None
    };
    let total_items = filtered.map_or(source_tracks.len(), |v| v.len());
    let total_pages = (total_items + PAGE_SIZE - 1).max(1) / PAGE_SIZE;
    let page = app.list_page.min(total_pages.saturating_sub(1));
    let start = page * PAGE_SIZE;
    let end = (start + PAGE_SIZE).min(total_items);

    let mut header_row = row![].spacing(8).align_y(Alignment::Center);

    if app.active_tab == ActiveTab::Search && app.search_from_for_you {
        header_row = header_row.push(
            button(text("← Для вас").size(12))
                .on_press(Message::SelectTab(ActiveTab::ForYou))
                .padding([6, 12])
                .style(theme::pill_subtle_button),
        );
    } else if matches!(app.active_tab, ActiveTab::PlaylistDetail(_)) {
        header_row = header_row.push(
            button(text("← Плейлисты").size(12))
                .on_press(Message::SelectTab(ActiveTab::Playlists))
                .padding([6, 12])
                .style(theme::pill_subtle_button),
        );
    }

    header_row = header_row
        .push(
            super::metadata_text(heading.to_string())
                .size(20)
                .color(theme::TEXT_PRIMARY),
        )
        .push(
            container(text(format!("{total_items}")).size(11))
                .padding([3, 8])
                .style(theme::status_pill_accent),
        )
        .push(horizontal_space());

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
        let mut filter_row =
            row![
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
                    super::metadata_text(format!(
                        "Ищем «{}» на SoundCloud…",
                        app.last_search_query
                    ))
                    .size(15)
                    .color(theme::colors().accent_bright),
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
            ActiveTab::Search if app.search_from_for_you=>(
                IconKind::Search,"Нет доступных рекомендаций","Попробуйте другую подборку или проверьте исключения в настройках.","Для вас",Message::SelectTab(ActiveTab::ForYou)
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

        let icon_badge = container(widgets::icon(
            icon_kind,
            26.0,
            theme::colors().accent_bright,
        ))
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

    if matches!(app.active_tab, ActiveTab::PlaylistDetail(_)) {
        col = col.push(
            text("Перетащите за ≡ для изменения порядка на этом устройстве")
                .size(11)
                .color(theme::TEXT_MUTED),
        );
    }
    for i in start..end {
        let orig_idx = filtered.map_or(i, |v| v[i]);
        let track = &source_tracks[orig_idx];
        let body = build_waveform_track_row(
            app,
            track,
            current_track_id == Some(track.id),
            Message::PlayActiveListFrom(orig_idx),
        );
        rows = rows.push(if let ActiveTab::PlaylistDetail(idx) = app.active_tab {
            super::extras::draggable(app, Some(app.playlists[idx].id), orig_idx, track.id, body)
        } else {
            body
        });
    }

    col = col.push(widgets::smooth_scroll_area(
        scrollable(rows)
            .id(crate::main_scroll_id())
            .direction(theme::slim_v_direction())
            .on_scroll(Message::MainScrolled)
            .height(Length::Fill)
            .style(theme::dark_scrollable),
        Message::SmoothWheel,
    ));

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
