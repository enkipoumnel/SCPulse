use super::truncate_str;
use crate::theme;
use crate::widgets::{self, IconKind};
use crate::{ActiveTab, Message, ScPulseUi};
use iced::font::{Font, Weight};
use iced::gradient;
use iced::widget::{
    button, column, container, horizontal_space, image, row, scrollable, stack, text,
    vertical_space,
};
use iced::{Alignment, Background, Border, Color, ContentFit, Element, Gradient, Length, Padding, Radians};
use std::collections::HashMap;
use std::sync::OnceLock;

const BOLD_FONT: Font = Font {
    weight: Weight::Bold,
    ..Font::DEFAULT
};

fn cover_handle(idx: usize) -> image::Handle {
    static HANDLES: OnceLock<[image::Handle; 16]> = OnceLock::new();
    let arr = HANDLES.get_or_init(|| {
        [
            image::Handle::from_bytes(include_bytes!("../../assets/genres/mood_gaming.jpg").as_slice()),
            image::Handle::from_bytes(include_bytes!("../../assets/genres/mood_night.jpg").as_slice()),
            image::Handle::from_bytes(include_bytes!("../../assets/genres/mood_workout.jpg").as_slice()),
            image::Handle::from_bytes(include_bytes!("../../assets/genres/mood_focus.jpg").as_slice()),
            image::Handle::from_bytes(include_bytes!("../../assets/genres/genre_phonk.jpg").as_slice()),
            image::Handle::from_bytes(include_bytes!("../../assets/genres/genre_hiphop.jpg").as_slice()),
            image::Handle::from_bytes(include_bytes!("../../assets/genres/genre_rusrap.jpg").as_slice()),
            image::Handle::from_bytes(include_bytes!("../../assets/genres/genre_hyperpop.jpg").as_slice()),
            image::Handle::from_bytes(include_bytes!("../../assets/genres/genre_edm.jpg").as_slice()),
            image::Handle::from_bytes(include_bytes!("../../assets/genres/genre_dnb.jpg").as_slice()),
            image::Handle::from_bytes(include_bytes!("../../assets/genres/genre_rock.jpg").as_slice()),
            image::Handle::from_bytes(include_bytes!("../../assets/genres/genre_lofi.jpg").as_slice()),
            image::Handle::from_bytes(include_bytes!("../../assets/genres/genre_synthwave.jpg").as_slice()),
            image::Handle::from_bytes(include_bytes!("../../assets/genres/genre_techno.jpg").as_slice()),
            image::Handle::from_bytes(include_bytes!("../../assets/genres/genre_rnb.jpg").as_slice()),
            image::Handle::from_bytes(include_bytes!("../../assets/genres/genre_ambient.jpg").as_slice()),
        ]
    });
    arr[idx % arr.len()].clone()
}

struct GenreMix {
    title: &'static str,
    subtitle: &'static str,
    query: &'static str,
    cover_idx: usize,
}

const MOOD_MIXES: &[GenreMix] = &[
    GenreMix {
        title: "Для каток",
        subtitle: "Phonk, Trap, Bass — буст на ФПС",
        query: "phonk drift gaming montage trap",
        cover_idx: 0,
    },
    GenreMix {
        title: "Ночной вайб",
        subtitle: "Атмосферный клауд-рэп и чилл",
        query: "cloud rap night vibe atmospheric chill",
        cover_idx: 1,
    },
    GenreMix {
        title: "Энергия и зал",
        subtitle: "Hardstyle, агрессивный рэп, драйв",
        query: "hardstyle gym workout aggressive phonk",
        cover_idx: 2,
    },
    GenreMix {
        title: "Фокус и работа",
        subtitle: "Lo-Fi, эмбиент и спокойный бит",
        query: "lofi beats study focus chillhop",
        cover_idx: 3,
    },
];

