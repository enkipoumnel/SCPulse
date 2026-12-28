use super::{build_waveform_track_row, tip, truncate_str};
use crate::theme;
use crate::widgets::{self, IconKind};
use crate::{ActiveTab, Message, ScPulseUi};
use iced::widget::{
    button, column, container, horizontal_space, row, scrollable, text, vertical_space,
};
use iced::{Alignment, Color, Element, Length, Padding};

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

// Reuse a single low-resolution backdrop while the wave is idle.
// The playing track already has a blurred HD cover in the media cache.
pub(super) fn preview_backdrop(
    cover: &iced::widget::image::Handle,
) -> Option<iced::widget::image::Handle> {
    use iced::widget::image::Handle;
    use std::cell::RefCell;
    thread_local! {
    static PREVIEW:RefCell<Option<(Handle,Option<Handle>)>>=const{RefCell::new(None)};
    }
    let Handle::Bytes(_, bytes) = cover else {
        return None;
    };
    PREVIEW.with_borrow_mut(|cache| {
        if let Some((source, blur)) = cache {
            if source.id() == cover.id() {
                return blur.clone();
            }
        }
        let blur = crate::build_hd_artwork_bundle(bytes.clone()).blurred;
        *cache = Some((cover.clone(), blur.clone()));
        blur
    })
}

pub(super) fn build_hero_banner(app: &ScPulseUi) -> Element<'_, Message> {
    let current_id = app.snapshot.current_track.as_ref().map(|t| t.id);
    let is_wave_active = current_id.is_some_and(|cid| app.wave_tracks.iter().any(|t| t.id == cid));
    let is_wave_playing =
        is_wave_active && app.snapshot.status == scpulse_core::PlaybackStatus::Playing;

    let display_track = if is_wave_active {
        app.snapshot.current_track.as_ref()
    } else {
        app.wave_tracks
            .first()
            .or(app.snapshot.current_track.as_ref())
            .or_else(|| app.home_feed_tracks().next())
    };

    let seed = display_track.map(|t| t.id).unwrap_or(777);
    let art_handle = display_track.and_then(|t| app.hd_artwork_for(t.id));
    let backdrop = display_track
        .and_then(|t| app.blurred_artwork_for(t.id))
        .cloned()
        .or_else(|| art_handle.and_then(preview_backdrop));
    let badge = row![
        container(
            text("LIVE STREAM")
                .size(10)
                .font(super::BOLD)
                .color(Color::WHITE)
        )
        .padding([4, 7])
        .style(|_| theme::surface(theme::ORANGE)),
        container(
            text("SOUNDCLOUD")
                .size(10)
                .font(super::BOLD)
                .color(theme::TEXT_ON_ACCENT)
        )
        .padding([4, 7])
        .style(|_| theme::surface(theme::colors().accent))
    ];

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
        "Продолжить"
    } else {
        "Запустить"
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
        .padding([7, 14])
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
            .padding([7, 12])
            .style(theme::pill_subtle_button),
            "Собрать новые рекомендации по другим лайкнутым трекам",
        ),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let left_col = column![
        badge,
        text("Моя волна")
            .size(34)
            .font(super::BOLD)
            .color(theme::TEXT_PRIMARY),
        super::metadata_text(subtitle)
            .size(13)
            .color(theme::TEXT_SECONDARY),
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
        let hero_art = widgets::track_cover(
            seed,
            art_handle,
            Length::Fixed(150.0),
            Length::Fixed(150.0),
            7.0,
        );
        row![left_col, hero_art]
            .spacing(18)
            .align_y(Alignment::Center)
            .padding(22)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    };

    let fg = container(content)
        .width(Length::Fill)
        .height(194)
        .style(theme::hero_gradient_box(backdrop.is_some()));
    if let Some(bg) = backdrop {
        iced::widget::stack![
            iced::widget::image(bg)
                .width(Length::Fill)
                .height(194)
                // Cover creates a separate clip layer that escapes the scroll viewport in iced 0.13.
                .content_fit(iced::ContentFit::Fill),
            fg
        ]
        .width(Length::Fill)
        .height(194)
        .into()
    } else {
        fg.into()
    }
}

