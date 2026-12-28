use super::*;
use iced::widget::column;
use iced::widget::{opaque, progress_bar, scrollable, text_input, toggler};
use scpulse_core::{config::Palette, current_year, format_duration_ms, Period, Track};

fn chip<'a>(label: impl Into<String>, msg: Message, active: bool) -> Element<'a, Message> {
    button(text(label.into()).size(12))
        .padding([7, 11])
        .style(if active {
            theme::hero_cta_button
        } else {
            theme::pill_subtle_button
        })
        .on_press(msg)
        .into()
}
pub(crate) fn overlay(app: &ScPulseUi) -> Element<'_, Message> {
    let t = app.snapshot.current_track.as_ref();
    let id = t.map_or(0, |t| t.id);
    let duration = t.map_or(0, |t| t.duration_ms);
    let pos = app.display_position_ms.min(duration);
    let item = mouse_area(
        row![
            widgets::track_cover(
                id,
                app.hd_artwork_for(id),
                Length::Fixed(58.),
                Length::Fixed(58.),
                10.
            ),
            column![
                metadata_text(t.map_or_else(|| "SCPulse".into(), |t| truncate_str(&t.title, 25)))
                    .size(14)
                    .font(BOLD)
                    .wrapping(text::Wrapping::None),
                metadata_text(
                    t.map_or_else(|| "Плеер готов".into(), |t| truncate_str(&t.artist, 28))
                )
                .size(12)
                .color(theme::TEXT_MUTED)
                .wrapping(text::Wrapping::None),
                progress_bar(0.0..=duration.max(1) as f32, pos as f32)
                    .height(4)
                    .style(|_| iced::widget::progress_bar::Style {
                        background: theme::colors().bg_surface_active.into(),
                        bar: theme::colors().accent.into(),
                        border: iced::Border::default().rounded(2)
                    }),
                text(format!(
                    "{}  /  {}",
                    format_duration_ms(pos),
                    format_duration_ms(duration)
                ))
                .size(10)
                .color(theme::TEXT_MUTED)
            ]
            .spacing(4)
            .width(Length::Fill)
        ]
        .align_y(Alignment::Center)
        .spacing(10)
        .width(Length::Fill),
    )
    .on_press(Message::OverlayDrag)
    .interaction(iced::mouse::Interaction::Grab);
    let control = |icon, msg| {
        button(widgets::icon(icon, 13., theme::TEXT_PRIMARY))
            .padding(6)
            .style(theme::ghost_icon_button(false))
            .on_press(msg)
    };
    container(
        row![
            item,
            column![
                control(IconKind::Close, Message::Overlay),
                control(
                    if app.snapshot.status == scpulse_core::PlaybackStatus::Playing {
                        IconKind::Pause
                    } else {
                        IconKind::Play
                    },
                    Message::TogglePlayPause
                )
            ]
            .spacing(6)
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .center_y(Length::Fill)
    .width(Length::Fill)
    .padding(10)
    .style(theme::app_root)
    .into()
}

pub(super) fn menu<'a>(app: &'a ScPulseUi, t: &'a Track) -> Element<'a, Message> {
    let item = |label: &'static str, msg| {
        button(text(label).size(14))
            .on_press(msg)
            .padding(10)
            .width(Length::Fill)
            .style(theme::pill_subtle_button)
    };
    let panel = container(
        column![
            row![
                metadata_text(truncate_str(&t.title, 32))
                    .font(BOLD)
                    .size(16)
                    .width(Length::Fill),
                chip("×", Message::TrackMenu(None), false)
            ]
            .align_y(Alignment::Center),
            metadata_text(&t.artist).size(13).color(theme::TEXT_MUTED),
            item(
                "Похожие треки",
                Message::Similar(
                    vec![t.id],
                    None,
                    format!("Как «{}»", truncate_str(&t.title, 25))
                )
            ),
            item("Открыть артиста", open_artist_msg(t)),
            item(
                if app.prefs.tracks.contains_key(&t.id) {
                    "Снова рекомендовать трек"
                } else {
                    "Не рекомендовать трек"
                },
                Message::BlockTrack(t.id, t.title.clone())
            ),
            item(
                if app.prefs.blocks_artist(t.artist_id, &t.artist) {
                    "Снова рекомендовать артиста"
                } else {
                    "Не рекомендовать артиста"
                },
                Message::BlockArtist(t.artist_id, t.artist.clone())
            ),
            text("Исключения действуют в подборках и радио. Избранное остаётся без изменений.")
                .size(12)
                .color(theme::TEXT_MUTED)
        ]
        .spacing(9),
    )
    .width(350)
    .padding(20)
    .style(theme::card_box);
    opaque(
        mouse_area(
            container(opaque(panel))
                .center(Length::Fill)
                .style(|_| theme::surface(iced::Color::from_rgba(0., 0., 0., 0.68))),
        )
        .on_press(Message::TrackMenu(None)),
    )
}

