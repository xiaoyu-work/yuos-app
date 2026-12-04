// SPDX-License-Identifier: GPL-3.0-only

//! Yu OS native glass palette matching Store / Files / Settings.

use cosmic::iced::{Background, Border, Color, Shadow, Vector};
use cosmic::widget::{button, container};
use cosmic::{Theme, theme};

pub const ACCENT: Color = Color::from_rgb(0x0a as f32 / 255.0, 0x84 as f32 / 255.0, 1.0);
pub const DANGER: Color = Color::from_rgb(0xe5 as f32 / 255.0, 0x48 as f32 / 255.0, 0x4d as f32 / 255.0);

fn dark(theme: &Theme) -> bool {
    theme.cosmic().is_dark
}

pub fn fg(theme: &Theme) -> Color {
    if dark(theme) {
        Color::from_rgb8(0xf5, 0xf5, 0xf7)
    } else {
        Color::from_rgb8(0x1d, 0x1d, 0x1f)
    }
}

pub fn secondary(theme: &Theme) -> Color {
    if dark(theme) {
        Color::from_rgb8(0xa1, 0xa1, 0xa6)
    } else {
        Color::from_rgb8(0x6e, 0x6e, 0x73)
    }
}

pub fn tertiary(theme: &Theme) -> Color {
    if dark(theme) {
        Color::from_rgb8(0x7a, 0x84, 0x93)
    } else {
        Color::from_rgb8(0x98, 0x98, 0x9d)
    }
}

fn hair(theme: &Theme) -> Color {
    if dark(theme) {
        Color::from_rgba(1.0, 1.0, 1.0, 0.10)
    } else {
        Color::from_rgba(0.0, 0.0, 0.0, 0.09)
    }
}

fn wash(theme: &Theme, alpha: f32) -> Color {
    if dark(theme) {
        Color::from_rgba(1.0, 1.0, 1.0, alpha * 1.4)
    } else {
        Color::from_rgba(0.0, 0.0, 0.0, alpha)
    }
}

fn surface(bg: Color, text: Color) -> container::Style {
    container::Style {
        icon_color: Some(text),
        text_color: Some(text),
        background: Some(Background::Color(bg)),
        snap: true,
        ..Default::default()
    }
}

pub fn content(theme: &Theme) -> container::Style {
    surface(
        if dark(theme) {
            Color::from_rgb8(0x1c, 0x1c, 0x1e)
        } else {
            Color::WHITE
        },
        fg(theme),
    )
}

pub fn sidebar(theme: &Theme) -> container::Style {
    surface(
        if dark(theme) {
            Color::from_rgb8(0x25, 0x25, 0x27)
        } else {
            Color::from_rgb8(0xf3, 0xf3, 0xf5)
        },
        fg(theme),
    )
}

pub fn modal_backdrop(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.34))),
        ..Default::default()
    }
}

pub fn modal_card(theme: &Theme) -> container::Style {
    let mut style = content(theme);
    style.border = Border {
        color: hair(theme),
        width: 1.0,
        radius: 14.0.into(),
    };
    style.shadow = Shadow {
        color: Color::from_rgba(0.0, 0.0, 0.0, if dark(theme) { 0.45 } else { 0.18 }),
        offset: Vector::new(0.0, 12.0),
        blur_radius: 32.0,
    };
    style
}

pub fn ai_card(theme: &Theme) -> container::Style {
    let bg = if dark(theme) {
        Color::from_rgb8(0x20, 0x2b, 0x3d)
    } else {
        Color::from_rgb8(0xf2, 0xf7, 0xff)
    };
    let mut style = surface(bg, fg(theme));
    style.border = Border {
        color: Color { a: 0.24, ..ACCENT },
        width: 1.0,
        radius: 10.0.into(),
    };
    style
}

pub fn avatar(theme: &Theme) -> container::Style {
    let bg = if dark(theme) {
        Color { a: 0.25, ..ACCENT }
    } else {
        Color { a: 0.14, ..ACCENT }
    };
    let mut style = surface(bg, ACCENT);
    style.border.radius = 999.0.into();
    style
}

