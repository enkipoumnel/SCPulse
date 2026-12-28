use super::truncate_str;
use super::BOLD;
use crate::theme;
use crate::widgets::{self, IconKind};
use crate::{ActiveTab, Message, ScPulseUi};
use iced::widget::{
    button, column, container, horizontal_space, image, row, scrollable, stack, text,
    vertical_space,
};
use iced::{Alignment, Background, Border, Element, Length, Padding};
use std::collections::HashMap;

struct GenreMix {
    title: &'static str,
    subtitle: &'static str,
    query: &'static str,
    cover_idx: usize,
}

const MOOD_MIXES: &[GenreMix] = &[
    GenreMix {
        title: "Для игры",
        subtitle: "Фонк и трэп",
        query: "drift phonk",
        cover_idx: 0,
    },
    GenreMix {
        title: "После полуночи",
        subtitle: "Клауд-рэп и чилл",
        query: "night chill",
        cover_idx: 1,
    },
    GenreMix {
        title: "Тренировка",
        subtitle: "Хардстайл и рэп",
        query: "hardstyle gym",
        cover_idx: 2,
    },
    GenreMix {
        title: "В фокусе",
        subtitle: "Lo-Fi и эмбиент",
        query: "lofi study",
        cover_idx: 3,
    },
];

const GENRE_MIXES: &[GenreMix] = &[
    GenreMix {
        title: "Phonk & Drift",
        subtitle: "Brazilian · Memphis",
        query: "brazilian phonk",
        cover_idx: 4,
    },
    GenreMix {
        title: "Hip-Hop & Trap",
        subtitle: "Трэп и хип-хоп",
        query: "trap",
        cover_idx: 5,
    },
    GenreMix {
        title: "Русский рэп",
        subtitle: "Новинки сцены",
        query: "русский рэп",
        cover_idx: 6,
    },
    GenreMix {
        title: "Hyperpop & Glitch",
        subtitle: "Sigilkore · Digicore",
        query: "hyperpop",
        cover_idx: 7,
    },
    GenreMix {
        title: "Electronic & EDM",
        subtitle: "House · Bass · Club",
        query: "bass house",
        cover_idx: 8,
    },
    GenreMix {
        title: "Drum & Bass",
        subtitle: "Liquid · Neurofunk",
        query: "drum and bass",
        cover_idx: 9,
    },
    GenreMix {
        title: "Rock & Post-Punk",
        subtitle: "Инди и альт-рок",
        query: "post punk",
        cover_idx: 10,
    },
    GenreMix {
        title: "Lo-Fi & Chillhop",
        subtitle: "Тёплый бит на фон",
        query: "lofi beats",
        cover_idx: 11,
    },
    GenreMix {
        title: "Synthwave & Retro",
        subtitle: "Ретро и дарксинт",
        query: "synthwave",
        cover_idx: 12,
    },
    GenreMix {
        title: "Techno & Hardstyle",
        subtitle: "Рейв и хард-техно",
        query: "hard techno",
        cover_idx: 13,
    },
    GenreMix {
        title: "Dark R&B & Soul",
        subtitle: "Вокал и грув",
        query: "dark rnb",
        cover_idx: 14,
    },
    GenreMix {
        title: "Ambient & OST",
        subtitle: "Саундтреки",
        query: "ambient",
        cover_idx: 15,
    },
];

pub(crate) fn mix_queries() -> impl Iterator<Item = &'static str> {
    MOOD_MIXES.iter().chain(GENRE_MIXES).map(|mix| mix.query)
}

fn backdrop(cover: Option<image::Handle>) -> Element<'static, Message> {
    let scrim = container(horizontal_space())
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_| {
            let shade = iced::gradient::Linear::new(iced::Radians(1.35))
                .add_stop(0., iced::Color::from_rgba(0.035, 0.038, 0.045, 0.91))
                .add_stop(0.51, iced::Color::from_rgba(0.035, 0.038, 0.045, 0.59))
                .add_stop(1., iced::Color::from_rgba(0.035, 0.038, 0.045, 0.16));
            container::Style {
                background: Some(Background::Gradient(iced::Gradient::Linear(shade))),
                ..Default::default()
            }
        });
    if let Some(cover) = cover {
        stack![
            image(cover)
                // Keep the blurred background inside the scroll viewport, as on Home.
                .content_fit(iced::ContentFit::Fill)
                .width(Length::Fill)
                .height(Length::Fill),
            scrim
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    } else {
        scrim.into()
    }
}

