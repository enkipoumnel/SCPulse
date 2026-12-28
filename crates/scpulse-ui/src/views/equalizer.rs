use crate::theme;
use crate::widgets::{self, IconKind};
use crate::{Message, ScPulseUi};
use iced::font::{Font, Weight};
use iced::widget::{
    button, column, container, horizontal_space, row, scrollable, slider, text, toggler,
};
use iced::{Alignment, Element, Length, Padding};

const BOLD_FONT: Font = Font {
    weight: Weight::Bold,
    ..Font::DEFAULT
};

pub(crate) const EQ_PRESETS: &[(&str, [f32; 5])] = &[
    ("Плоский", [0.0, 0.0, 0.0, 0.0, 0.0]),
    ("Bass Boost", [7.5, 4.0, 0.0, 1.0, 2.0]),
    ("Phonk / Trap", [8.5, 3.5, -1.5, 2.5, 4.0]),
    ("Вокал", [-2.0, 0.0, 4.5, 5.0, 2.0]),
    ("Электроника", [5.5, 2.0, -1.0, 3.0, 5.5]),
    ("Рок", [4.5, 1.5, -1.0, 3.5, 4.5]),
    ("Ночной", [-3.0, -1.0, 2.0, 1.0, -2.5]),
];

const BAND_META: [(&str, &str); 5] = [
    ("60 Гц", "Суб-бас и глубина"),
    ("230 Гц", "Бас и плотность"),
    ("910 Гц", "Середина и голос"),
    ("3.6 кГц", "Чёткость и детали"),
    ("14 кГц", "Воздух и высокие"),
];

pub(super) fn build_equalizer_view(app: &ScPulseUi) -> Element<'_, Message> {
    let eq = &app.config.equalizer;

    let header = row![
        column![
            row![
                widgets::icon(IconKind::Sliders, 18.0, theme::colors().accent_bright),
                text("Эквалайзер")
                    .size(20)
                    .font(BOLD_FONT)
                    .color(theme::TEXT_PRIMARY),
                container(text(if eq.enabled { "ВКЛ" } else { "ВЫКЛ" }).size(10))
                    .padding([3, 8])
                    .style(if eq.enabled {
                        theme::status_pill_connected
                    } else {
                        theme::status_pill_accent
                    }),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            text("5-полосный реалтайм эквалайзер с мягким лимитером (без клиппинга)")
                .size(12)
                .color(theme::TEXT_MUTED),
        ]
        .spacing(4),
        horizontal_space(),
        toggler(eq.enabled)
            .label(if eq.enabled {
                "Активен"
            } else {
                "Выключен"
            })
            .on_toggle(Message::ToggleEqualizer)
            .size(18)
            .text_size(12)
            .style(theme::accent_toggler),
        button(text("Сбросить (0 дБ)").size(12))
            .on_press(Message::ResetEqualizer)
            .padding([6, 12])
            .style(theme::pill_subtle_button),
    ]
    .spacing(12)
    .align_y(Alignment::Center)
    .width(Length::Fill);

    // Presets grid (4 + 3 clean pill buttons)
    let mut presets_col = column![text("Пресеты")
        .size(14)
        .font(BOLD_FONT)
        .color(theme::TEXT_PRIMARY)]
    .spacing(8)
    .width(Length::Fill);

    for chunk in EQ_PRESETS.chunks(4) {
        let mut r = row![].spacing(8).width(Length::Fill);
        for &(name, bands) in chunk {
            let is_active = eq.enabled && eq.preset == name;
            r = r.push(
                button(
                    container(text(name).size(12).wrapping(text::Wrapping::None))
                        .width(Length::Fill)
                        .align_x(Alignment::Center),
                )
                .on_press(Message::SelectEqPreset(name, bands))
                .padding([8, 12])
                .width(Length::FillPortion(1))
                .style(if is_active {
                    theme::primary_button
                } else {
                    theme::pill_subtle_button
                }),
            );
        }
        for _ in chunk.len()..4 {
            r = r.push(horizontal_space().width(Length::FillPortion(1)));
        }
        presets_col = presets_col.push(r);
    }

    let presets_card = container(presets_col)
        .padding(16)
        .width(Length::Fill)
        .style(theme::card_box);

    // Manual 5-band sliders
    let mut bands_col = column![row![
        text("Ручная настройка")
            .size(14)
            .font(BOLD_FONT)
            .color(theme::TEXT_PRIMARY),
        horizontal_space(),
        text(format!("Текущий пресет: {}", eq.preset))
            .size(11)
            .color(theme::TEXT_MUTED),
    ]
    .align_y(Alignment::Center)]
    .spacing(14)
    .width(Length::Fill);

    for (idx, &(freq_lbl, desc_lbl)) in BAND_META.iter().enumerate() {
        let db = eq.bands_db[idx];
        let db_str = if db > 0.05 {
            format!("+{db:.1} дБ")
        } else if db < -0.05 {
            format!("{db:.1} дБ")
        } else {
            "0.0 дБ".to_string()
        };
        let db_color = if !eq.enabled {
            theme::TEXT_DIM
        } else if db > 0.05 {
            theme::colors().accent_bright
        } else if db < -0.05 {
            theme::TEXT_SECONDARY
        } else {
            theme::TEXT_MUTED
        };

        let band_row = row![
            column![
                text(freq_lbl)
                    .size(13)
                    .font(BOLD_FONT)
                    .color(theme::TEXT_PRIMARY),
                text(desc_lbl).size(11).color(theme::TEXT_MUTED),
            ]
            .spacing(2)
            .width(Length::Fixed(150.0)),
            text("-12").size(10).color(theme::TEXT_DIM),
            slider(-12.0..=12.0, db, move |v| Message::EqBandChanged(idx, v))
                .step(0.5_f32)
                .width(Length::Fill)
                .style(theme::accent_slider),
            text("+12").size(10).color(theme::TEXT_DIM),
            container(
                text(db_str)
                    .size(12)
                    .wrapping(text::Wrapping::None)
                    .color(db_color),
            )
            .width(Length::Fixed(66.0))
            .align_x(Alignment::End),
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .width(Length::Fill);

        bands_col = bands_col.push(band_row);
    }

    let bands_card = container(bands_col)
        .padding(18)
        .width(Length::Fill)
        .style(theme::card_box);

    let body = column![header, presets_card, bands_card]
        .spacing(16)
        .width(Length::Fill)
        .padding(Padding {
            top: 0.0,
            right: 4.0,
            bottom: 16.0,
            left: 0.0,
        });

    widgets::smooth_scroll_area(
        scrollable(body)
            .id(crate::main_scroll_id())
            .direction(theme::slim_v_direction())
            .on_scroll(Message::MainScrolled)
            .height(Length::Fill)
            .style(theme::dark_scrollable),
        Message::SmoothWheel,
    )
}
