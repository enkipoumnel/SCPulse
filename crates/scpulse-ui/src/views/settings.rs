use crate::theme;
use crate::widgets;
use crate::{Message, ScPulseUi};
use iced::widget::{
    button, column, container, horizontal_space, row, scrollable, text, text_input, toggler,
};
use iced::{Alignment, Element, Length, Padding};
use scpulse_core::OsdCorner;

pub(super) fn build_settings_view(app: &ScPulseUi) -> Element<'_, Message> {
    let account_status = match &app.username {
        Some(u) => format!("Подключен как @{u}"),
        None => "Аккаунт не подключен".to_string(),
    };

    let account_card = container(
        column![
            row![
                text("Аккаунт SoundCloud")
                    .size(16)
                    .color(theme::TEXT_PRIMARY),
                horizontal_space(),
                container(text(account_status).size(11))
                    .padding([4, 10])
                    .style(if app.username.is_some() {
                        theme::status_pill_connected
                    } else {
                        theme::status_pill_muted
                    }),
            ]
            .align_y(Alignment::Center),
            row![
                button(
                    text(if app.username.is_some() {
                        "Восстановить вход"
                    } else {
                        "Войти в SoundCloud"
                    })
                    .size(13)
                )
                .on_press(Message::LoginWithWebView)
                .padding([8, 16])
                .style(theme::hero_cta_button),
                button(
                    text(if app.is_syncing {
                        "Синхронизация…"
                    } else {
                        "Синхронизировать"
                    })
                    .size(13)
                )
                .on_press_maybe((!app.is_syncing).then_some(Message::SyncAccount))
                .padding([8, 14])
                .style(theme::pill_subtle_button),
                button(
                    text(if app.confirm_logout {
                        "Подтвердить выход?"
                    } else {
                        "Выйти"
                    })
                    .size(13)
                )
                .on_press(Message::Logout)
                .padding([8, 14])
                .style(if app.confirm_logout {
                    theme::danger_button
                } else {
                    theme::pill_subtle_button
                }),
            ]
            .spacing(8),
            text("При запуске библиотека обновляется из SoundCloud. Изменения в избранном сохраняются только в SCPulse.").size(12).color(theme::TEXT_SECONDARY),
            row![
                text_input(
                    "Или вставьте oauth_token вручную...",
                    &app.manual_token_input
                )
                .on_input(Message::ManualTokenChanged)
                .secure(true)
                .padding([8, 12])
                .size(13)
                .style(theme::dark_input),
                button(text("Сохранить токен").size(13))
                    .on_press(Message::SubmitManualToken)
                    .padding([8, 14])
                    .style(theme::subtle_button),
            ]
            .spacing(8),
        ]
        .spacing(12),
    )
    .padding(16)
    .width(Length::Fill)
    .style(theme::card_box);

    let proxy_dirty = app.proxy_input.trim() != app.config.proxy_url.as_deref().unwrap_or("");
    let mut proxy_header = row![
        text("Сетевой прокси (игры идут напрямую)").size(16),
        horizontal_space(),
    ]
    .align_y(Alignment::Center);
    if proxy_dirty {
        proxy_header = proxy_header.push(
            container(text("Не сохранено").size(10))
                .padding([3, 8])
                .style(theme::status_pill_accent),
        );
    }

    let proxy_card = container(
        column![
            proxy_header,
            text("Оставьте пустым для системного прокси или укажите адрес, например http://127.0.0.1:7897.")
                .size(12)
                .color(theme::TEXT_MUTED),
            text("При запуске библиотека обновляется из SoundCloud. Изменения в избранном сохраняются только в SCPulse.").size(12).color(theme::TEXT_SECONDARY),
            row![
                text_input("http://127.0.0.1:7897 или пусто", &app.proxy_input)
                    .on_input(Message::ProxyInputChanged)
                    .padding([8, 12])
                    .size(13)
                    .style(theme::dark_input),
                button(text("Сохранить").size(13))
                    .on_press(Message::SaveProxy)
                    .padding([8, 16])
                    .style(theme::primary_button),
            ]
            .spacing(8),
        ]
        .spacing(10),
    )
    .padding(16)
    .width(Length::Fill)
    .style(theme::card_box);

    let corner_row = row![
        text("Угол OSD:").size(13).color(theme::TEXT_MUTED),
        corner_btn("Сверху справа", OsdCorner::TopRight, app.config.osd_corner),
        corner_btn(
            "Снизу справа",
            OsdCorner::BottomRight,
            app.config.osd_corner
        ),
        corner_btn("Сверху слева", OsdCorner::TopLeft, app.config.osd_corner),
        corner_btn("Снизу слева", OsdCorner::BottomLeft, app.config.osd_corner),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let gaming_card = container(
        column![
            text("Игровые интеграции и горячие клавиши").size(16),
            toggler(app.config.autoplay_station)
                .label("Автоплей радио SoundCloud (Track Station) после окончания очереди")
                .on_toggle(Message::ToggleAutoplay)
                .style(theme::accent_toggler),
            toggler(app.config.winter_mode)
                .label("Зимний стиль (падающий снег поверх интерфейса и ледяная рамка)")
                .on_toggle(Message::ToggleWinterMode)
                .style(theme::accent_toggler),
            toggler(app.config.fullscreen_visualizer)
                .label("Плавное движение в полноэкранном режиме (дыхание фона и обложки)")
                .on_toggle(Message::ToggleFullscreenVisualizer)
                .style(theme::accent_toggler),
            toggler(app.config.osd_enabled)
                .label("Игровой OSD-оверлей (0% GPU, прозрачен для кликов, не забирает фокус)")
                .on_toggle(Message::ToggleOsd)
                .style(theme::accent_toggler),
            corner_row,
            toggler(app.config.discord_rpc_enabled)
                .label("Discord Rich Presence (Linux + Windows)")
                .on_toggle(Message::ToggleDiscordRpc)
                .style(theme::accent_toggler),
            toggler(app.config.autostart_minimized)
                .label("Автозапуск с системой в фоновом режиме (Game Mode)")
                .on_toggle(Message::ToggleAutostart)
                .style(theme::accent_toggler),
            text("Внутри окна: Ctrl+F (Поиск) • Ctrl+Space (Пауза) • Ctrl+←/→ (Перемотка ±5с) • Esc (Свернуть)")
                .size(12)
                .color(theme::TEXT_SECONDARY),
            text("Глобальные хоткеи (Windows): Ctrl+Alt+Space (Пауза) • Ctrl+Alt+←/→ (Треки) • Ctrl+Alt+↑/↓ (Громкость) • Ctrl+Alt+L (Лайк) • Ctrl+Alt+M (10% / вернуть)")
                .size(12)
                .color(theme::TEXT_MUTED),
        ]
        .spacing(10),
    )
    .padding(16)
    .width(Length::Fill)
    .style(theme::card_box);

    let cache_mb = (app.cache_size_bytes as f64) / (1024.0 * 1024.0);
    let cache_card =
        container(
            column![
            text("Zero-Ping офлайн-кэш аудио").size(16),
            toggler(app.config.offline_cache_enabled)
                .label("Кэшировать прослушанные треки на диск (0 нагрузки на сеть и пинг в матчах)")
                .on_toggle(Message::ToggleOfflineCache)
                .style(theme::accent_toggler),
            row![
                text(format!(
                    "Занято на диске: {cache_mb:.1} МБ / {} МБ (автоочистка LRU)",
                    app.config.offline_cache_max_mb
                ))
                .size(13)
                .color(theme::TEXT_MUTED),
                horizontal_space(),
                button(text(if app.confirm_clear_cache {
                    "Точно очистить?"
                } else {
                    "Очистить кэш"
                })
                .size(12))
                .on_press(Message::ClearAudioCache)
                .padding([7, 14])
                .style(if app.confirm_clear_cache {
                    theme::danger_button
                } else {
                    theme::pill_subtle_button
                }),
            ]
            .align_y(Alignment::Center),
        ]
            .spacing(10),
        )
        .padding(16)
        .width(Length::Fill)
        .style(theme::card_box);

    let mut device_list = column![button(text("Системное устройство по умолчанию").size(13))
        .on_press(Message::SelectOutputDevice(None))
        .padding([7, 12])
        .width(Length::Fill)
        .style(if app.config.output_device.is_none() {
            theme::primary_button
        } else {
            theme::subtle_button
        })]
    .spacing(6);

    for dev in &app.output_devices {
        let is_selected = app.config.output_device.as_deref() == Some(dev.as_str());
        device_list = device_list.push(
            button(text(dev).size(13))
                .on_press(Message::SelectOutputDevice(Some(dev.clone())))
                .padding([7, 12])
                .width(Length::Fill)
                .style(if is_selected {
                    theme::primary_button
                } else {
                    theme::subtle_button
                }),
        );
    }

    let crossfade_row = row![
        text("Кроссфейд между треками:")
            .size(13)
            .color(theme::TEXT_MUTED),
        crossfade_btn("Выкл", 0, app.config.crossfade_secs),
        crossfade_btn("1 с", 1, app.config.crossfade_secs),
        crossfade_btn("2 с", 2, app.config.crossfade_secs),
        crossfade_btn("3 с", 3, app.config.crossfade_secs),
        crossfade_btn("4 с", 4, app.config.crossfade_secs),
        crossfade_btn("5 с", 5, app.config.crossfade_secs),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    let audio_device_card = container(
        column![
            text("Звук, кроссфейд и устройство вывода").size(16),
            text("Плавный переход между треками без резких пауз (отлично работает в «Моей волне»).")
                .size(12)
                .color(theme::TEXT_MUTED),
            crossfade_row,
            text("Устройство вывода звука (наушники, колонки или виртуальный кабель для OBS/Discord):")
                .size(12)
                .color(theme::TEXT_MUTED),
            device_list,
        ]
        .spacing(10),
    )
    .padding(16)
    .width(Length::Fill)
    .style(theme::card_box);

    let current_ver = env!("CARGO_PKG_VERSION");
    let mut update_actions = row![
        button(text("Проверить обновления").size(12))
            .on_press(Message::CheckForUpdates)
            .padding([7, 14])
            .style(theme::pill_subtle_button),
        button(text("Страница GitHub").size(12))
            .on_press(Message::OpenExternalUrl(
                "https://github.com/enkipoumnel/SCPulse/releases".to_string(),
            ))
            .padding([7, 14])
            .style(theme::subtle_button),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    if let Some((ref tag, ref url)) = app.available_update {
        update_actions = update_actions.push(
            button(text(format!("Скачать {tag}")).size(12))
                .on_press(Message::OpenExternalUrl(url.clone()))
                .padding([7, 14])
                .style(theme::hero_cta_button),
        );
    }

    let mut about_col = column![
        row![
            text("О приложении и обновления").size(16),
            horizontal_space(),
            container(text(format!("SCPulse v{current_ver}")).size(11))
                .padding([4, 10])
                .style(theme::status_pill_accent),
        ]
        .align_y(Alignment::Center),
        update_actions,
    ]
    .spacing(10);

    if let Some(status) = &app.update_check_status {
        about_col = about_col.push(text(status).size(12).color(theme::TEXT_SECONDARY));
    }

    let about_card = container(about_col)
        .padding(16)
        .width(Length::Fill)
        .style(theme::card_box);

    widgets::smooth_scroll_area(
        scrollable(
            column![
                text("Настройки").size(20).color(theme::TEXT_PRIMARY),
                account_card,
                super::extras::settings(app),
                audio_device_card,
                cache_card,
                proxy_card,
                gaming_card,
                about_card,
            ]
            .spacing(12)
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

pub(super) fn crossfade_btn<'a>(label: &'a str, target: u8, current: u8) -> Element<'a, Message> {
    button(text(label).size(12))
        .on_press(Message::SetCrossfadeSecs(target))
        .padding([5, 10])
        .style(if target == current {
            theme::primary_button
        } else {
            theme::subtle_button
        })
        .into()
}

pub(super) fn corner_btn<'a>(
    label: &'a str,
    target: OsdCorner,
    current: OsdCorner,
) -> Element<'a, Message> {
    button(text(label).size(12))
        .on_press(Message::SetOsdCorner(target))
        .padding([5, 10])
        .style(if target == current {
            theme::primary_button
        } else {
            theme::subtle_button
        })
        .into()
}

// ── Bottom Floating-Style Player Bar ─────────────────────────────────────────
