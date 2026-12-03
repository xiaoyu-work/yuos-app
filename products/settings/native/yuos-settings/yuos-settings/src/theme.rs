// Copyright 2023 System76 <info@system76.com>
// SPDX-License-Identifier: GPL-3.0-only

use cosmic::{
    Theme,
    iced::{Background, Border, Color, Shadow, Vector},
    theme,
};

pub const BRAND_BLUE: Color = Color::from_rgb8(0x00, 0x5C, 0xFE);
const DARK_ACCENT_TEXT: Color = Color::from_rgb8(0x6C, 0xA2, 0xFF);
const DANGER: Color = Color::from_rgb8(0xE5, 0x48, 0x4D);

fn is_dark(theme: &Theme) -> bool {
    theme.cosmic().is_dark
}

fn is_hc(theme: &Theme) -> bool {
    theme.cosmic().is_high_contrast
}

fn accent_color(theme: &Theme) -> Color {
    let base: Color = theme.cosmic().accent.base.into();
    // Avoid muddy upstream default teal; prefer Yu OS brand blue when uncustomized.
    if (base.r - 0.0).abs() < 0.05
        && (base.g - 0.32).abs() < 0.06
        && (base.b - 0.35).abs() < 0.06
    {
        BRAND_BLUE
    } else {
        base
    }
}

fn accent_text_fg(theme: &Theme) -> Color {
    let accent = accent_color(theme);
    if is_dark(theme)
        && (accent.r - BRAND_BLUE.r).abs() < 0.02
        && (accent.g - BRAND_BLUE.g).abs() < 0.02
        && (accent.b - BRAND_BLUE.b).abs() < 0.02
    {
        DARK_ACCENT_TEXT
    } else {
        accent
    }
}

fn accent_soft(theme: &Theme) -> Color {
    let c = accent_color(theme);
    Color {
        a: if is_dark(theme) { 0.22 } else { 0.10 },
        ..c
    }
}

fn canvas_bg(theme: &Theme) -> Color {
    if is_hc(theme) {
        theme.cosmic().background.base.into()
    } else if is_dark(theme) {
        Color::from_rgb8(0x11, 0x11, 0x13)
    } else {
        Color::from_rgb8(0xF7, 0xF7, 0xF8)
    }
}

fn sidebar_bg(theme: &Theme) -> Color {
    if is_hc(theme) {
        theme.cosmic().background.base.into()
    } else if is_dark(theme) {
        Color::from_rgb8(0x16, 0x16, 0x19)
    } else {
        Color::from_rgb8(0xF1, 0xF2, 0xF4)
    }
}

fn card_bg(theme: &Theme) -> Color {
    if is_hc(theme) {
        theme.cosmic().background.base.into()
    } else if is_dark(theme) {
        Color::from_rgb8(0x1A, 0x1A, 0x1E)
    } else {
        Color::WHITE
    }
}

fn card_hover_bg(theme: &Theme) -> Color {
    if is_dark(theme) {
        Color::from_rgb8(0x20, 0x20, 0x25)
    } else {
        Color::from_rgb8(0xFA, 0xFA, 0xFB)
    }
}

fn fg_primary(theme: &Theme) -> Color {
    if is_hc(theme) {
        theme.cosmic().on_bg_color().into()
    } else if is_dark(theme) {
        Color::from_rgb8(0xF4, 0xF4, 0xF6)
    } else {
        Color::from_rgb8(0x11, 0x11, 0x13)
    }
}

fn fg_secondary(theme: &Theme) -> Color {
    if is_hc(theme) {
        theme.cosmic().on_bg_color().into()
    } else if is_dark(theme) {
        Color::from_rgb8(0x9A, 0x9A, 0xA6)
    } else {
        Color::from_rgb8(0x60, 0x64, 0x6C)
    }
}

fn fg_tertiary(theme: &Theme) -> Color {
    if is_hc(theme) {
        theme.cosmic().on_bg_color().into()
    } else if is_dark(theme) {
        Color::from_rgb8(0x6C, 0x6C, 0x78)
    } else {
        Color::from_rgb8(0x8B, 0x8D, 0x98)
    }
}

