use crate::theme;
use crate::widgets::{self, IconKind};
use crate::{Message, ScPulseUi};
use iced::widget::{
    button, column, container, horizontal_space, image, mouse_area, row, stack, text, tooltip,
};
use iced::{Alignment, ContentFit, Element, Length, Padding};
use std::sync::OnceLock;

mod artist;
mod artists;
mod center;
mod equalizer;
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
use equalizer::*;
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

fn titlebar_icon_handle() -> image::Handle {
    static HANDLE: OnceLock<image::Handle> = OnceLock::new();
    HANDLE
        .get_or_init(|| {
            let sz = scpulse_core::icon::ICON_SIZE as u32;
            image::Handle::from_rgba(sz, sz, scpulse_core::icon::icon_rgba())
        })
        .clone()
}

fn build_title_bar(app: &ScPulseUi) -> Element<'_, Message> {
    let app_icon = image(titlebar_icon_handle())
        .width(Length::Fixed(18.0))
        .height(Length::Fixed(18.0))
        .content_fit(ContentFit::Fill);

    let track_suffix = match &app.snapshot.current_track {
        Some(t) => format!(
            "  •  {} — {}",
            truncate_str(&t.artist, 24),
            truncate_str(&t.title, 36)
        ),
        None => String::new(),
    };

    let drag_region = mouse_area(
        container(
            row![
                app_icon,
                text("SCPulse").size(12).color(theme::TEXT_PRIMARY),
                text(track_suffix).size(11).color(theme::TEXT_MUTED),
                horizontal_space(),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Length::Fill),
        )
        .padding(Padding {
            top: 0.0,
            right: 8.0,
            bottom: 0.0,
            left: 12.0,
        })
        .width(Length::Fill)
        .height(Length::Fixed(34.0))
        .align_y(Alignment::Center),
    )
    .on_press(Message::DragWindow);

    let min_btn = button(
        container(widgets::icon(
            IconKind::WinMinimize,
            13.0,
            theme::TEXT_SECONDARY,
        ))
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center),
    )
    .on_press(Message::MinimizeWindow)
    .width(Length::Fixed(36.0))
    .height(Length::Fixed(26.0))
    .padding(0)
    .style(theme::window_control_button(false));

    let max_btn = button(
        container(widgets::icon(
            IconKind::WinMaximize,
            12.0,
            theme::TEXT_SECONDARY,
        ))
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center),
    )
    .on_press(Message::ToggleMaximizeWindow)
    .width(Length::Fixed(36.0))
    .height(Length::Fixed(26.0))
    .padding(0)
    .style(theme::window_control_button(false));

    let close_btn = button(
        container(widgets::icon(IconKind::Close, 12.0, theme::TEXT_SECONDARY))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .on_press(Message::CloseWindow)
    .width(Length::Fixed(38.0))
    .height(Length::Fixed(26.0))
    .padding(0)
    .style(theme::window_control_button(true));

    let winter_active = app.config.winter_mode;
    let winter_btn = tip(
        button(
            container(widgets::icon(
                IconKind::Snowflake,
                14.0,
                if winter_active {
                    iced::Color::from_rgb(125.0 / 255.0, 211.0 / 255.0, 252.0 / 255.0)
                } else {
                    theme::TEXT_MUTED
                },
            ))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
        )
        .on_press(Message::ToggleWinterMode(!winter_active))
        .width(Length::Fixed(32.0))
        .height(Length::Fixed(26.0))
        .padding(0)
        .style(theme::window_control_button(false)),
        if winter_active {
            "Зимний стиль: Вкл (выключить снег)"
        } else {
            "Включить зимний стиль со снегом"
        },
    );

    let mut controls = row![].spacing(4).align_y(Alignment::Center).padding(Padding {
        top: 0.0,
        right: 8.0,
        bottom: 0.0,
        left: 4.0,
    });
    if let Some((ref tag, ref url)) = app.available_update {
        controls = controls.push(tip(
            button(
                text(format!("Обновление {tag}"))
                    .size(11)
                    .color(theme::ACCENT_BRIGHT),
            )
            .on_press(Message::OpenExternalUrl(url.clone()))
            .padding([4, 9])
            .style(theme::pill_subtle_button),
            "Открыть страницу релиза на GitHub",
        ));
    }
    controls = controls
        .push(winter_btn)
        .push(min_btn)
        .push(max_btn)
        .push(close_btn);

    row![drag_region, controls]
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .height(Length::Fixed(34.0))
        .into()
}

pub fn build_main_view(app: &ScPulseUi) -> Element<'_, Message> {
    let title_bar = build_title_bar(app);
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

    let body = column![workspace, player_bar]
        .spacing(10)
        .padding(Padding {
            top: 2.0,
            right: 10.0,
            bottom: 10.0,
            left: 10.0,
        })
        .width(Length::Fill)
        .height(Length::Fill);

    let root = column![title_bar, body]
        .spacing(0)
        .width(Length::Fill)
        .height(Length::Fill);

    let root_container = container(root)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(if app.config.winter_mode {
            theme::app_root_winter
        } else {
            theme::app_root
        });

    if app.config.winter_mode {
        stack![root_container, widgets::snow_overlay(app.bg_time)]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    } else {
        root_container.into()
    }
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
