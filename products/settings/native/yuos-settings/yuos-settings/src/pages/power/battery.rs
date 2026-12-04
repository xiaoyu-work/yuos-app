// SPDX-License-Identifier: GPL-3.0-only

use serde_json::{Value, json};

use crate::pages::extra::{Row, Spec};

pub struct Battery;

fn battery_dir() -> Option<std::path::PathBuf> {
    std::fs::read_dir("/sys/class/power_supply")
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .find(|path| {
            std::fs::read_to_string(path.join("type")).is_ok_and(|t| t.trim() == "Battery")
        })
}

fn read(dir: &std::path::Path, name: &str) -> Option<String> {
    std::fs::read_to_string(dir.join(name))
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn number(dir: &std::path::Path, name: &str) -> Option<f64> {
    read(dir, name)?.parse().ok()
}

const WARN_LEVELS: [u8; 5] = [0, 10, 15, 20, 30];

impl Spec for Battery {
    const ID: &'static str = "battery";
    const ICON: &'static str = "battery-good-symbolic";

    fn title() -> String {
        fl!("battery-page")
    }

    fn description() -> String {
        fl!("battery-page-description")
    }

    fn rows() -> Vec<Row> {
        let mut rows = Vec::new();
        if let Some(dir) = battery_dir() {
            let full = number(&dir, "energy_full").or_else(|| number(&dir, "charge_full"));
            let design =
                number(&dir, "energy_full_design").or_else(|| number(&dir, "charge_full_design"));
            if let (Some(full), Some(design)) = (full, design)
                && design > 0.0
            {
                rows.push(Row::info(
                    fl!("battery-health"),
                    format!("{:.0}%", (full / design * 100.0).min(100.0)),
                ));
            }
            if let Some(cycles) = read(&dir, "cycle_count").filter(|c| c != "0") {
                rows.push(Row::info(fl!("battery-cycles"), cycles));
            }
            if let Some(status) = read(&dir, "status") {
                rows.push(Row::info(fl!("battery-status"), status));
            }
            let model = [read(&dir, "manufacturer"), read(&dir, "technology")]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" · ");
            if !model.is_empty() {
                rows.push(Row::info(fl!("battery-model"), model));
            }
        } else {
            rows.push(Row::Note(fl!("battery-none")));
        }

        let current = crate::shell_config::get("general.battery.warnLevels")
            .and_then(|levels| levels.as_array().cloned())
            .map_or(Some(3), |levels| {
                let level = levels
                    .iter()
                    .filter(|l| !l["critical"].as_bool().unwrap_or(false))
                    .filter_map(|l| l["level"].as_u64())
                    .max()
                    .unwrap_or(0);
                WARN_LEVELS.iter().position(|w| u64::from(*w) == level)
            });
        let labels = WARN_LEVELS
            .iter()
            .map(|level| {
                if *level == 0 {
                    fl!("battery-warning-off")
                } else {
                    format!("{level}%")
                }
            })
            .collect();
        rows.push(Row::choice(
            fl!("battery-warning"),
            labels,
            current,
            |index| {
                let level = WARN_LEVELS[index];
                let levels: Value = if level == 0 {
                    json!([])
                } else {
                    json!([
                        {"level": level, "message": "Plug in the charger soon.", "icon": "battery_android_frame_2"},
                        {"level": 5, "message": "Plug in the charger now.", "icon": "battery_android_alert", "critical": true}
                    ])
                };
                crate::shell_config::set("general.battery.warnLevels", levels)
            },
        ));
        rows.push(Row::shell_toggle(
            fl!("battery-charger-toasts"),
            "utilities.toasts.chargingChanged",
            true,
        ));
        rows
    }
}

pub type Page = crate::pages::extra::Page<Battery>;
