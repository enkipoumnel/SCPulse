use super::{tip, truncate_str};
use crate::theme;
use crate::widgets::{self, IconKind};
use crate::{Message, ScPulseUi};
use iced::font::{Font, Weight};
use iced::widget::{
    button, column, container, horizontal_space, row, scrollable, text, vertical_space,
};
use iced::{Alignment, Element, Length, Padding};
use scpulse_core::{PlaybackStatus, Track};

const BOLD_FONT: Font = Font {
    weight: Weight::Bold,
    ..Font::DEFAULT
};

fn format_number_spaced(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    let len = s.len();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (len - i).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(ch);
    }
    out
}

fn format_followers_ru(n: u64) -> String {
    if n >= 1_000_000 {
        let whole = n / 1_000_000;
        let tenth = (n % 1_000_000) / 100_000;
        if tenth > 0 {
            format!("{whole},{tenth} млн подписчиков")
        } else {
            format!("{whole} млн подписчиков")
        }
    } else if n >= 1_000 {
        let whole = n / 1_000;
        let tenth = (n % 1_000) / 100;
        if tenth > 0 {
            format!("{whole},{tenth} тыс. подписчиков")
        } else {
            format!("{whole} тыс. подписчиков")
        }
    } else {
        format!("{n} подписчиков")
    }
}