fn section(title: &'static str, count: usize) -> Element<'static, Message> {
    row![
        text(title).font(BOLD).size(17),
        container(text(count.to_string()).size(11).color(theme::TEXT_MUTED))
            .padding([2, 6])
            .style(theme::card_box),
        super::divider()
    ]
    .align_y(Alignment::Center)
    .spacing(9)
    .into()
}

fn card_style(theme: &iced::Theme, status: button::Status) -> button::Style {
    let mut style = theme::card_interactive_button(theme, status);
    if matches!(status, button::Status::Hovered | button::Status::Pressed) {
        style.background = Some(theme::colors().bg_surface_elevated.into());
        style.border.color = theme::colors().accent;
    }
    style.border.radius = 12.into();
    style
}

fn play_disc(lime: bool) -> Element<'static, Message> {
    container(widgets::icon(
        IconKind::Play,
        10.,
        if lime {
            theme::TEXT_ON_ACCENT
        } else {
            theme::TEXT_PRIMARY
        },
    ))
    .center_x(26)
    .center_y(26)
    .style(move |_| container::Style {
        background: Some(Background::Color(if lime {
            theme::colors().accent
        } else {
            theme::colors().bg_surface_active
        })),
        border: Border {
            radius: 99.into(),
            ..Default::default()
        },
        ..Default::default()
    })
    .into()
}

fn personal<'a>(
    app: &'a ScPulseUi,
    title: &'static str,
    subtitle: &'static str,
    track: Option<&scpulse_core::Track>,
    action: Message,
) -> Element<'a, Message> {
    let thumb = widgets::track_cover(
        track.map_or(0, |t| t.id),
        track.and_then(|t| app.artwork_cache.get(&t.id)),
        Length::Fixed(44.),
        Length::Fixed(44.),
        6.,
    );
    button(
        row![
            thumb,
            column![
                text(title).font(BOLD).size(14),
                text(subtitle).size(11).color(theme::TEXT_MUTED)
            ]
            .spacing(3)
            .width(Length::Fill),
            play_disc(false)
        ]
        .align_y(Alignment::Center)
        .spacing(10),
    )
    .width(Length::Fill)
    .padding(10)
    .style(card_style)
    .on_press(action)
    .into()
}

fn wave_card(app: &ScPulseUi) -> Element<'static, Message> {
    let cover = app
        .wave_tracks
        .first()
        .or_else(|| crate::playable_tracks(&app.liked_tracks).find(|t| app.prefs.allows(t)))
        .and_then(|t| app.artwork_cache.get(&t.id))
        .and_then(super::home::preview_backdrop);
    let background = backdrop(cover);
    let label = row![
        container(horizontal_space())
            .width(7)
            .height(7)
            .style(|_| container::Style {
                background: Some(theme::ORANGE.into()),
                border: Border {
                    radius: 9.into(),
                    ..Default::default()
                },
                ..Default::default()
            }),
        text("SCPULSE RADIO")
            .font(BOLD)
            .size(10)
            .color(theme::colors().accent)
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    let body = column![
        label,
        text("Моя волна").size(26).font(BOLD),
        text("По вашим лайкам")
            .size(12)
            .color(theme::TEXT_SECONDARY),
        vertical_space(),
        row![
            play_disc(true),
            text("Слушать")
                .font(BOLD)
                .size(12)
                .color(theme::colors().accent)
        ]
        .spacing(8)
        .align_y(Alignment::Center)
    ]
    .spacing(4)
    .padding(16)
    .height(Length::Fill);
    button(stack![background, body])
        .padding(1)
        .height(138)
        .width(Length::Fill)
        .on_press(Message::StartMyWave(false))
        .style(card_style)
        .into()
}

