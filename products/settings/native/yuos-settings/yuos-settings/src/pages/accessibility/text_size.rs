// SPDX-License-Identifier: GPL-3.0-only

//! Text size: scales desktop shell text and GTK application text together.

use serde_json::json;

use crate::pages::extra::{Row, Spec};
use crate::shell_config;

pub struct TextSize;

const SCALES: [f64; 5] = [0.9, 1.0, 1.15, 1.3, 1.5];

fn set(index: usize) -> Result<(), String> {
    let scale = SCALES[index];
    shell_config::set("appearance.font.scale", json!(scale))?;
    shell_config::run(
        "gsettings",
        &["set", "org.gnome.desktop.interface", "text-scaling-factor", &scale.to_string()],
    )
    .map(|_| ())
}

impl Spec for TextSize {
    const ID: &'static str = "text-size";
    const ICON: &'static str = "preferences-desktop-font-symbolic";

    fn title() -> String {
        fl!("text-size")
    }

    fn description() -> String {
        fl!("text-size-description")
    }

    fn rows() -> Vec<Row> {
        let current = shell_config::get("appearance.font.scale")
            .and_then(|v| v.as_f64())
            .unwrap_or(1.0);
        let selected = SCALES.iter().position(|s| (s - current).abs() < 0.01);
        let labels = SCALES.iter().map(|s| format!("{}%", (s * 100.0).round())).collect();
        vec![Row::choice(fl!("text-size"), labels, selected, set)]
    }
}

pub type Page = crate::pages::extra::Page<TextSize>;