fn border_subtle(theme: &Theme) -> Color {
    if is_hc(theme) {
        Color { a: 0.55, ..fg_primary(theme) }
    } else if is_dark(theme) {
        Color::from_rgba(1.0, 1.0, 1.0, 0.08)
    } else {
        Color::from_rgba(0.0, 0.0, 0.0, 0.07)
    }
}

fn border_strong(theme: &Theme) -> Color {
    if is_dark(theme) {
        Color::from_rgba(1.0, 1.0, 1.0, 0.14)
    } else {
        Color::from_rgba(0.0, 0.0, 0.0, 0.11)
    }
}

fn hover_wash(theme: &Theme) -> Color {
    if is_dark(theme) {
        Color::from_rgba(1.0, 1.0, 1.0, 0.055)
    } else {
        Color::from_rgba(0.0, 0.0, 0.0, 0.04)
    }
}

#[must_use]
pub fn page() -> theme::Container<'static> {
    theme::Container::custom(|theme| cosmic::widget::container::Style {
        text_color: Some(fg_primary(theme)),
        icon_color: Some(fg_primary(theme)),
        background: Some(Background::Color(canvas_bg(theme))),
        snap: true,
        ..Default::default()
    })
}

#[must_use]
pub fn sidebar() -> theme::Container<'static> {
    theme::Container::custom(|theme| cosmic::widget::container::Style {
        text_color: Some(fg_primary(theme)),
        icon_color: Some(fg_primary(theme)),
        background: Some(Background::Color(sidebar_bg(theme))),
        snap: true,
        ..Default::default()
    })
}

#[must_use]
pub fn section_card() -> theme::Container<'static> {
    theme::Container::custom(|theme| cosmic::widget::container::Style {
        icon_color: Some(fg_primary(theme)),
        text_color: Some(fg_primary(theme)),
        background: Some(Background::Color(card_bg(theme))),
        border: Border {
            color: border_subtle(theme),
            radius: 11.0.into(),
            width: 1.0,
        },
        shadow: if is_dark(theme) {
            Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, 0.24),
                offset: Vector::new(0.0, 1.0),
                blur_radius: 2.0,
            }
        } else {
            Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, 0.03),
                offset: Vector::new(0.0, 1.0),
                blur_radius: 2.0,
            }
        },
        snap: true,
    })
}

#[must_use]
pub fn rule() -> theme::Rule {
    theme::Rule::Custom(Box::new(|theme| cosmic::iced::widget::rule::Style {
        color: border_subtle(theme),
        radius: 0.0.into(),
        fill_mode: cosmic::iced::widget::rule::FillMode::Full,
        snap: true,
    }))
}

#[must_use]
pub fn sidebar_icon(selected: bool) -> theme::Svg {
    theme::Svg::custom(move |theme| cosmic::iced::widget::svg::Style {
        color: Some(if selected {
            accent_text_fg(theme)
        } else {
            fg_secondary(theme)
        }),
    })
}

#[must_use]
pub fn row_icon() -> theme::Svg {
    theme::Svg::custom(|theme| cosmic::iced::widget::svg::Style {
        color: Some(fg_secondary(theme)),
    })
}

#[must_use]
pub fn tertiary_icon() -> theme::Svg {
    theme::Svg::custom(|theme| cosmic::iced::widget::svg::Style {
        color: Some(fg_tertiary(theme)),
    })
}

#[must_use]
pub fn secondary_text() -> theme::Text {
    theme::Text::Custom(|theme| cosmic::iced::widget::text::Style {
        color: Some(fg_secondary(theme)),
    })
}

#[must_use]
pub fn tertiary_text() -> theme::Text {
    theme::Text::Custom(|theme| cosmic::iced::widget::text::Style {
        color: Some(fg_tertiary(theme)),
    })
}