pub(super) fn draggable<'a>(
    app: &ScPulseUi,
    list: Option<u64>,
    index: usize,
    id: u64,
    body: Element<'a, Message>,
) -> Element<'a, Message> {
    let target = app
        .drag
        .is_some_and(|(p, _, _, to)| p == list && to == index);
    let handle = mouse_area(
        container(text("≡").size(19).color(if target {
            theme::colors().accent
        } else {
            theme::TEXT_DIM
        }))
        .padding([9, 4]),
    )
    .interaction(iced::mouse::Interaction::Grab)
    .on_press(Message::DragStart(list, index, id));
    let row = container(row![handle, body].align_y(Alignment::Center))
        .width(Length::Fill)
        .style(move |_| {
            if target {
                theme::surface(theme::colors().accent_glow_bg)
            } else {
                Default::default()
            }
        });
    let area = mouse_area(row);
    if app.drag.is_some() {
        area.on_enter(Message::DragOver(list, index))
            .on_exit(Message::DragLeave(list, index))
            .into()
    } else {
        area.into()
    }
}

pub(super) fn settings(app: &ScPulseUi) -> Element<'_, Message> {
    let a = app.config.appearance;
    let preset = |name, p| chip(name, Message::Palette(p), a.palette == p);
    let mut col=column![
 text("Оформление").size(17).font(BOLD),
 row![preset("Pulse",Palette::Pulse),preset("AMOLED Black",Palette::Amoled),preset("Midnight Purple",Palette::Midnight)].spacing(6),
 row![preset("Frosted Blue",Palette::Frost),preset("Graphite",Palette::Graphite)].spacing(6),
 toggler(a.dynamic).label("Цвета всего приложения по обложке").on_toggle(Message::Dynamic).style(theme::accent_toggler),
 text("Свои цвета · фон и акцент в формате #RRGGBB").size(13),
 row![
 text_input("Фон",&app.background_input).on_input(|s|Message::ColorInput(false,s)).style(theme::dark_input).size(13).padding(8),
 text_input("Акцент",&app.accent_input).on_input(|s|Message::ColorInput(true,s)).style(theme::dark_input).size(13).padding(8),
 chip("Применить",Message::ApplyColors,true)
 ].spacing(8),
 text("Пустые поля берут цвет темы. Яркость корректируется для читаемости. Применение отключает цвет по обложке.").size(12).color(theme::TEXT_MUTED),
 toggler(app.config.karaoke).label("Караоке · подсвечивать слова при наличии меток").on_toggle(Message::Karaoke).style(theme::accent_toggler),
 row![chip(if app.overlay.is_some(){"Закрыть оверлей"}else{"Открыть оверлей"},Message::Overlay,false),chip(if app.snapshot.ducked{"Вернуть громкость"}else{"Приглушить до 10%"},Message::ToggleDuck,app.snapshot.ducked)].spacing(8)
 ].spacing(12);
    if cfg!(windows) {
        col=col.push(text("Разговор в Discord").size(16).font(BOLD))
 .push(text("Пока Discord использует микрофон, SCPulse проверяет уровни входящего и исходящего звука Discord в Windows. Без записи и передачи аудио. Другие звуки Discord тоже могут сработать.").size(12).color(theme::TEXT_MUTED))
 .push(toggler(app.config.discord_duck).label("Разрешаю определять активность и приглушать музыку").on_toggle(Message::ConsentDiscord).style(theme::accent_toggler));
    }
    let p = &app.prefs;
    if !p.tracks.is_empty() || !p.artists.is_empty() || !p.names.is_empty() {
        col = col.push(text("Исключения из рекомендаций").size(16).font(BOLD));
        for (&id, name) in &p.tracks {
            col = col.push(chip(
                format!("Вернуть трек · {name}"),
                Message::BlockTrack(id, name.clone()),
                false,
            ));
        }
        for (id, name) in p
            .artists
            .iter()
            .map(|(id, n)| (Some(*id), n))
            .chain(p.names.values().map(|n| (None, n)))
        {
            col = col.push(chip(
                format!("Вернуть артиста · {name}"),
                Message::BlockArtist(id, name.clone()),
                false,
            ));
        }
    }
    container(col)
        .padding(16)
        .width(Length::Fill)
        .style(theme::card_box)
        .into()
}

