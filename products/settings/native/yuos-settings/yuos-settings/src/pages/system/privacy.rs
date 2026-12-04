// SPDX-License-Identifier: GPL-3.0-only

use crate::pages::extra::{Row, Spec};
use crate::shell_config;

pub struct Privacy;

const SCHEMA: &str = "org.gnome.desktop.privacy";
const AGES: [i32; 4] = [1, 7, 30, -1];

fn get(key: &str) -> String {
    shell_config::run("gsettings", &["get", SCHEMA, key])
        .unwrap_or_default()
        .trim()
        .to_owned()
}

fn set(key: &str, value: &str) -> Result<(), String> {
    shell_config::run("gsettings", &["set", SCHEMA, key, value]).map(|_| ())
}

impl Spec for Privacy {
    const ID: &'static str = "privacy";
    const ICON: &'static str = "preferences-system-privacy-symbolic";

    fn title() -> String {
        fl!("privacy")
    }

    fn description() -> String {
        fl!("privacy-description")
    }

    fn rows() -> Vec<Row> {
        let remember = get("remember-recent-files") == "true";
        let age = get("recent-files-max-age").parse::<i32>().unwrap_or(-1);
        let mut rows = vec![Row::toggle(fl!("privacy-recent"), remember, |on| {
            set("remember-recent-files", &on.to_string())
        })];
        if remember {
            rows.push(Row::choice(
                fl!("privacy-recent-age"),
                vec![
                    fl!("privacy-day"),
                    fl!("privacy-week"),
                    fl!("privacy-month"),
                    fl!("privacy-forever"),
                ],
                AGES.iter().position(|a| *a == age),
                |index| set("recent-files-max-age", &AGES[index].to_string()),
            ));
        }
        rows.push(Row::button(fl!("privacy-clear-recent"), || {
            let path = dirs::data_dir().unwrap_or_default().join("recently-used.xbel");
            std::fs::write(
                path,
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<xbel version=\"1.0\"\n      xmlns:bookmark=\"http://www.freedesktop.org/standards/desktop-bookmarks\"\n      xmlns:mime=\"http://www.freedesktop.org/standards/shared-mime-info\"\n>\n</xbel>\n",
            )
            .map(|()| fl!("privacy-cleared"))
            .map_err(|e| e.to_string())
        }));
        rows.push(Row::button(fl!("privacy-clear-thumbnails"), || {
            let path = dirs::cache_dir().unwrap_or_default().join("thumbnails");
            match std::fs::remove_dir_all(path) {
                Ok(()) => Ok(fl!("privacy-cleared")),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(fl!("privacy-cleared")),
                Err(e) => Err(e.to_string()),
            }
        }));
        rows.push(Row::Note(fl!("privacy-permissions-note")));
        rows
    }
}

pub type Page = crate::pages::extra::Page<Privacy>;