pub fn unread_dot(_theme: &Theme) -> container::Style {
    let mut style = surface(ACCENT, ACCENT);
    style.border.radius = 999.0.into();
    style
}

pub fn badge(theme: &Theme) -> container::Style {
    let mut style = surface(wash(theme, 0.08), secondary(theme));
    style.border.radius = 999.0.into();
    style
}

pub fn rule() -> theme::Rule {
    theme::Rule::Custom(Box::new(|theme| cosmic::iced::widget::rule::Style {
        color: hair(theme),
        radius: 0.0.into(),
        fill_mode: cosmic::iced::widget::rule::FillMode::Full,
        snap: true,
    }))
}

pub fn hairline<'a, M: 'a>() -> cosmic::Element<'a, M> {
    cosmic::iced::widget::rule::horizontal(1).class(rule()).into()
}

pub fn v_hairline<'a, M: 'a>() -> cosmic::Element<'a, M> {
    cosmic::iced::widget::rule::vertical(1).class(rule()).into()
}

pub fn secondary_text() -> theme::Text {
    theme::Text::Custom(|t| cosmic::iced::widget::text::Style {
        color: Some(secondary(t)),
    })
}

pub fn danger_text() -> theme::Text {
    theme::Text::Custom(|_| cosmic::iced::widget::text::Style {
        color: Some(DANGER),
    })
}

pub fn accent_text() -> theme::Text {
    theme::Text::Custom(|_| cosmic::iced::widget::text::Style {
        color: Some(ACCENT),
    })
}

fn custom(f: fn(&Theme, bool) -> button::Style) -> theme::Button {
    theme::Button::Custom {
        active: Box::new(move |_, theme| f(theme, false)),
        hovered: Box::new(move |_, theme| f(theme, true)),
        pressed: Box::new(move |_, theme| f(theme, true)),
        disabled: Box::new(move |theme| {
            let mut style = f(theme, false);
            style.text_color = Some(tertiary(theme));
            style.icon_color = Some(tertiary(theme));
            style
        }),
    }
}

pub fn tool() -> theme::Button {
    custom(|theme, hovered| {
        let mut style = button::Style::new();
        style.border_radius = 6.0.into();
        if hovered {
            style.background = Some(Background::Color(wash(theme, 0.06)));
        }
        let color = if dark(theme) {
            Color::from_rgb8(0xc7, 0xd0, 0xde)
        } else {
            Color::from_rgb8(0x4a, 0x4a, 0x4f)
        };
        style.text_color = Some(color);
        style.icon_color = Some(color);
        style
    })
}

pub fn tool_active(active: bool) -> theme::Button {
    theme::Button::Custom {
        active: Box::new(move |_, theme| tool_toggle_style(theme, active, false)),
        hovered: Box::new(move |_, theme| tool_toggle_style(theme, active, true)),
        pressed: Box::new(move |_, theme| tool_toggle_style(theme, active, true)),
        disabled: Box::new(move |theme| tool_toggle_style(theme, active, false)),
    }
}

fn tool_toggle_style(theme: &Theme, active: bool, hovered: bool) -> button::Style {
    let mut style = button::Style::new();
    style.border_radius = 6.0.into();
    if active {
        style.background = Some(Background::Color(Color { a: 0.16, ..ACCENT }));
        style.text_color = Some(ACCENT);
        style.icon_color = Some(ACCENT);
    } else {
        if hovered {
            style.background = Some(Background::Color(wash(theme, 0.06)));
        }
        let color = secondary(theme);
        style.text_color = Some(color);
        style.icon_color = Some(color);
    }
    style
}

pub fn close_tool() -> theme::Button {
    custom(|theme, hovered| {
        let mut style = button::Style::new();
        style.border_radius = 6.0.into();
        if hovered {
            style.background = Some(Background::Color(DANGER));
            style.text_color = Some(Color::WHITE);
            style.icon_color = Some(Color::WHITE);
        } else {
            let color = secondary(theme);
            style.text_color = Some(color);
            style.icon_color = Some(color);
        }
        style
    })
}

