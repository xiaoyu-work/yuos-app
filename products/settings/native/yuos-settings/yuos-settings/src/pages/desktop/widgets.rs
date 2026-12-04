// SPDX-License-Identifier: GPL-3.0-only

use serde_json::{Value, json};

use crate::pages::extra::{Row, Spec};

pub struct Widgets;

impl Spec for Widgets {
    const ID: &'static str = "desktop-widgets";
    const ICON: &'static str = "preferences-desktop-symbolic";

    fn title() -> String {
        fl!("widgets-page")
    }

    fn description() -> String {
        fl!("widgets-page-description")
    }

    fn rows() -> Vec<Row> {
        let positions = [
            "top-left",
            "top-right",
            "middle-center",
            "bottom-left",
            "bottom-center",
            "bottom-right",
        ];
        let position_labels = vec![
            fl!("widgets-position-top-left"),
            fl!("widgets-position-top-right"),
            fl!("widgets-position-center"),
            fl!("widgets-position-bottom-left"),
            fl!("widgets-position-bottom-center"),
            fl!("widgets-position-bottom-right"),
        ];
        let toast = |label: String, key: &'static str, default: bool| {
            Row::shell_toggle(label, key, default)
        };
        vec![
            Row::Heading(fl!("widgets-clock")),
            Row::shell_toggle(
                fl!("widgets-clock-show"),
                "background.desktopClock.enabled",
                false,
            ),
            Row::shell_choice(
                fl!("widgets-clock-position"),
                "background.desktopClock.position",
                positions.iter().map(|p| json!(p)).collect(),
                position_labels,
                json!("bottom-right"),
            ),
            Row::shell_choice(
                fl!("widgets-clock-size"),
                "background.desktopClock.scale",
                vec![json!(0.75), json!(1.0), json!(1.5), json!(2.0)],
                vec![
                    fl!("widgets-small"),
                    fl!("widgets-medium"),
                    fl!("widgets-large"),
                    fl!("widgets-extra-large"),
                ],
                json!(1.0),
            ),
            Row::Heading(fl!("widgets-osd")),
            Row::shell_toggle(fl!("widgets-osd-show"), "osd.enabled", true),
            Row::shell_choice(
                fl!("widgets-osd-delay"),
                "osd.hideDelay",
                [1000, 2000, 3000, 5000].map(Value::from).to_vec(),
                ["1 s", "2 s", "3 s", "5 s"].map(String::from).to_vec(),
                json!(2000),
            ),
            Row::Heading(fl!("widgets-alerts")),
            toast(fl!("widgets-alert-caps"), "utilities.toasts.capsLockChanged", true),
            toast(fl!("widgets-alert-numlock"), "utilities.toasts.numLockChanged", true),
            toast(fl!("widgets-alert-layout"), "utilities.toasts.kbLayoutChanged", true),
            toast(fl!("widgets-alert-output"), "utilities.toasts.audioOutputChanged", true),
            toast(fl!("widgets-alert-input"), "utilities.toasts.audioInputChanged", true),
            toast(fl!("widgets-alert-vpn"), "utilities.toasts.vpnChanged", true),
            toast(fl!("widgets-alert-dnd"), "utilities.toasts.dndChanged", true),
            toast(fl!("widgets-alert-playing"), "utilities.toasts.nowPlaying", false),
        ]
    }
}

pub type Page = crate::pages::extra::Page<Widgets>;