#[must_use]
pub fn navigation_button(selected: bool, sub: bool) -> theme::Button {
    let style = move |focused: bool, theme: &Theme, hovered: bool| {
        let fg = if selected {
            accent_text_fg(theme)
        } else if sub && !hovered {
            fg_secondary(theme)
        } else {
            fg_primary(theme)
        };
        cosmic::widget::button::Style {
            background: Some(Background::Color(if selected {
                accent_soft(theme)
            } else if hovered {
                hover_wash(theme)
            } else {
                Color::TRANSPARENT
            })),
            border_radius: 8.0.into(),
            outline_color: accent_color(theme),
            outline_width: if focused { 1.5 } else { 0.0 },
            text_color: Some(fg),
            icon_color: Some(fg),
            ..Default::default()
        }
    };
    theme::Button::Custom {
        active: Box::new(move |focused, theme| style(focused, theme, false)),
        hovered: Box::new(move |focused, theme| style(focused, theme, true)),
        pressed: Box::new(move |focused, theme| style(focused, theme, true)),
        disabled: Box::new(move |theme| style(false, theme, false)),
    }
}

#[must_use]
pub fn tool_button() -> theme::Button {
    let style = |focused: bool, theme: &Theme, hovered: bool| {
        let fg = if hovered {
            fg_primary(theme)
        } else {
            fg_secondary(theme)
        };
        cosmic::widget::button::Style {
            background: Some(Background::Color(if hovered {
                hover_wash(theme)
            } else {
                Color::TRANSPARENT
            })),
            border_radius: 7.0.into(),
            outline_color: accent_color(theme),
            outline_width: if focused { 1.5 } else { 0.0 },
            text_color: Some(fg),
            icon_color: Some(fg),
            ..Default::default()
        }
    };
    theme::Button::Custom {
        active: Box::new(move |focused, theme| style(focused, theme, false)),
        hovered: Box::new(move |focused, theme| style(focused, theme, true)),
        pressed: Box::new(move |focused, theme| style(focused, theme, true)),
        disabled: Box::new(move |theme| style(false, theme, false)),
    }
}

#[must_use]
pub fn close_button() -> theme::Button {
    let style = |focused: bool, theme: &Theme, hovered: bool| {
        let fg = if hovered {
            Color::WHITE
        } else {
            fg_secondary(theme)
        };
        cosmic::widget::button::Style {
            background: Some(Background::Color(if hovered {
                DANGER
            } else {
                Color::TRANSPARENT
            })),
            border_radius: 7.0.into(),
            outline_color: accent_color(theme),
            outline_width: if focused { 1.5 } else { 0.0 },
            text_color: Some(fg),
            icon_color: Some(fg),
            ..Default::default()
        }
    };
    theme::Button::Custom {
        active: Box::new(move |focused, theme| style(focused, theme, false)),
        hovered: Box::new(move |focused, theme| style(focused, theme, true)),
        pressed: Box::new(move |focused, theme| style(focused, theme, true)),
        disabled: Box::new(move |theme| style(false, theme, false)),
    }
}

#[must_use]
pub fn theme_pill() -> theme::Button {
    let style = |focused: bool, theme: &Theme, hovered: bool| {
        let fg = if hovered {
            fg_primary(theme)
        } else {
            fg_secondary(theme)
        };
        cosmic::widget::button::Style {
            background: Some(Background::Color(if hovered {
                card_hover_bg(theme)
            } else {
                card_bg(theme)
            })),
            border_radius: 7.0.into(),
            border_width: 1.0,
            border_color: if hovered {
                border_strong(theme)
            } else {
                border_subtle(theme)
            },
            outline_color: accent_color(theme),
            outline_width: if focused { 1.5 } else { 0.0 },
            text_color: Some(fg),
            icon_color: Some(fg),
            ..Default::default()
        }
    };
    theme::Button::Custom {
        active: Box::new(move |focused, theme| style(focused, theme, false)),
        hovered: Box::new(move |focused, theme| style(focused, theme, true)),
        pressed: Box::new(move |focused, theme| style(focused, theme, true)),
        disabled: Box::new(move |theme| style(false, theme, false)),
    }
}