pub(super) fn build_artist_view(app: &ScPulseUi) -> Element<'_, Message> {
    if app.artist_loading {
        let name = app.artist_loading_name.as_deref().unwrap_or("артиста");
        return column![
            row![button(text("← Назад").size(12))
                .on_press(Message::ArtistBack)
                .padding([6, 14])
                .style(theme::pill_subtle_button),],
            container(
                column![
                    vertical_space(),
                    super::metadata_text(format!("Загружаем профиль {name}…"))
                        .size(16)
                        .color(theme::TEXT_SECONDARY),
                    text("Получаем популярные треки и статистику SoundCloud")
                        .size(12)
                        .color(theme::TEXT_MUTED),
                    vertical_space(),
                ]
                .spacing(6)
                .align_x(Alignment::Center)
                .width(Length::Fill)
                .height(Length::Fill),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .style(theme::card_box),
        ]
        .spacing(12)
        .width(Length::Fill)
        .height(Length::Fill)
        .into();
    }

    let Some(profile) = &app.artist_profile else {
        return column![
            button(text("← Назад").size(12))
                .on_press(Message::ArtistBack)
                .padding([6, 14])
                .style(theme::pill_subtle_button),
            container(
                text("Профиль артиста не загружен")
                    .size(14)
                    .color(theme::TEXT_MUTED),
            )
            .padding(24)
            .width(Length::Fill)
            .style(theme::card_box),
        ]
        .spacing(12)
        .into();
    };

    let avatar = widgets::track_cover(
        profile.id,
        app.artist_avatar_for(profile.id),
        Length::Fixed(144.0),
        Length::Fixed(144.0),
        72.0,
    );

    let badge_el: Element<'_, Message> = if profile.verified {
        container(text("✓ Подтверждено SoundCloud").size(11))
            .padding([4, 10])
            .style(theme::status_pill_connected)
            .into()
    } else if !profile.permalink.is_empty() {
        container(text(format!("@{}", profile.permalink)).size(11))
            .padding([4, 10])
            .style(theme::status_pill_accent)
            .into()
    } else {
        text("Исполнитель SoundCloud")
            .size(11)
            .color(theme::TEXT_SECONDARY)
            .into()
    };

    let mut stats_parts = vec![format_followers_ru(profile.followers_count)];
    if profile.track_count > 0 {
        stats_parts.push(format!("{} треков", profile.track_count));
    }
    if let Some(city) = &profile.city {
        stats_parts.push(city.clone());
    }
    let stats_line = stats_parts.join("  •  ");

    let hero_info = column![
        super::metadata_text(truncate_str(&profile.username, 34))
            .size(38)
            .font(BOLD_FONT)
            .color(theme::TEXT_PRIMARY),
        badge_el,
        text(stats_line).size(13).color(theme::TEXT_SECONDARY),
    ]
    .spacing(8);

    let hero_banner = container(
        column![
            row![
                button(text("← Назад").size(12))
                    .on_press(Message::ArtistBack)
                    .padding([5, 12])
                    .style(theme::pill_subtle_button),
                horizontal_space(),
            ],
            row![avatar, hero_info]
                .spacing(22)
                .align_y(Alignment::Center),
        ]
        .spacing(14),
    )
    .padding(20)
    .width(Length::Fill)
    .style(theme::artist_banner_box(profile.id));

    // Action row (big circular Play, mini top track cover, Shuffle, Open on SoundCloud)
    let is_playing_this_artist = app.snapshot.status == PlaybackStatus::Playing
        && app.snapshot.current_track.as_ref().is_some_and(|cur| {
            cur.artist_id == Some(profile.id) || cur.artist.eq_ignore_ascii_case(&profile.username)
        });

    let big_play_btn = tip(
        button(
            container(widgets::icon(
                if is_playing_this_artist {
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
        .on_press(if is_playing_this_artist {
            Message::TogglePlayPause
        } else {
            Message::PlayArtistPopular(0)
        })
        .width(Length::Fixed(50.0))
        .height(Length::Fixed(50.0))
        .padding(0)
        .style(theme::play_circle_button),
        if is_playing_this_artist {
            "Пауза"
        } else {
            "Слушать популярные треки"
        },
    );

    let mut action_row = row![big_play_btn].spacing(14).align_y(Alignment::Center);

    if let Some(first_track) = profile
        .popular_tracks
        .first()
        .or_else(|| profile.latest_tracks.first())
    {
        action_row = action_row.push(widgets::track_cover(
            first_track.id,
            app.artwork_cache.get(&first_track.id),
            Length::Fixed(36.0),
            Length::Fixed(36.0),
            8.0,
        ));
    }

    action_row = action_row.push(tip(
        button(widgets::icon(
            IconKind::Shuffle,
            17.0,
            theme::TEXT_SECONDARY,
        ))
        .on_press(Message::ShuffleArtistTracks)
        .padding(10)
        .style(theme::ghost_icon_button(false)),
        "Перемешать треки артиста",
    ));

    let is_fav_artist = app.favorite_artists.iter().any(|a| a.id == profile.id);
    action_row = action_row.push(
        button(
            row![
                widgets::icon(
                    if is_fav_artist {
                        IconKind::HeartFilled
                    } else {
                        IconKind::Heart
                    },
                    13.0,
                    if is_fav_artist {
                        theme::TEXT_ON_ACCENT
                    } else {
                        theme::TEXT_PRIMARY
                    },
                ),
                text(if is_fav_artist {
                    "В избранном"
                } else {
                    "В избранное"
                })
                .size(12),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .on_press(Message::ToggleFavoriteArtist(profile.to_favorite()))
        .padding([8, 16])
        .style(if is_fav_artist {
            theme::primary_button
        } else {
            theme::pill_subtle_button
        }),
    );

    action_row = action_row.push(
        button(
            row![
                widgets::icon(IconKind::ExternalLink, 12.0, theme::TEXT_SECONDARY),
                text("SoundCloud").size(12),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .on_press(Message::OpenExternalUrl(profile.permalink_url.clone()))
        .padding([8, 16])
        .style(theme::pill_subtle_button),
    );

    let mut seeds = Vec::new();
    for t in profile.popular_tracks.iter().chain(&profile.latest_tracks) {
        if !seeds.contains(&t.id) {
            seeds.push(t.id);
        }
        if seeds.len() == 5 {
            break;
        }
    }
    let related = row![
        button(text("Похожие исполнители").size(12))
            .on_press_maybe((!seeds.is_empty()).then_some(Message::Similar(
                seeds,
                Some((profile.id, profile.username.clone())),
                format!("Как {}", super::truncate_str(&profile.username, 22))
            )))
            .padding([7, 12])
            .style(theme::pill_subtle_button),
        button(
            text(
                if app.prefs.blocks_artist(Some(profile.id), &profile.username) {
                    "Снова рекомендовать"
                } else {
                    "Не рекомендовать артиста"
                }
            )
            .size(12)
        )
        .on_press(Message::BlockArtist(
            Some(profile.id),
            profile.username.clone()
        ))
        .padding([7, 12])
        .style(theme::pill_subtle_button)
    ]
    .spacing(8);
    let mut sections = column![hero_banner, action_row, related]
        .spacing(18)
        .width(Length::Fill)
        .padding(Padding {
            top: 0.0,
            right: 6.0,
            bottom: 16.0,
            left: 0.0,
        });

    // Section 1: "Популярные треки"
    let current_id = app.snapshot.current_track.as_ref().map(|t| t.id);
    if !profile.popular_tracks.is_empty() {
        let visible_count = if app.artist_show_all_popular {
            profile.popular_tracks.len()
        } else {
            profile.popular_tracks.len().min(5)
        };

        let mut pop_col = column![text("Популярные треки")
            .size(19)
            .font(BOLD_FONT)
            .color(theme::TEXT_PRIMARY)]
        .spacing(6)
        .width(Length::Fill);

        for (idx, track) in profile
            .popular_tracks
            .iter()
            .take(visible_count)
            .enumerate()
        {
            let is_current = current_id == Some(track.id);
            pop_col = pop_col.push(build_artist_track_row(
                app,
                idx + 1,
                track,
                is_current,
                Message::PlayArtistPopular(idx),
            ));
        }

        if profile.popular_tracks.len() > 5 {
            let more_label = if app.artist_show_all_popular {
                "Свернуть"
            } else {
                "Ещё"
            };
            pop_col = pop_col.push(
                button(text(more_label).size(12).font(BOLD_FONT))
                    .on_press(Message::ToggleArtistShowAllPopular)
                    .padding([6, 10])
                    .style(theme::artist_link_button),
            );
        }

        sections = sections.push(pop_col);
    }

    // Section 2: "Последние треки"
    if !profile.latest_tracks.is_empty() {
        let mut latest_col = column![text("Последние треки")
            .size(19)
            .font(BOLD_FONT)
            .color(theme::TEXT_PRIMARY)]
        .spacing(6)
        .width(Length::Fill);

        for (idx, track) in profile.latest_tracks.iter().take(20).enumerate() {
            let is_current = current_id == Some(track.id);
            latest_col = latest_col.push(build_artist_track_row(
                app,
                idx + 1,
                track,
                is_current,
                Message::PlayArtistLatest(idx),
            ));
        }

        sections = sections.push(latest_col);
    }

    if profile.popular_tracks.is_empty() && profile.latest_tracks.is_empty() {
        sections = sections.push(
            container(
                text("У этого исполнителя пока нет доступных треков.")
                    .size(13)
                    .color(theme::TEXT_MUTED),
            )
            .padding(20)
            .width(Length::Fill)
            .style(theme::card_box),
        );
    }

    widgets::smooth_scroll_area(
        scrollable(sections)
            .id(crate::main_scroll_id())
            .direction(theme::slim_v_direction())
            .on_scroll(Message::MainScrolled)
            .height(Length::Fill)
            .style(theme::dark_scrollable),
        Message::SmoothWheel,
    )
}

fn build_artist_track_row<'a>(
    app: &'a ScPulseUi,
    number: usize,
    track: &'a Track,
    is_current: bool,
    on_play: Message,
) -> Element<'a, Message> {
    let is_playing_this = is_current && app.snapshot.status == PlaybackStatus::Playing;

    let idx_cell: Element<'_, Message> = if is_current {
        container(widgets::icon(
            if is_playing_this {
                IconKind::Pause
            } else {
                IconKind::Play
            },
            12.0,
            theme::colors().accent_bright,
        ))
        .width(Length::Fixed(26.0))
        .align_x(Alignment::Center)
        .into()
    } else {
        container(text(number.to_string()).size(13).color(theme::TEXT_MUTED))
            .width(Length::Fixed(26.0))
            .align_x(Alignment::Center)
            .into()
    };

    let cover = widgets::track_cover(
        track.id,
        app.artwork_cache.get(&track.id),
        Length::Fixed(42.0),
        Length::Fixed(42.0),
        8.0,
    );

    let meta = column![
        super::metadata_text(truncate_str(&track.title, 42))
            .size(13)
            .color(if is_current {
                theme::colors().accent_bright
            } else {
                theme::TEXT_PRIMARY
            }),
        super::metadata_text(truncate_str(&track.artist, 34))
            .size(11)
            .color(theme::TEXT_MUTED),
    ]
    .spacing(2)
    .width(Length::Fill);

    let show_plays = app.window_width >= 780.0;
    let plays_text = track
        .playback_count
        .filter(|&c| c > 0)
        .map(format_number_spaced)
        .unwrap_or_default();

    let duration = text(track.duration_formatted())
        .size(12)
        .wrapping(text::Wrapping::None)
        .width(Length::Fixed(44.0))
        .color(theme::TEXT_MUTED);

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

    let mut r = row![idx_cell, cover, meta]
        .spacing(12)
        .align_y(Alignment::Center);

    if show_plays {
        r = r.push(
            container(
                text(plays_text)
                    .size(12)
                    .wrapping(text::Wrapping::None)
                    .color(theme::TEXT_MUTED),
            )
            .width(Length::Fixed(108.0))
            .align_x(Alignment::End),
        );
    }

    r = r.push(duration).push(heart_btn).push(
        button(text("•••").size(11))
            .padding(5)
            .on_press_with(move || Message::TrackMenu(Some(Box::new(track.clone()))))
            .style(theme::ghost_icon_button(false)),
    );

    button(r)
        .on_press(if is_current {
            Message::TogglePlayPause
        } else {
            on_play
        })
        .width(Length::Fill)
        .padding([7, 10])
        .style(theme::track_row_button(is_current))
        .into()
}
