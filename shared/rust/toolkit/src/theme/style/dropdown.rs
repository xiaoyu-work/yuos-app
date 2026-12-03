// Copyright 2023 System76 <info@system76.com>
// SPDX-License-Identifier: MPL-2.0

use crate::Theme;
use crate::widget::dropdown;
use iced::{Background, Color};

const YUOS_BRAND_BLUE: Color = Color::from_rgb(0.0, 0x5C as f32 / 255.0, 0xFE as f32 / 255.0);
const YUOS_DARK_BLUE: Color = Color::from_rgb(0x6C as f32 / 255.0, 0xA2 as f32 / 255.0, 1.0);

fn menu_accent(theme: &Theme) -> Color {
    let base: Color = theme.cosmic().accent.base.into();
    let is_muddy_teal = (base.r - 0.0).abs() < 0.05
        && (base.g - 0.32).abs() < 0.06
        && (base.b - 0.35).abs() < 0.06;
    if is_muddy_teal {
        if theme.cosmic().is_dark {
            YUOS_DARK_BLUE
        } else {
            YUOS_BRAND_BLUE
        }
    } else if theme.cosmic().is_dark {
        theme.cosmic().accent_text_color().into()
    } else {
        base
    }
}

impl dropdown::menu::StyleSheet for Theme {
    type Style = ();

    fn appearance(&self, _style: &Self::Style) -> dropdown::menu::Appearance {
        let cosmic = self.cosmic();
        let dark = cosmic.is_dark;
        let accent = menu_accent(self);
        let fg = if dark {
            Color::from_rgb(0xF4 as f32 / 255.0, 0xF4 as f32 / 255.0, 0xF6 as f32 / 255.0)
        } else {
            Color::from_rgb(0x11 as f32 / 255.0, 0x11 as f32 / 255.0, 0x13 as f32 / 255.0)
        };
        let bg = if dark {
            Color::from_rgb(0x22 as f32 / 255.0, 0x22 as f32 / 255.0, 0x29 as f32 / 255.0)
        } else {
            Color::WHITE
        };
        let hover_bg = if dark {
            Color::from_rgba(1.0, 1.0, 1.0, 0.07)
        } else {
            Color::from_rgba(0.0, 0.0, 0.0, 0.045)
        };
        let selected_bg = Color {
            a: if dark { 0.20 } else { 0.10 },
            ..accent
        };

        dropdown::menu::Appearance {
            text_color: fg,
            background: Background::Color(bg),
            border_width: 0.0,
            border_radius: 6.0.into(),
            border_color: Color::TRANSPARENT,

            hovered_text_color: fg,
            hovered_background: Background::Color(hover_bg),

            selected_text_color: accent,
            selected_background: Background::Color(selected_bg),

            description_color: cosmic.primary.component.on_disabled.into(),
        }
    }
}