#[must_use]
pub fn profile_button() -> theme::Button {
    let style = |focused: bool, theme: &Theme, hovered: bool| cosmic::widget::button::Style {
        background: Some(Background::Color(if hovered {
            hover_wash(theme)
        } else {
            Color::TRANSPARENT
        })),
        border_radius: 0.0.into(),
        outline_color: accent_color(theme),
        outline_width: if focused { 1.5 } else { 0.0 },
        text_color: Some(fg_primary(theme)),
        icon_color: Some(fg_primary(theme)),
        ..Default::default()
    };
    theme::Button::Custom {
        active: Box::new(move |focused, theme| style(focused, theme, false)),
        hovered: Box::new(move |focused, theme| style(focused, theme, true)),
        pressed: Box::new(move |focused, theme| style(focused, theme, true)),
        disabled: Box::new(move |theme| style(false, theme, false)),
    }
}

#[must_use]
pub fn avatar_badge() -> theme::Container<'static> {
    theme::Container::custom(|theme| cosmic::widget::container::Style {
        text_color: Some(Color::WHITE),
        background: Some(Background::Color(accent_color(theme))),
        border: Border {
            radius: 999.0.into(),
            ..Default::default()
        },
        ..Default::default()
    })
}

#[must_use]
pub fn device_mark_box() -> theme::Container<'static> {
    theme::Container::custom(|theme| cosmic::widget::container::Style {
        background: Some(Background::Color(sidebar_bg(theme))),
        border: Border {
            color: border_subtle(theme),
            width: 1.0,
            radius: 12.0.into(),
        },
        ..Default::default()
    })
}

#[must_use]
pub fn mode_card_button(selected: bool) -> theme::Button {
    let style = move |focused: bool, theme: &Theme, hovered: bool| cosmic::widget::button::Style {
        background: Some(Background::Color(Color::TRANSPARENT)),
        border_radius: 9.0.into(),
        border_width: if selected { 2.0 } else { 1.0 },
        border_color: if selected {
            accent_color(theme)
        } else if hovered {
            border_strong(theme)
        } else {
            border_subtle(theme)
        },
        outline_color: accent_color(theme),
        outline_width: if focused { 1.5 } else { 0.0 },
        ..Default::default()
    };
    theme::Button::Custom {
        active: Box::new(move |focused, theme| style(focused, theme, false)),
        hovered: Box::new(move |focused, theme| style(focused, theme, true)),
        pressed: Box::new(move |focused, theme| style(focused, theme, true)),
        disabled: Box::new(move |theme| style(false, theme, false)),
    }
}

#[must_use]
pub fn solid_box_radii(color: Color, radius: [f32; 4]) -> theme::Container<'static> {
    theme::Container::custom(move |_| cosmic::widget::container::Style {
        background: Some(Background::Color(color)),
        border: Border {
            radius: radius.into(),
            ..Default::default()
        },
        ..Default::default()
    })
}

#[must_use]
pub fn solid_box(color: Color, radius: f32) -> theme::Container<'static> {
    theme::Container::custom(move |_| cosmic::widget::container::Style {
        background: Some(Background::Color(color)),
        border: Border {
            radius: radius.into(),
            ..Default::default()
        },
        ..Default::default()
    })
}

#[must_use]
pub fn bordered_box(bg: Color, border: Color, radius: f32) -> theme::Container<'static> {
    theme::Container::custom(move |_| cosmic::widget::container::Style {
        background: Some(Background::Color(bg)),
        border: Border {
            color: border,
            width: 1.0,
            radius: radius.into(),
        },
        ..Default::default()
    })
}

#[must_use]
pub fn accent_bar(radius: f32) -> theme::Container<'static> {
    theme::Container::custom(move |theme| cosmic::widget::container::Style {
        background: Some(Background::Color(accent_color(theme))),
        border: Border {
            radius: radius.into(),
            ..Default::default()
        },
        ..Default::default()
    })
}

#[must_use]
pub fn segment_track() -> theme::Container<'static> {
    theme::Container::custom(|theme| cosmic::widget::container::Style {
        background: Some(Background::Color(if is_hc(theme) {
            theme.cosmic().bg_component_color().into()
        } else if is_dark(theme) {
            Color::from_rgba(1.0, 1.0, 1.0, 0.07)
        } else {
            Color::from_rgba(0.0, 0.0, 0.0, 0.055)
        })),
        border: Border {
            radius: 8.0.into(),
            ..Default::default()
        },
        ..Default::default()
    })
}

