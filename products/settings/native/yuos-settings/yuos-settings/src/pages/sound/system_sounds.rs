// SPDX-License-Identifier: GPL-3.0-only

//! Desktop event sounds. The shell skips playback while the matching flag file
//! exists under `~/.config/yuos`.

use std::path::PathBuf;

use crate::pages::extra::{Row, Spec};

pub struct SystemSounds;

fn flag(name: &str) -> PathBuf {
    dirs::config_dir().unwrap_or_default().join("yuos").join(name)
}

fn set(name: &'static str) -> impl Fn(bool) -> Result<(), String> + Send + Sync + 'static {
    move |on| {
        let path = flag(name);
        if on {
            std::fs::remove_file(&path).or_else(|e| match e.kind() {
                std::io::ErrorKind::NotFound => Ok(()),
                _ => Err(e),
            })
        } else {
            std::fs::create_dir_all(path.parent().unwrap()).and_then(|_| std::fs::write(&path, ""))
        }
        .map_err(|e| e.to_string())
    }
}

impl Spec for SystemSounds {
    const ID: &'static str = "system-sounds";
    const ICON: &'static str = "audio-volume-high-symbolic";

    fn title() -> String {
        fl!("system-sounds")
    }

    fn description() -> String {
        fl!("system-sounds-description")
    }

    fn rows() -> Vec<Row> {
        let on = !flag("sounds-off").exists();
        let mut rows = vec![Row::toggle(fl!("system-sounds-enable"), on, set("sounds-off"))];
        if on {
            rows.push(Row::button(fl!("system-sounds-test"), || {
                crate::shell_config::run(
                    "/usr/bin/pw-play",
                    &["--media-role", "Notification", "/usr/share/yuos/sounds/notification.wav"],
                )
                .map(|_| String::new())
            }));
        }
        rows.push(Row::toggle(
            fl!("system-sounds-startup"),
            !flag("startup-sound-off").exists(),
            set("startup-sound-off"),
        ));
        rows
    }
}

pub type Page = crate::pages::extra::Page<SystemSounds>;
