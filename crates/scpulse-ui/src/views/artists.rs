use super::truncate_str;
use crate::theme;
use crate::widgets::{self, IconKind};
use crate::{Message, ScPulseUi};
use iced::font::{Font, Weight};
use iced::widget::{button, column, container, horizontal_space, row, scrollable, text};
use iced::{Alignment, Element, Length, Padding};
use scpulse_core::FavoriteArtist;

const BOLD_FONT: Font = Font {
    weight: Weight::Bold,
    ..Font::DEFAULT
};

fn format_followers_short(n: u64) -> String {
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
    } else if n > 0 {
        format!("{n} подписчиков")
    } else {
        "SoundCloud".to_string()
    }
}

pub(super) fn build_artists_view(app: &ScPulseUi) -> Element<'_, Message> {
    let header = row![
        column![
            text(format!(
                "Избранные артисты ({})",
                app.favorite_artists.len()
            ))
            .size(20)
            .font(BOLD_FONT)
            .color(theme::TEXT_PRIMARY),
            text("Ваши подписки SoundCloud и добавленные в избранное исполнители")
                .size(12)
                .color(theme::TEXT_MUTED),
        ]
        .spacing(4),
        horizontal_space(),
        button(
            row![
                widgets::icon(IconKind::Sync, 12.0, theme::TEXT_SECONDARY),
                text(if app.is_syncing {
                    "Синхронизация…"
                } else {
                    "Обновить подписки"
                })
                .size(12),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .on_press(Message::SyncAccount)
        .padding([7, 14])
        .style(theme::pill_subtle_button),
    ]
    .align_y(Alignment::Center)
    .width(Length::Fill);

    if app.favorite_artists.is_empty() {
        return column![
            header,
            container(
                column![
                    text("Список избранных артистов пока пуст")
                        .size(15)
                        .color(theme::TEXT_SECONDARY),
                    text("Нажмите на ник любого артиста и выберите «В избранное», или нажмите «Обновить подписки» чтобы загрузить подписки из SoundCloud.")
                        .size(12)
                        .color(theme::TEXT_MUTED),
                ]
                .spacing(6),
            )
            .padding(24)
            .width(Length::Fill)
            .style(theme::card_box),
        ]
        .spacing(16)
        .width(Length::Fill)
        .height(Length::Fill)
        .into();
    }

    let cols = if app.window_width >= 1340.0 {
        4
    } else if app.window_width >= 960.0 {
        3
    } else {
        2
    };

    let mut grid = column![].spacing(12).width(Length::Fill).padding(Padding {
        top: 0.0,
        right: 6.0,
        bottom: 16.0,
        left: 0.0,
    });

    for chunk in app.favorite_artists.chunks(cols) {
        let mut r = row![].spacing(12).width(Length::Fill);
        for artist in chunk {
            r = r.push(build_artist_card(app, artist));
        }
        for _ in chunk.len()..cols {
            r = r.push(horizontal_space().width(Length::Fill));
        }
        grid = grid.push(r);
    }

    column![
        header,
        widgets::smooth_scroll_area(
            scrollable(grid)
                .id(crate::main_scroll_id())
                .direction(theme::slim_v_direction())
                .on_scroll(Message::MainScrolled)
                .height(Length::Fill)
                .style(theme::dark_scrollable),
            Message::SmoothWheel,
        ),
    ]
    .spacing(14)
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn build_artist_card<'a>(app: &'a ScPulseUi, artist: &'a FavoriteArtist) -> Element<'a, Message> {
    let avatar = widgets::track_cover(
        artist.id,
        app.artist_avatar_for(artist.id),
        Length::Fixed(88.0),
        Length::Fixed(88.0),
        44.0,
    );

    let title_str = if artist.verified {
        format!("{} ✓", truncate_str(&artist.username, 18))
    } else {
        truncate_str(&artist.username, 20)
    };

    let heart_btn = button(widgets::icon(
        IconKind::HeartFilled,
        13.0,
        theme::colors().accent,
    ))
    .on_press(Message::ToggleFavoriteArtist(artist.clone()))
    .padding(5)
    .style(theme::ghost_icon_button(true));

    let card_body = column![
        row![horizontal_space(), heart_btn].width(Length::Fill),
        avatar,
        super::metadata_text(title_str)
            .size(14)
            .font(BOLD_FONT)
            .color(theme::TEXT_PRIMARY),
        text(format_followers_short(artist.followers_count))
            .size(11)
            .color(theme::TEXT_MUTED),
    ]
    .spacing(6)
    .align_x(Alignment::Center)
    .width(Length::Fill);

    button(card_body)
        .on_press(Message::OpenArtist {
            artist_id: Some(artist.id),
            artist_name: artist.username.clone(),
            track_permalink_url: Some(artist.permalink_url.clone()),
        })
        .padding(14)
        .width(Length::Fill)
        .style(theme::track_row_button(false))
        .into()
}