#[must_use]
pub fn color_swatch(color: Color, selected: bool) -> theme::Button {
    let style = move |focused: bool, theme: &Theme| cosmic::widget::button::Style {
        background: Some(Background::Color(color)),
        border_radius: 999.0.into(),
        border_width: if selected { 2.0 } else { 1.0 },
        border_color: if selected {
            card_bg(theme)
        } else {
            Color::from_rgba(0.0, 0.0, 0.0, 0.14)
        },
        outline_width: if selected || focused { 2.0 } else { 0.0 },
        outline_color: color,
        ..Default::default()
    };
    theme::Button::Custom {
        active: Box::new(style),
        hovered: Box::new(style),
        pressed: Box::new(style),
        disabled: Box::new(move |theme| style(false, theme)),
    }
}

#[must_use]
pub fn custom_swatch_button() -> theme::Button {
    let style = |focused: bool, theme: &Theme, hovered: bool| cosmic::widget::button::Style {
        background: Some(Background::Color(if hovered {
            hover_wash(theme)
        } else {
            sidebar_bg(theme)
        })),
        border_radius: 999.0.into(),
        border_width: 1.0,
        border_color: border_strong(theme),
        outline_width: if focused { 1.5 } else { 0.0 },
        outline_color: accent_color(theme),
        text_color: Some(fg_secondary(theme)),
        icon_color: Some(fg_secondary(theme)),
        ..Default::default()
    };
    theme::Button::Custom {
        active: Box::new(move |focused, theme| style(focused, theme, false)),
        hovered: Box::new(move |focused, theme| style(focused, theme, true)),
        pressed: Box::new(move |focused, theme| style(focused, theme, true)),
        disabled: Box::new(move |theme| style(false, theme, false)),
    }
}

#[must_use]
pub fn segment_button(selected: bool) -> theme::Button {
    let style = move |focused: bool, theme: &Theme| cosmic::widget::button::Style {
        background: Some(Background::Color(if selected {
            if is_dark(theme) {
                Color::from_rgb8(0x3A, 0x3A, 0x3F)
            } else {
                Color::WHITE
            }
        } else {
            Color::TRANSPARENT
        })),
        border_radius: 5.5.into(),
        border_width: if selected { 0.5 } else { 0.0 },
        border_color: if is_dark(theme) {
            Color::from_rgba(1.0, 1.0, 1.0, 0.08)
        } else {
            Color::from_rgba(0.0, 0.0, 0.0, 0.08)
        },
        shadow_offset: if selected {
            Vector::new(0.0, 1.0)
        } else {
            Vector::ZERO
        },
        text_color: Some(if selected {
            fg_primary(theme)
        } else {
            fg_secondary(theme)
        }),
        outline_width: if focused { 1.5 } else { 0.0 },
        outline_color: accent_color(theme),
        ..Default::default()
    };
    theme::Button::Custom {
        active: Box::new(style),
        hovered: Box::new(style),
        pressed: Box::new(style),
        disabled: Box::new(move |theme| style(false, theme)),
    }
}

#[must_use]
pub fn display_container_frame() -> theme::Container<'static> {
    theme::Container::custom(|theme| cosmic::widget::container::Style {
        icon_color: None,
        text_color: None,
        background: Some(Background::Color(card_bg(theme))),
        border: Border {
            color: accent_color(theme),
            radius: 8.0.into(),
            width: 2.0,
        },
        shadow: Default::default(),
        snap: true,
    })
}

#[must_use]
pub fn display_container_screen() -> theme::Container<'static> {
    theme::Container::custom(|theme| cosmic::widget::container::Style {
        icon_color: None,
        text_color: None,
        background: Some(Background::Color(if is_dark(theme) {
            Color::from_rgb8(0x0B, 0x0B, 0x0D)
        } else {
            Color::from_rgb8(0x16, 0x18, 0x1D)
        })),
        border: Border {
            color: Color::TRANSPARENT,
            radius: 6.0.into(),
            width: 0.0,
        },
        shadow: Default::default(),
        snap: true,
    })
}