const GENRE_MIXES: &[GenreMix] = &[
    GenreMix {
        title: "Phonk & Drift",
        subtitle: "Brazilian, Memphis, Drift",
        query: "drift phonk brazilian phonk",
        cover_idx: 4,
    },
    GenreMix {
        title: "Hip-Hop & Trap",
        subtitle: "Свежий трэп и хип-хоп",
        query: "trap hip hop 2025",
        cover_idx: 5,
    },
    GenreMix {
        title: "Русский рэп",
        subtitle: "Новинки и хиты сцены",
        query: "русский рэп новинки",
        cover_idx: 6,
    },
    GenreMix {
        title: "Hyperpop & Glitch",
        subtitle: "Hyperpop, Sigilkore, Digicore",
        query: "hyperpop glitchcore digicore",
        cover_idx: 7,
    },
    GenreMix {
        title: "Electronic & EDM",
        subtitle: "House, Bass, Club",
        query: "electronic edm bass house",
        cover_idx: 8,
    },
    GenreMix {
        title: "Drum & Bass",
        subtitle: "Liquid, Neurofunk, Jump Up",
        query: "drum and bass liquid dnb",
        cover_idx: 9,
    },
    GenreMix {
        title: "Rock & Post-Punk",
        subtitle: "Пост-панк, инди, альт-рок",
        query: "russian post punk indie rock",
        cover_idx: 10,
    },
    GenreMix {
        title: "Lo-Fi & Chillhop",
        subtitle: "Тёплый бит на фон",
        query: "lofi chillhop jazzhop",
        cover_idx: 11,
    },
    GenreMix {
        title: "Synthwave & Retro",
        subtitle: "Неон 80-х и Darksynth",
        query: "synthwave retrowave darksynth",
        cover_idx: 12,
    },
    GenreMix {
        title: "Techno & Hardstyle",
        subtitle: "Рейв, Rawstyle, Hard Techno",
        query: "hard techno hardstyle rave",
        cover_idx: 13,
    },
    GenreMix {
        title: "Dark R&B & Soul",
        subtitle: "Мягкий вокал и ночной грув",
        query: "dark rnb chill soul",
        cover_idx: 14,
    },
    GenreMix {
        title: "Ambient & OST",
        subtitle: "Космос, саундтреки, релакс",
        query: "ambient atmospheric soundtrack",
        cover_idx: 15,
    },
];