pub(super) fn stats(app: &ScPulseUi) -> Element<'_, Message> {
    let now = current_year();
    let period = app.period;
    let tab = |label, p| chip(label, Message::Period(p), period == p);
    let mut body = column![
        text("Статистика").font(BOLD).size(25),
        row![
            tab("День", Period::Day),
            tab("Неделя", Period::Week),
            tab("Месяц", Period::Month),
            tab("Год", Period::Year),
            chip(
                "Итоги года",
                Message::Period(Period::Report(now)),
                matches!(period, Period::Report(_))
            )
        ]
        .spacing(6)
    ]
    .spacing(14)
    .width(Length::Fill);
    if let Period::Report(y) = period {
        let mut years = row![
            chip(
                "←",
                Message::Period(Period::Report((y - 1).max(2000))),
                false
            ),
            text(format!("Ваш {y}"))
                .size(24)
                .font(BOLD)
                .color(theme::colors().accent)
        ]
        .spacing(12)
        .align_y(Alignment::Center);
        if y < now {
            years = years.push(chip("→", Message::Period(Period::Report(y + 1)), false))
        }
        body = body.push(years);
    }
    if let Some(data) = &app.report {
        if data.ms == 0 {
            body=body.push(text("За этот период пока нет прослушиваний. Время учитывается с первого запуска этой версии.").size(14).color(theme::TEXT_MUTED));
        } else {
            let mut card = column![
                text(format_duration_ms(data.ms))
                    .font(BOLD)
                    .size(38)
                    .color(theme::colors().accent),
                text(format!(
                    "Запусков {}   ·   Треков {}   ·   Дней с музыкой {}",
                    data.plays, data.unique, data.days
                ))
                .size(14),
                text(format!("Больше всего слушали {}", data.best_day))
                    .size(13)
                    .color(theme::TEXT_SECONDARY)
            ]
            .spacing(9)
            .width(Length::Fill);
            if matches!(period, Period::Report(_)) {
                if let Some((name, _)) = data.artists.first() {
                    card = card.push(
                        metadata_text(format!("Артист года  ·  {name}"))
                            .size(20)
                            .font(BOLD),
                    );
                }
                if let Some((name, _)) = data.tracks.first() {
                    card = card.push(metadata_text(format!("Трек года  ·  {name}")).size(15));
                }
                let max = data.months.iter().copied().max().unwrap_or(1).max(1);
                let mut bars = row![].spacing(5).align_y(Alignment::End);
                for (i, &ms) in data.months.iter().enumerate() {
                    let bar = container(horizontal_space())
                        .height(3. + 74. * ms as f32 / max as f32)
                        .style(move |_| {
                            theme::surface(if ms > 0 {
                                theme::colors().accent
                            } else {
                                theme::colors().bg_surface_active
                            })
                        });
                    bars = bars.push(
                        column![
                            bar,
                            text(format!("{:02}", i + 1))
                                .size(10)
                                .color(theme::TEXT_MUTED)
                        ]
                        .spacing(4)
                        .width(Length::Fill),
                    );
                }
                card = card.push(bars);
            }
            body = body.push(container(card).padding(20).style(theme::card_box));
            for (heading, ranking) in [("Треки", &data.tracks), ("Исполнители", &data.artists)]
            {
                body = body.push(text(heading).size(17).font(BOLD));
                for (i, (name, ms)) in ranking.iter().enumerate() {
                    body = body.push(
                        row![
                            text(format!("{:02}", i + 1))
                                .size(12)
                                .color(theme::colors().accent),
                            metadata_text(name).size(13).width(Length::Fill),
                            text(format_duration_ms(*ms))
                                .size(12)
                                .color(theme::TEXT_MUTED)
                        ]
                        .spacing(12)
                        .align_y(Alignment::Center),
                    );
                }
            }
        }
    } else {
        body = body.push(text("Собираем статистику…").size(13));
    }
    body = body
        .push(
            text("Местное время · текущий календарный период · рейтинг по времени воспроизведения")
                .size(12)
                .color(theme::TEXT_MUTED),
        )
        .push(chip("Обновить", Message::Period(period), false));
    scrollable(body.padding([8, 12]))
        .id(crate::main_scroll_id())
        .height(Length::Fill)
        .style(theme::dark_scrollable)
        .into()
}