#[must_use]
pub fn danger_text() -> theme::Text {
    theme::Text::Custom(|theme| cosmic::iced::widget::text::Style {
        color: Some(if is_dark(theme) {
            Color::from_rgb8(0xFF, 0x45, 0x3A)
        } else {
            Color::from_rgb8(0xFF, 0x3B, 0x30)
        }),
    })
}

#[must_use]
pub fn status_dot(ready: bool) -> theme::Container<'static> {
    theme::Container::custom(move |theme| cosmic::widget::container::Style {
        background: Some(Background::Color(if ready {
            if is_dark(theme) {
                Color::from_rgb8(0x30, 0xD1, 0x58)
            } else {
                Color::from_rgb8(0x34, 0xC7, 0x59)
            }
        } else {
            fg_tertiary(theme)
        })),
        border: Border {
            radius: 999.0.into(),
            ..Default::default()
        },
        ..Default::default()
    })
}

#[must_use]
pub fn text_input() -> theme::TextInput {
    let make = |theme: &Theme, focused: bool, hovered: bool, disabled: bool| {
        let dark = is_dark(theme);
        let bg = if disabled {
            sidebar_bg(theme)
        } else if focused {
            if dark {
                Color::from_rgb8(0x1E, 0x1E, 0x22)
            } else {
                Color::WHITE
            }
        } else if dark {
            Color::from_rgba(1.0, 1.0, 1.0, 0.06)
        } else {
            Color::from_rgba(0.0, 0.0, 0.0, 0.03)
        };
        let border_color = if focused {
            accent_color(theme)
        } else if hovered {
            if dark {
                Color::from_rgba(1.0, 1.0, 1.0, 0.18)
            } else {
                Color::from_rgba(0.0, 0.0, 0.0, 0.16)
            }
        } else if dark {
            Color::from_rgba(1.0, 1.0, 1.0, 0.10)
        } else {
            Color::from_rgba(0.0, 0.0, 0.0, 0.10)
        };
        cosmic::widget::text_input::Appearance {
            background: Background::Color(bg),
            border_radius: 6.0.into(),
            border_width: if focused { 1.5 } else { 1.0 },
            border_offset: None,
            border_color,
            label_color: fg_secondary(theme),
            placeholder_color: fg_tertiary(theme),
            selected_text_color: Color::WHITE,
            icon_color: Some(fg_secondary(theme)),
            text_color: Some(if disabled {
                fg_tertiary(theme)
            } else {
                fg_primary(theme)
            }),
            selected_fill: accent_color(theme),
        }
    };
    theme::TextInput::Custom {
        active: Box::new(move |theme| make(theme, false, false, false)),
        error: Box::new(move |theme| {
            let mut a = make(theme, false, false, false);
            a.border_color = Color::from_rgb8(0xFF, 0x3B, 0x30);
            a
        }),
        hovered: Box::new(move |theme| make(theme, false, true, false)),
        focused: Box::new(move |theme| make(theme, true, false, false)),
        disabled: Box::new(move |theme| make(theme, false, false, true)),
    }
}

#[must_use]
pub fn primary_button() -> theme::Button {
    let style = |focused: bool, theme: &Theme, hovered: bool, disabled: bool| {
        let base = accent_color(theme);
        let bg = if disabled {
            Color { a: 0.38, ..base }
        } else if hovered {
            Color::from_rgb(
                (base.r * 0.90).max(0.0),
                (base.g * 0.90).max(0.0),
                (base.b * 0.94).max(0.0),
            )
        } else {
            base
        };
        cosmic::widget::button::Style {
            background: Some(Background::Color(bg)),
            border_radius: 6.0.into(),
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
            outline_color: base,
            outline_width: if focused { 1.5 } else { 0.0 },
            text_color: Some(Color::WHITE),
            icon_color: Some(Color::WHITE),
            ..Default::default()
        }
    };
    theme::Button::Custom {
        active: Box::new(move |focused, theme| style(focused, theme, false, false)),
        hovered: Box::new(move |focused, theme| style(focused, theme, true, false)),
        pressed: Box::new(move |focused, theme| style(focused, theme, true, false)),
        disabled: Box::new(move |theme| style(false, theme, false, true)),
    }
}