pub fn sidebar_item(active: bool) -> theme::Button {
    theme::Button::Custom {
        active: Box::new(move |_, theme| sidebar_item_style(theme, active, false)),
        hovered: Box::new(move |_, theme| sidebar_item_style(theme, active, true)),
        pressed: Box::new(move |_, theme| sidebar_item_style(theme, active, true)),
        disabled: Box::new(move |theme| sidebar_item_style(theme, active, false)),
    }
}

fn sidebar_item_style(theme: &Theme, active: bool, hovered: bool) -> button::Style {
    let mut style = button::Style::new();
    style.border_radius = 7.0.into();
    if active {
        style.background = Some(Background::Color(if dark(theme) {
            Color::from_rgb8(0x3a, 0x3a, 0x3d)
        } else {
            Color::from_rgb8(0xe4, 0xe4, 0xe9)
        }));
        style.text_color = Some(fg(theme));
        style.icon_color = Some(ACCENT);
    } else {
        if hovered {
            style.background = Some(Background::Color(wash(theme, 0.05)));
        }
        style.text_color = Some(fg(theme));
        style.icon_color = Some(ACCENT);
    }
    style
}

pub fn msg_row(selected: bool) -> theme::Button {
    theme::Button::Custom {
        active: Box::new(move |_, theme| msg_row_style(theme, selected, false)),
        hovered: Box::new(move |_, theme| msg_row_style(theme, selected, true)),
        pressed: Box::new(move |_, theme| msg_row_style(theme, selected, true)),
        disabled: Box::new(move |theme| msg_row_style(theme, selected, false)),
    }
}

fn msg_row_style(theme: &Theme, selected: bool, hovered: bool) -> button::Style {
    let mut style = button::Style::new();
    style.border_radius = 8.0.into();
    if selected {
        style.background = Some(Background::Color(if dark(theme) {
            Color::from_rgb8(0x21, 0x35, 0x52)
        } else {
            Color::from_rgb8(0xe8, 0xf2, 0xff)
        }));
    } else if hovered {
        style.background = Some(Background::Color(wash(theme, 0.04)));
    }
    style.text_color = Some(fg(theme));
    style
}

pub fn provider_card(selected: bool) -> theme::Button {
    theme::Button::Custom {
        active: Box::new(move |_, theme| provider_card_style(theme, selected, false)),
        hovered: Box::new(move |_, theme| provider_card_style(theme, selected, true)),
        pressed: Box::new(move |_, theme| provider_card_style(theme, selected, true)),
        disabled: Box::new(move |theme| provider_card_style(theme, selected, false)),
    }
}

fn provider_card_style(theme: &Theme, selected: bool, hovered: bool) -> button::Style {
    let mut style = button::Style::new();
    style.border_radius = 10.0.into();
    style.border_width = 1.0;
    if selected {
        style.background = Some(Background::Color(Color { a: 0.12, ..ACCENT }));
        style.border_color = ACCENT;
    } else if hovered {
        style.background = Some(Background::Color(wash(theme, 0.05)));
        style.border_color = Color { a: 0.45, ..ACCENT };
    } else {
        style.background = Some(Background::Color(if dark(theme) {
            Color::from_rgb8(0x2a, 0x2a, 0x2d)
        } else {
            Color::from_rgb8(0xf7, 0xf8, 0xfa)
        }));
        style.border_color = hair(theme);
    }
    style.text_color = Some(fg(theme));
    style
}

pub fn primary_button() -> theme::Button {
    custom(|_, hovered| {
        let mut style = button::Style::new();
        style.border_radius = 8.0.into();
        style.background = Some(Background::Color(if hovered {
            Color::from_rgb8(0x00, 0x70, 0xe0)
        } else {
            ACCENT
        }));
        style.text_color = Some(Color::WHITE);
        style.icon_color = Some(Color::WHITE);
        style
    })
}

pub fn secondary_button() -> theme::Button {
    custom(|theme, hovered| {
        let mut style = button::Style::new();
        style.border_radius = 8.0.into();
        style.background = Some(Background::Color(wash(theme, if hovered { 0.10 } else { 0.06 })));
        style.text_color = Some(fg(theme));
        style.icon_color = Some(fg(theme));
        style
    })
}
