use crate::theme;
use crate::widgets::{self, IconKind};
use crate::{ActiveTab, Message, ScPulseUi};
use iced::widget::{button, column, container, horizontal_space, row, scrollable, text};
use iced::{Alignment, Element, Length};

pub(super) fn build_playlists_view(app: &ScPulseUi) -> Element<'_, Message> {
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
            let cover = widgets::track_cover(
                pl.id,
                pl.tracks.first().and_then(|t| app.artwork_cache.get(&t.id)),
                Length::Fixed(46.0),
                Length::Fixed(46.0),
                10.0,
            );
            let item = row![
                cover,
                column![
                    super::metadata_text(&pl.title)
                        .size(14)
                        .color(theme::TEXT_PRIMARY),
                    super::metadata_text(format!("{} • {} треков", pl.author, pl.track_count))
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
        widgets::smooth_scroll_area(
            scrollable(list)
                .id(crate::main_scroll_id())
                .direction(theme::slim_v_direction())
                .on_scroll(Message::MainScrolled)
                .height(Length::Fill)
                .style(theme::dark_scrollable),
            Message::SmoothWheel,
        )
    ]
    .spacing(12)
    .height(Length::Fill)
    .into()
}

// ── Right Contextual Panel (Now Playing + Очередь / Live Lyrics + Статус) ────