#[must_use]
pub fn secondary_button() -> theme::Button {
    let style = |focused: bool, theme: &Theme, hovered: bool, disabled: bool| {
        let dark = is_dark(theme);
        let fg = if disabled {
            fg_tertiary(theme)
        } else {
            fg_primary(theme)
        };
        let bg = if dark {
            if hovered && !disabled {
                Color::from_rgb8(0x40, 0x40, 0x47)
            } else {
                Color::from_rgb8(0x34, 0x34, 0x3A)
            }
        } else if hovered && !disabled {
            Color::from_rgb8(0xF5, 0xF5, 0xF7)
        } else {
            Color::WHITE
        };
        cosmic::widget::button::Style {
            background: Some(Background::Color(bg)),
            border_radius: 6.0.into(),
            border_width: 1.0,
            border_color: if dark {
                Color::from_rgba(1.0, 1.0, 1.0, 0.12)
            } else {
                Color::from_rgba(0.0, 0.0, 0.0, 0.12)
            },
            outline_color: accent_color(theme),
            outline_width: if focused { 1.5 } else { 0.0 },
            text_color: Some(fg),
            icon_color: Some(fg),
            ..Default::default()
        }
    };
    theme::Button::Custom {
        active: Box::new(move |focused, theme| style(focused, theme, false, false)),
        hovered: Box::new(move |focused, theme| style(focused, theme, true, false)),
        pressed: Box::new(move |focused, theme| style(focused, theme, true, false)),
        disabled: Box::new(move |theme| style(false, theme, false, true)),
    }
}

/// macOS destructive push button: clean neutral surface with red text.
#[must_use]
pub fn danger_soft_button() -> theme::Button {
    let style = |focused: bool, theme: &Theme, hovered: bool, disabled: bool| {
        let dark = is_dark(theme);
        let red = if dark {
            Color::from_rgb8(0xFF, 0x45, 0x3A)
        } else {
            Color::from_rgb8(0xFF, 0x3B, 0x30)
        };
        let bg = if dark {
            if hovered && !disabled {
                Color::from_rgb8(0x40, 0x40, 0x47)
            } else {
                Color::from_rgb8(0x34, 0x34, 0x3A)
            }
        } else if hovered && !disabled {
            Color::from_rgb8(0xF5, 0xF5, 0xF7)
        } else {
            Color::WHITE
        };
        cosmic::widget::button::Style {
            background: Some(Background::Color(bg)),
            border_radius: 6.0.into(),
            border_width: 1.0,
            border_color: if dark {
                Color::from_rgba(1.0, 1.0, 1.0, 0.12)
            } else {
                Color::from_rgba(0.0, 0.0, 0.0, 0.12)
            },
            outline_color: red,
            outline_width: if focused { 1.5 } else { 0.0 },
            text_color: Some(if disabled {
                Color { a: 0.42, ..red }
            } else {
                red
            }),
            icon_color: Some(red),
            ..Default::default()
        }
    };
    theme::Button::Custom {
        active: Box::new(move |focused, theme| style(focused, theme, false, false)),
        hovered: Box::new(move |focused, theme| style(focused, theme, true, false)),
        pressed: Box::new(move |focused, theme| style(focused, theme, true, false)),
        disabled: Box::new(move |theme| style(false, theme, false, true)),
    }
}

#[must_use]
pub fn progress_bar_style() -> cosmic::theme::ProgressBar {
    cosmic::theme::ProgressBar::Custom(Box::new(|theme| {
        cosmic::iced::widget::progress_bar::Style {
            background: Background::Color(if is_dark(theme) {
                Color::from_rgba(1.0, 1.0, 1.0, 0.12)
            } else {
                Color::from_rgba(0.0, 0.0, 0.0, 0.08)
            }),
            bar: Background::Color(accent_color(theme)),
            border: Border {
                radius: 999.0.into(),
                ..Default::default()
            },
        }
    }))
}