pub(super) fn build_for_you_section(app: &ScPulseUi) -> Element<'_, Message> {
    let header = row![
        button(
            row![text("Для вас")
                .size(16)
                .font(super::BOLD)
                .color(theme::TEXT_PRIMARY),]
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
                "По вкусу".to_string()
            } else {
                format!("Любимых • {}", app.liked_tracks.len())
            },
            crate::playable_tracks(&app.liked_tracks).find(|t| app.prefs.allows(t)),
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
                .iter()
                .find(|t| app.prefs.allows(t))
                .or_else(|| app.wave_tracks.first()),
        ),
        (
            2u8,
            "Недавние",
            if app.history_tracks.is_empty() {
                "История".to_string()
            } else {
                format!("{} прослушано", app.history_tracks.len())
            },
            crate::playable_tracks(&app.history_tracks).next(),
        ),
        (
            3u8,
            "Плейлисты",
            if app.playlists.is_empty() {
                "Коллекция".to_string()
            } else {
                format!("Всего • {}", app.playlists.len())
            },
            app.playlists
                .first()
                .and_then(|p| crate::playable_tracks(&p.tracks).next()),
        ),
    ];

    let mut card_els: Vec<Element<'_, Message>> = Vec::with_capacity(4);
    for (idx, title, subtitle, sample_track) in cards {
        let card_thumb = widgets::track_cover(
            sample_track.map(|t| t.id).unwrap_or((idx as u64 + 1) * 17),
            sample_track.and_then(|t| app.artwork_cache.get(&t.id)),
            Length::Fixed(46.0),
            Length::Fixed(46.0),
            10.0,
        );

        let fg = row![
            card_thumb,
            column![
                super::metadata_text(title)
                    .size(13)
                    .font(super::BOLD)
                    .color(theme::TEXT_PRIMARY),
                super::metadata_text(subtitle)
                    .size(11)
                    .color(theme::TEXT_MUTED)
            ]
            .spacing(3)
            .width(Length::Fill)
        ]
        .spacing(10)
        .padding(10)
        .align_y(Alignment::Center)
        .height(Length::Fill)
        .width(Length::Fill);

        card_els.push(
            button(fg)
                .on_press(Message::PlayMixCard(idx))
                .width(Length::FillPortion(1))
                .height(Length::Fixed(68.0))
                .padding(0)
                .style(theme::card_interactive_button)
                .into(),
        );
    }

    // Responsive: 2x2 grid on narrow/tiled windows so titles never squish vertically!
    let [c0, c1, c2, c3]: [Element<'_, Message>; 4] = match card_els.try_into() {
        Ok(arr) => arr,
        Err(_) => return column![header].spacing(10).width(Length::Fill).into(),
    };
    let grid: Element<'_, Message> = if app.window_width < 905.0
        || (app.show_right_panel && (1120.0..1200.0).contains(&app.window_width))
    {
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
        text("Лента")
            .size(16)
            .font(super::BOLD)
            .color(theme::TEXT_PRIMARY),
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

    let feed_tracks: Vec<_> = app.home_feed_tracks().take(5).collect();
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

    for (idx, track) in feed_tracks.into_iter().enumerate() {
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
    let releases: Vec<_> = app.home_release_tracks().take(5).collect();
    if releases.is_empty() {
        return column![].into();
    }

    let header = row![
        text(if !app.liked_tracks.is_empty() {
            "Избранное"
        } else if !app.stream_feed.is_empty() {
            "Лента"
        } else {
            "Недавние"
        })
        .size(16)
        .font(super::BOLD)
        .color(theme::TEXT_PRIMARY),
        horizontal_space(),
        button(widgets::icon(
            IconKind::ChevronRight,
            14.0,
            theme::TEXT_MUTED
        ))
        .on_press(Message::SelectTab(if !app.liked_tracks.is_empty() {
            ActiveTab::Likes
        } else if !app.stream_feed.is_empty() {
            ActiveTab::Stream
        } else {
            ActiveTab::History
        }))
        .padding(4)
        .style(theme::ghost_icon_button(false)),
    ]
    .align_y(Alignment::Center);

    let mut tiles = row![].spacing(12).width(Length::Fill);
    let shown = releases.len().min(5);
    for (idx, track) in releases.into_iter().enumerate() {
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
                super::metadata_text(truncate_str(&track.title, 18))
                    .size(12)
                    .color(theme::TEXT_PRIMARY),
                super::metadata_text(truncate_str(&track.artist, 18))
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