fn mix_card(app: &ScPulseUi, mix: &'static GenreMix) -> Element<'static, Message> {
    let mood = mix.cover_idx < 4;
    let artwork = backdrop(
        app.mix_covers
            .get(mix.query)
            .map(|(_, handle)| handle.clone()),
    );
    let mut label = column![]
        .spacing(4)
        .height(Length::Fill)
        .padding(if mood { 14 } else { 12 });
    if mood {
        label = label.push(play_disc(true)).push(vertical_space());
    } else {
        label = label.push(vertical_space());
    }
    label = label
        .push(text(mix.title).font(BOLD).size(if mood { 16 } else { 14 }))
        .push(text(mix.subtitle).size(11).color(theme::TEXT_SECONDARY));
    if !mood {
        label = label.push(vertical_space());
    }
    let action = Message::PlayGenreMix {
        title: mix.title.into(),
        query: mix.query.into(),
    };
    button(stack![artwork, label])
        .padding(1)
        .height(if mood { 126 } else { 86 })
        .width(Length::Fill)
        .style(card_style)
        .on_press(action)
        .into()
}

fn grid<'a>(items: Vec<Element<'a, Message>>, cols: usize) -> Element<'a, Message> {
    let mut rows = column![].spacing(10);
    let mut items = items.into_iter();
    while items.len() > 0 {
        let n = items.len().min(cols);
        let mut line = row![].spacing(10);
        for item in items.by_ref().take(n) {
            line = line.push(item);
        }
        for _ in n..cols {
            line = line.push(horizontal_space());
        }
        rows = rows.push(line.width(Length::Fill));
    }
    rows.width(Length::Fill).into()
}

pub(super) fn build_for_you_hub_view(app: &ScPulseUi) -> Element<'_, Message> {
    let width = app.window_width
        - if app.window_width < 980. { 188. } else { 208. }
        - if app.show_right_panel && app.window_width >= 1120. {
            288.
        } else {
            0.
        }
        - 48.;
    let header = row![
        text("Для вас").size(26).font(BOLD),
        horizontal_space(),
        button(text("←  Главная").size(12))
            .on_press(Message::SelectTab(ActiveTab::Home))
            .padding([6, 12])
            .style(theme::pill_subtle_button)
    ]
    .align_y(Alignment::Center);
    let mut liked = crate::playable_tracks(&app.liked_tracks).filter(|t| app.prefs.allows(t));
    let hits = liked.next_back();
    let daily = crate::playable_tracks(&app.liked_tracks).find(|t| app.prefs.allows(t));
    let shortcuts = column![
        personal(
            app,
            "Микс дня",
            "В случайном порядке",
            daily,
            Message::PlayMixCard(0)
        ),
        personal(
            app,
            "Забытые хиты",
            "Из избранного",
            hits,
            Message::PlayForgottenLikes
        )
    ]
    .spacing(10)
    .width(Length::Fill);
    let hero: Element<'_, Message> = if width >= 565. {
        row![wave_card(app), shortcuts].spacing(12).into()
    } else {
        column![wave_card(app), shortcuts].spacing(10).into()
    };
    let moods = if width >= 1020. { 4 } else { 2 };
    let genres = if width >= 960. {
        4
    } else if width >= 710. {
        3
    } else {
        2
    };
    let mixes = |data: &'static [GenreMix], cols: usize| {
        grid(data.iter().map(|m| mix_card(app, m)).collect(), cols)
    };
    let mut eras = vec![];
    for (name, query) in [
        ("Хиты 90-х", "90s greatest hits"),
        ("Нулевые", "2000s club hits"),
        ("Вспомнить 2010-е", "2010s throwback hits"),
        ("Ретро • диско", "80s disco classics"),
    ] {
        eras.push(
            button(text(name).size(13))
                .padding([12, 10])
                .width(Length::Fill)
                .style(theme::pill_subtle_button)
                .on_press(Message::PlayGenreMix {
                    title: name.into(),
                    query: query.into(),
                })
                .into(),
        );
    }
    let years = (2010..=scpulse_core::current_year())
        .rev()
        .map(|y| {
            button(text(y.to_string()).size(12))
                .padding(9)
                .width(Length::Fill)
                .style(theme::pill_subtle_button)
                .on_press(Message::PlayGenreMix {
                    title: format!("Хиты {y}"),
                    query: format!("{y} top hits"),
                })
                .into()
        })
        .collect();
    let mut content = column![
        header,
        hero,
        column![
            text("Машина времени").font(BOLD).size(18),
            text("Тематические волны из поиска SoundCloud")
                .size(12)
                .color(theme::TEXT_MUTED),
            grid(eras, moods),
            grid(years, if width > 670. { 8 } else { 5 })
        ]
        .spacing(10),
        column![
            section("По настроению", MOOD_MIXES.len()),
            mixes(MOOD_MIXES, moods)
        ]
        .spacing(12),
        column![
            section("Жанры", GENRE_MIXES.len()),
            mixes(GENRE_MIXES, genres)
        ]
        .spacing(12)
    ]
    .spacing(20)
    .width(Length::Fill)
    .padding(Padding {
        top: 0.,
        right: 6.,
        bottom: 24.,
        left: 0.,
    });
    let mut cards = Vec::new();
    for (name, id, count, sample, url) in top_artists(app).iter().cloned() {
        let handle = id
            .and_then(|a| app.artist_avatar_for(a))
            .or_else(|| {
                app.favorite_artists
                    .iter()
                    .find(|a| a.username.eq_ignore_ascii_case(&name))
                    .and_then(|a| app.artist_avatar_for(a.id))
            })
            .or_else(|| app.artwork_cache.get(&sample));
        let cover =
            widgets::track_cover(sample, handle, Length::Fixed(64.), Length::Fixed(64.), 8.);
        let label = super::metadata_text(truncate_str(&name, 14))
            .font(BOLD)
            .size(12);
        cards.push(
            button(
                column![
                    cover,
                    label,
                    text(format!("В библиотеке · {count}"))
                        .color(theme::TEXT_MUTED)
                        .size(10)
                ]
                .spacing(6)
                .width(Length::Fill)
                .align_x(Alignment::Center),
            )
            .on_press(Message::OpenArtist {
                artist_id: id,
                artist_name: name,
                track_permalink_url: Some(url),
            })
            .width(Length::Fill)
            .padding(12)
            .style(card_style)
            .into(),
        );
    }
    if !cards.is_empty() {
        content = content.push(
            column![
                section("Часто слушаете", cards.len()),
                grid(cards, if width >= 620. { 5 } else { 3 })
            ]
            .spacing(12),
        );
    }
    widgets::smooth_scroll_area(
        scrollable(content)
            .id(crate::main_scroll_id())
            .direction(theme::slim_v_direction())
            .on_scroll(Message::MainScrolled)
            .height(Length::Fill)
            .style(theme::dark_scrollable),
        Message::SmoothWheel,
    )
}

