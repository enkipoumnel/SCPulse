use crate::theme;
use crate::{Message, ScPulseUi};
use iced::widget::{column, container, row, text, tooltip};
use iced::{Element, Length};

mod artist;
mod artists;
mod center;
mod for_you;
mod fullscreen;
mod home;
mod player_bar;
mod playlists;
mod right_panel;
mod settings;
mod sidebar;
mod track_list;
use artist::*;
use artists::*;
use center::*;
use for_you::*;
use fullscreen::*;
use home::*;
use player_bar::*;
use playlists::*;
use right_panel::*;
use settings::*;
use sidebar::*;
use track_list::*;

pub(crate) const PAGE_SIZE: usize = 25;

pub(super) fn tip<'a>(
    content: impl Into<Element<'a, Message>>,
    label: &'a str,
) -> Element<'a, Message> {
    tooltip(
        content,
        container(text(label).size(11).color(theme::TEXT_PRIMARY))
            .padding([5, 9])
            .style(theme::tooltip_box),
        tooltip::Position::Top,
    )
    .gap(6)
    .into()
}

pub fn build_main_view(app: &ScPulseUi) -> Element<'_, Message> {
    let player_bar = build_player_bar(app);
    let show_right = app.show_right_panel && app.window_width >= 1120.0;

    let workspace: Element<'_, Message> = if app.fullscreen_player {
        build_fullscreen_player(app)
    } else {
        let sidebar = build_sidebar(app);
        let center = build_center_area(app);

        let main_shell = container(row![sidebar, center].height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(theme::main_shell_box);

        if show_right {
            let right_panel = build_right_panel(app);
            row![main_shell, right_panel]
                .spacing(10)
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        } else {
            main_shell.into()
        }
    };

    let root = column![workspace, player_bar]
        .spacing(10)
        .padding(10)
        .width(Length::Fill)
        .height(Length::Fill);

    container(root)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(theme::app_root)
        .into()
}

// ── Left Sidebar ─────────────────────────────────────────────────────────────

pub(super) fn open_artist_msg(track: &scpulse_core::Track) -> Message {
    Message::OpenArtist {
        artist_id: track.artist_id,
        artist_name: track.artist.clone(),
        track_permalink_url: Some(track.permalink_url.clone()),
    }
}

pub(super) fn truncate_str(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}
