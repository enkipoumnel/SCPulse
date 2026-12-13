use super::truncate_str;
use crate::theme;
use crate::widgets::{self, IconKind};
use crate::{ActiveTab, Message, ScPulseUi};
use iced::font::{Font, Weight};
use iced::widget::{
    button, column, container, horizontal_space, row, scrollable, text, vertical_space,
};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding};
use std::collections::HashMap;

const BOLD_FONT: Font = Font {
    weight: Weight::Bold,
    ..Font::DEFAULT
};

struct GenreMix {
    title: &'static str,
    subtitle: &'static str,
    query: &'static str,
    palette: u8,
}

const MOOD_MIXES: &[GenreMix] = &[
    GenreMix {
        title: "Для каток",
        subtitle: "Phonk, Trap, Bass — буст на ФПС",
        query: "phonk drift gaming montage trap",
        palette: 0,
    },
    GenreMix {
        title: "Ночной вайб",
        subtitle: "Атмосферный клауд-рэп и чилл",
        query: "cloud rap night vibe atmospheric chill",
        palette: 2,
    },
    GenreMix {
        title: "Энергия и зал",
        subtitle: "Hardstyle, агрессивный рэп, драйв",
        query: "hardstyle gym workout aggressive phonk",
        palette: 1,
    },
    GenreMix {
        title: "Фокус и работа",
        subtitle: "Lo-Fi, эмбиент и спокойный бит",
        query: "lofi beats study focus chillhop",
        palette: 3,
    },
];

const GENRE_MIXES: &[GenreMix] = &[
    GenreMix {
        title: "Phonk & Drift",
        subtitle: "Brazilian, Memphis, Drift",
        query: "drift phonk brazilian phonk",
        palette: 1,
    },
    GenreMix {
        title: "Hip-Hop & Trap",
        subtitle: "Свежий трэп и хип-хоп",
        query: "trap hip hop 2025",
        palette: 0,
    },
    GenreMix {
        title: "Русский рэп",
        subtitle: "Новинки и хиты сцены",
        query: "русский рэп новинки",
        palette: 3,
    },
    GenreMix {
        title: "Hyperpop & Glitch",
        subtitle: "Hyperpop, Sigilkore, Digicore",
        query: "hyperpop glitchcore digicore",
        palette: 2,
    },
    GenreMix {
        title: "Electronic & EDM",
        subtitle: "House, Bass, Club",
        query: "electronic edm bass house",
        palette: 0,
    },
    GenreMix {
        title: "Drum & Bass",
        subtitle: "Liquid, Neurofunk, Jump Up",
        query: "drum and bass liquid dnb",
        palette: 2,
    },
    GenreMix {
        title: "Rock & Post-Punk",
        subtitle: "Пост-панк, инди, альт-рок",
        query: "russian post punk indie rock",
        palette: 1,
    },
    GenreMix {
        title: "Lo-Fi & Chillhop",
        subtitle: "Тёплый бит на фон",
        query: "lofi chillhop jazzhop",
        palette: 3,
    },
    GenreMix {
        title: "Synthwave & Retro",
        subtitle: "Неон 80-х и Darksynth",
        query: "synthwave retrowave darksynth",
        palette: 0,
    },
    GenreMix {
        title: "Techno & Hardstyle",
        subtitle: "Рейв, Rawstyle, Hard Techno",
        query: "hard techno hardstyle rave",
        palette: 1,
    },
    GenreMix {
        title: "Dark R&B & Soul",
        subtitle: "Мягкий вокал и ночной грув",
        query: "dark rnb chill soul",
        palette: 2,
    },
    GenreMix {
        title: "Ambient & OST",
        subtitle: "Космос, саундтреки, релакс",
        query: "ambient atmospheric soundtrack",
        palette: 3,
    },
];