pub(super) fn build_for_you_hub_view(app: &ScPulseUi) -> Element<'_, Message> {
    let top_row = row![
        button(text("← Главная").size(12))
            .on_press(Message::SelectTab(ActiveTab::Home))
            .padding([6, 14])
            .style(theme::pill_subtle_button),
        column![
            text("Для вас")
                .size(22)
                .font(BOLD_FONT)
                .color(theme::TEXT_PRIMARY),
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

    // Quick personal specials: Моя волна + Забытые хиты + Микс дня
    let wave_sample = app
        .wave_tracks
        .first()
        .or_else(|| app.liked_tracks.first());
    let forgotten_sample = app.liked_tracks.last();
    let mix_sample = app
        .liked_tracks
        .get(app.liked_tracks.len() / 3)
        .or_else(|| app.liked_tracks.first());

    let specials = row![
        special_action_card(
            app,
            IconKind::Stream,
            "Моя волна",
            "Бесконечный поток по твоим лайкам",
            wave_sample,
            0,
            Message::StartMyWave(false),
        ),
        special_action_card(
            app,
            IconKind::History,
            "Забытые хиты",
            "Старые треки из твоего Избранного",
            forgotten_sample,
            2,
            Message::PlayForgottenLikes,
        ),
        special_action_card(
            app,
            IconKind::Shuffle,
            "Микс дня",
            "Случайная подборка из твоих лайков",
            mix_sample,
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

    // Auto-discovered Top Artists from user's likes & listening history (deterministic order!)
    let top_artists = compute_top_artists(app);
    if !top_artists.is_empty() {
        let mut artist_row = row![].spacing(10).width(Length::Fill);
        for (artist_name, artist_id, track_count, sample_track_id, sample_permalink) in top_artists {
            // Prefer real SoundCloud artist avatar if synced, else fallback to their track cover
            let fav_avatar = artist_id
                .and_then(|aid| app.artist_avatar_for(aid))
                .or_else(|| {
                    app.favorite_artists
                        .iter()
                        .find(|a| a.username.eq_ignore_ascii_case(&artist_name))
                        .and_then(|a| app.artist_avatar_for(a.id))
                });
            let art_handle = fav_avatar.or_else(|| app.artwork_cache.get(&sample_track_id));

            let thumb = widgets::track_cover(
                sample_track_id,
                art_handle,
                Length::Fixed(54.0),
                Length::Fixed(54.0),
                27.0,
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
            .direction(theme::slim_v_direction())
            .on_scroll(Message::MainScrolled)
            .height(Length::Fill)
            .style(theme::dark_scrollable),
        Message::SmoothWheel,
    )
}

fn special_action_card<'a>(
    app: &'a ScPulseUi,
    icon_kind: IconKind,
    title: &'a str,
    subtitle: &'a str,
    sample_track: Option<&'a scpulse_core::Track>,
    palette: u8,
    msg: Message,
) -> Element<'a, Message> {
    let thumb = widgets::track_cover(
        sample_track.map(|t| t.id).unwrap_or((palette as u64 + 1) * 29),
        sample_track.and_then(|t| app.artwork_cache.get(&t.id)),
        Length::Fixed(52.0),
        Length::Fixed(52.0),
        10.0,
    );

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

    let title_row = row![
        widgets::icon(icon_kind, 14.0, theme::ACCENT_BRIGHT),
        text(title)
            .size(15)
            .font(BOLD_FONT)
            .color(theme::TEXT_PRIMARY),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    let body = row![
        thumb,
        column![
            title_row,
            text(subtitle).size(11).color(theme::TEXT_SECONDARY),
        ]
        .spacing(4)
        .width(Length::Fill),
        play_badge,
    ]
    .spacing(12)
    .align_y(Alignment::Center)
    .padding(14)
    .width(Length::Fill)
    .height(Length::Fill);

    button(body)
        .on_press(msg)
        .width(Length::FillPortion(1))
        .height(Length::Fixed(86.0))
        .padding(0)
        .style(theme::mix_card_button(palette))
        .into()
}

fn build_mix_grid(mixes: &'static [GenreMix], cols: usize) -> Element<'static, Message> {
    let mut grid = column![].spacing(10).width(Length::Fill);
    for chunk in mixes.chunks(cols) {
        let mut r = row![].spacing(10).width(Length::Fill);
        for mix in chunk {
            let bg_photo = image(cover_handle(mix.cover_idx))
                .width(Length::Fill)
                .height(Length::Fill)
                .content_fit(ContentFit::Fill);

            let play_badge = container(widgets::icon(IconKind::Play, 10.0, theme::TEXT_PRIMARY))
                .width(Length::Fixed(28.0))
                .height(Length::Fixed(28.0))
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .style(|_| container::Style {
                    background: Some(Background::Color(Color::from_rgba(181.0 / 255.0, 137.0 / 255.0, 1.0, 0.30))),
                    border: Border {
                        color: Color::from_rgba(1.0, 1.0, 1.0, 0.35),
                        width: 1.0,
                        radius: 999.0.into(),
                    },
                    ..Default::default()
                });

            let overlay_fg = container(
                column![
                    vertical_space(),
                    row![
                        column![
                            text(mix.title)
                                .size(14)
                                .font(BOLD_FONT)
                                .color(Color::WHITE),
                            text(mix.subtitle)
                                .size(11)
                                .color(Color::from_rgba(235.0 / 255.0, 228.0 / 255.0, 252.0 / 255.0, 0.88)),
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
                .height(Length::Fill),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| {
                let scrim = gradient::Linear::new(Radians(std::f32::consts::PI))
                    .add_stop(0.0, Color::from_rgba(16.0 / 255.0, 10.0 / 255.0, 32.0 / 255.0, 0.18))
                    .add_stop(0.55, Color::from_rgba(16.0 / 255.0, 10.0 / 255.0, 32.0 / 255.0, 0.56))
                    .add_stop(1.0, Color::from_rgba(14.0 / 255.0, 9.0 / 255.0, 28.0 / 255.0, 0.90));
                container::Style {
                    background: Some(Background::Gradient(Gradient::Linear(scrim))),
                    border: Border {
                        color: Color::from_rgba(181.0 / 255.0, 137.0 / 255.0, 1.0, 0.24),
                        width: 1.0,
                        radius: 12.0.into(),
                    },
                    ..Default::default()
                }
            });

            let card_visual = stack![bg_photo, overlay_fg]
                .width(Length::Fill)
                .height(Length::Fill);

            r = r.push(
                button(card_visual)
                    .on_press(Message::PlayGenreMix {
                        title: mix.title.to_string(),
                        query: mix.query.to_string(),
                    })
                    .width(Length::FillPortion(1))
                    .height(Length::Fixed(104.0))
                    .padding(0)
                    .style(theme::track_row_button(false)),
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
    // Deterministic tie-breaker so artists with identical track counts never flicker/swap on redraw!
    list.sort_by(|a, b| {
        b.2.cmp(&a.2)
            .then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase()))
    });
    list.truncate(5);
    list
}
