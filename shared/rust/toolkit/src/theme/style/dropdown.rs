// Copyright 2023 System76 <info@system76.com>
// SPDX-License-Identifier: MPL-2.0

use crate::Theme;
use crate::widget::dropdown;
use iced::{Background, Color};

impl dropdown::menu::StyleSheet for Theme {
    type Style = ();

    fn appearance(&self, _style: &Self::Style) -> dropdown::menu::Appearance {
        let cosmic = self.cosmic();
        let dark = cosmic.is_dark;
        let accent: Color = cosmic.accent.base.into();
        let fg = if dark {
            Color::from_rgb(0xF5 as f32 / 255.0, 0xF5 as f32 / 255.0, 0xF7 as f32 / 255.0)
        } else {
            Color::from_rgb(0x1D as f32 / 255.0, 0x1D as f32 / 255.0, 0x1F as f32 / 255.0)
        };
        let bg = if dark {
            Color::from_rgb(0x2A as f32 / 255.0, 0x2A as f32 / 255.0, 0x2E as f32 / 255.0)
        } else {
            Color::WHITE
        };

        dropdown::menu::Appearance {
            text_color: fg,
            background: Background::Color(bg),
            border_width: 0.0,
            border_radius: 5.0.into(),
            border_color: Color::TRANSPARENT,

            // macOS NSMenu: solid system blue highlight with white text on hover.
            hovered_text_color: Color::WHITE,
            hovered_background: Background::Color(accent),

            // Selected item without hover uses a left checkmark and plain background.
            selected_text_color: fg,
            selected_background: Background::Color(Color::TRANSPARENT),

            description_color: cosmic.primary.component.on_disabled.into(),
        }
    }
}