pub(super) fn build_for_you_hub_view(app: &ScPulseUi) -> Element<'_, Message> {
    let top_row = row![
        button(text("← Главная").size(12))
            .on_press(Message::SelectTab(ActiveTab::Home))
            .padding([6, 14])
            .style(theme::pill_subtle_button),
        column![
            text("Для вас").size(22).font(BOLD_FONT).color(theme::TEXT_PRIMARY),
            text("Персональные волны, подборки по настроению и жанровые плейлисты SoundCloud")
                .size(12)
                .color(theme::TEXT_MUTED),
        ]
        .spacing(2),
        horizontal_space(),
    ]
    .spacing(14)
    .align_y(Alignment::Center)
    .width(Length::Fill);

    // Quick personal specials: Моя волна + Забытые хиты + Любимый микс
    let specials = row![
        special_action_card(
            "✦ Моя волна",
            "Бесконечный поток по твоим лайкам",
            0,
            Message::StartMyWave(false),
        ),
        special_action_card(
            "⏳ Забытые хиты",
            "Старые треки из твоего Избранного",
            2,
            Message::PlayForgottenLikes,
        ),
        special_action_card(
            "🎲 Микс дня",
            "Случайная подборка из твоих лайков",
            1,
            Message::PlayMixCard(0),
        ),
    ]
    .spacing(12)
    .width(Length::Fill);

    // Mood mixes section
    let mood_cols = if app.window_width >= 1040.0 { 4 } else { 2 };
    let mood_grid = build_mix_grid(MOOD_MIXES, mood_cols);
    let moods_section = column![
        text("Под настроение и занятия")
            .size(17)
            .font(BOLD_FONT)
            .color(theme::TEXT_PRIMARY),
        mood_grid,
    ]
    .spacing(10)
    .width(Length::Fill);

    // 12 Genre playlists section
    let genre_cols = if app.window_width >= 1220.0 {
        4
    } else if app.window_width >= 900.0 {
        3
    } else {
        2
    };
    let genre_grid = build_mix_grid(GENRE_MIXES, genre_cols);
    let genres_section = column![
        text("Плейлисты по жанрам")
            .size(17)
            .font(BOLD_FONT)
            .color(theme::TEXT_PRIMARY),
        genre_grid,
    ]
    .spacing(10)
    .width(Length::Fill);

    let mut content = column![top_row, specials, moods_section, genres_section]
        .spacing(22)
        .width(Length::Fill)
        .padding(Padding {
            top: 0.0,
            right: 6.0,
            bottom: 20.0,
            left: 0.0,
        });

    // Auto-discovered Top Artists from user's likes & listening history
    let top_artists = compute_top_artists(app);
    if !top_artists.is_empty() {
        let mut artist_row = row![].spacing(10).width(Length::Fill);
        for (artist_name, artist_id, track_count, sample_track_id, sample_permalink) in top_artists {
            let thumb = widgets::track_cover(
                sample_track_id,
                app.artwork_cache.get(&sample_track_id),
                Length::Fixed(52.0),
                Length::Fixed(52.0),
                26.0,
            );
            let card = button(
                column![
                    thumb,
                    text(truncate_str(&artist_name, 16))
                        .size(12)
                        .font(BOLD_FONT)
                        .color(theme::TEXT_PRIMARY),
                    text(format!("{track_count} треков"))
                        .size(10)
                        .color(theme::TEXT_MUTED),
                ]
                .spacing(5)
                .align_x(Alignment::Center)
                .width(Length::Fill),
            )
            .on_press(Message::OpenArtist {
                artist_id,
                artist_name,
                track_permalink_url: Some(sample_permalink),
            })
            .padding(12)
            .width(Length::FillPortion(1))
            .style(theme::track_row_button(false));
            artist_row = artist_row.push(card);
        }

        content = content.push(
            column![
                text("Твои частые артисты")
                    .size(17)
                    .font(BOLD_FONT)
                    .color(theme::TEXT_PRIMARY),
                artist_row,
            ]
            .spacing(10)
            .width(Length::Fill),
        );
    }

    widgets::smooth_scroll_area(
        scrollable(content)
            .id(crate::main_scroll_id())
            .on_scroll(Message::MainScrolled)
            .height(Length::Fill)
            .style(theme::dark_scrollable),
        Message::SmoothWheel,
    )
}

fn special_action_card<'a>(
    title: &'a str,
    subtitle: &'a str,
    palette: u8,
    msg: Message,
) -> Element<'a, Message> {
    let play_badge = container(widgets::icon(IconKind::Play, 12.0, theme::TEXT_PRIMARY))
        .width(Length::Fixed(32.0))
        .height(Length::Fixed(32.0))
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

    let body = column![
        text(title).size(15).font(BOLD_FONT).color(theme::TEXT_PRIMARY),
        vertical_space(),
        row![
            text(subtitle)
                .size(11)
                .color(theme::TEXT_SECONDARY)
                .width(Length::Fill),
            play_badge,
        ]
        .spacing(8)
        .align_y(Alignment::End),
    ]
    .spacing(6)
    .padding(14)
    .width(Length::Fill)
    .height(Length::Fill);

    button(body)
        .on_press(msg)
        .width(Length::FillPortion(1))
        .height(Length::Fixed(96.0))
        .padding(0)
        .style(theme::mix_card_button(palette))
        .into()
}

fn build_mix_grid(mixes: &'static [GenreMix], cols: usize) -> Element<'static, Message> {
    let mut grid = column![].spacing(10).width(Length::Fill);
    for chunk in mixes.chunks(cols) {
        let mut r = row![].spacing(10).width(Length::Fill);
        for mix in chunk {
            let play_badge = container(widgets::icon(IconKind::Play, 10.0, theme::TEXT_PRIMARY))
                .width(Length::Fixed(28.0))
                .height(Length::Fixed(28.0))
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .style(|_| container::Style {
                    background: Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.14))),
                    border: Border {
                        color: Color::from_rgba(1.0, 1.0, 1.0, 0.22),
                        width: 1.0,
                        radius: 999.0.into(),
                    },
                    ..Default::default()
                });

            let body = column![
                vertical_space(),
                row![
                    column![
                        text(mix.title)
                            .size(14)
                            .font(BOLD_FONT)
                            .color(theme::TEXT_PRIMARY),
                        text(mix.subtitle).size(11).color(theme::TEXT_SECONDARY),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                    play_badge,
                ]
                .spacing(6)
                .align_y(Alignment::End),
            ]
            .padding(12)
            .width(Length::Fill)
            .height(Length::Fill);

            r = r.push(
                button(body)
                    .on_press(Message::PlayGenreMix {
                        title: mix.title.to_string(),
                        query: mix.query.to_string(),
                    })
                    .width(Length::FillPortion(1))
                    .height(Length::Fixed(92.0))
                    .padding(0)
                    .style(theme::mix_card_button(mix.palette)),
            );
        }
        for _ in chunk.len()..cols {
            r = r.push(horizontal_space().width(Length::FillPortion(1)));
        }
        grid = grid.push(r);
    }
    grid.into()
}

fn compute_top_artists(app: &ScPulseUi) -> Vec<(String, Option<u64>, usize, u64, String)> {
    let mut counts: HashMap<String, (String, Option<u64>, usize, u64, String)> = HashMap::new();
    for track in app.liked_tracks.iter().chain(app.history_tracks.iter()) {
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
    list.sort_by(|a, b| b.2.cmp(&a.2));
    list.truncate(5);
    list
}