pub(crate) type ArtistSummary = (String, Option<u64>, usize, u64, String);
pub(crate) fn top_artists(app: &ScPulseUi) -> &[ArtistSummary] {
    app.top_artists.get_or_init(|| compute_top_artists(app))
}
fn compute_top_artists(app: &ScPulseUi) -> Vec<ArtistSummary> {
    let mut counts: HashMap<String, ArtistSummary> = HashMap::new();
    for track in app.liked_tracks.iter().chain(app.history_tracks.iter()) {
        if !app.prefs.allows(track) {
            continue;
        }
        let key = track.artist.trim().to_lowercase();
        if key.is_empty() || key == "unknown artist" {
            continue;
        }
        counts
            .entry(key)
            .and_modify(|e| {
                e.2 += 1;
                if e.1.is_none() {
                    e.1 = track.artist_id;
                }
            })
            .or_insert_with(|| {
                (
                    track.artist.clone(),
                    track.artist_id,
                    1,
                    track.id,
                    track.permalink_url.clone(),
                )
            });
    }
    let mut list: Vec<_> = counts.into_values().collect();
    // Deterministic tie-breaker so artists with identical track counts never flicker/swap on redraw!
    list.sort_by(|a, b| {
        b.2.cmp(&a.2)
            .then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase()))
    });
    list.truncate(5);
    list
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_mixes_have_a_distinct_search() {
        let mut queries = std::collections::HashSet::new();
        for (i, mix) in MOOD_MIXES.iter().chain(GENRE_MIXES).enumerate() {
            assert_eq!(mix.cover_idx, i);
            assert!(!mix.query.is_empty() && queries.insert(mix.query));
        }
        assert_eq!(queries.len(), 16);
    }
}
