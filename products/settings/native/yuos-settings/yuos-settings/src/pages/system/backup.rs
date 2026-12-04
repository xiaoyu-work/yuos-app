// SPDX-License-Identifier: GPL-3.0-only

//! Home folder backup to an external drive with rsync, optionally daily
//! through a systemd user timer.

use std::path::PathBuf;

use crate::pages::extra::{Row, Spec};
use crate::shell_config;

pub struct Backup;

const UNIT: &str = "yuos-backup";

fn config_path() -> PathBuf {
    dirs::config_dir().unwrap_or_default().join("yuos/backup-destination")
}

fn drives() -> Vec<String> {
    std::fs::read_to_string("/proc/mounts")
        .unwrap_or_default()
        .lines()
        .filter_map(|line| line.split_whitespace().nth(1))
        .filter(|mount| mount.starts_with("/media/") || mount.starts_with("/run/media/"))
        .map(|mount| mount.replace("\\040", " "))
        .collect()
}

fn destination() -> Option<String> {
    let saved = std::fs::read_to_string(config_path()).ok()?;
    let saved = saved.trim();
    drives().into_iter().find(|d| d == saved)
}

fn target(drive: &str) -> PathBuf {
    PathBuf::from(drive)
        .join("Yu OS Backup")
        .join(std::env::var("USER").unwrap_or_default())
}

/// Shell command that copies the home folder and records completion.
fn command(drive: &str) -> String {
    let home = dirs::home_dir().unwrap_or_default();
    let target = target(drive);
    format!(
        "mkdir -p '{t}' && rsync -a --exclude=.cache --exclude=.local/share/Trash '{h}/' '{t}/home/' && touch '{t}/.last-backup'",
        h = home.display(),
        t = target.display(),
    )
}

fn timer_enabled() -> bool {
    shell_config::run("systemctl", &["--user", "is-enabled", &format!("{UNIT}.timer")])
        .is_ok_and(|out| out.trim() == "enabled")
}

fn set_timer(on: bool) -> Result<(), String> {
    let dir = dirs::config_dir().unwrap_or_default().join("systemd/user");
    if on {
        let drive = destination().ok_or_else(|| fl!("backup-no-drive"))?;
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        std::fs::write(
            dir.join(format!("{UNIT}.service")),
            format!(
                "[Unit]\nDescription=Yu OS home backup\nConditionPathIsMountPoint={drive}\n\n[Service]\nType=oneshot\nExecStart=/bin/sh -c \"{}\"\n",
                command(&drive).replace('"', "\\\"")
            ),
        )
        .map_err(|e| e.to_string())?;
        std::fs::write(
            dir.join(format!("{UNIT}.timer")),
            "[Unit]\nDescription=Daily Yu OS home backup\n\n[Timer]\nOnCalendar=daily\nPersistent=true\n\n[Install]\nWantedBy=timers.target\n",
        )
        .map_err(|e| e.to_string())?;
        shell_config::run("systemctl", &["--user", "daemon-reload"])?;
        shell_config::run("systemctl", &["--user", "enable", "--now", &format!("{UNIT}.timer")])
            .map(|_| ())
    } else {
        shell_config::run("systemctl", &["--user", "disable", "--now", &format!("{UNIT}.timer")])
            .map(|_| ())
    }
}

impl Spec for Backup {
    const ID: &'static str = "backup";
    const ICON: &'static str = "drive-removable-media-symbolic";

    fn title() -> String {
        fl!("backup")
    }

    fn description() -> String {
        fl!("backup-description")
    }

    fn rows() -> Vec<Row> {
        let drives = drives();
        if drives.is_empty() {
            return vec![Row::Note(fl!("backup-connect"))];
        }
        let current = destination();
        let selected = current.as_ref().and_then(|c| drives.iter().position(|d| d == c));
        let mut rows = vec![Row::choice(
            fl!("backup-destination"),
            drives.clone(),
            selected,
            move |index| {
                let path = config_path();
                std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
                std::fs::write(path, &drives[index]).map_err(|e| e.to_string())?;
                if timer_enabled() { set_timer(true) } else { Ok(()) }
            },
        )];
        let Some(drive) = current else {
            return rows;
        };
        let last = std::fs::metadata(target(&drive).join(".last-backup"))
            .and_then(|m| m.modified())
            .map(|t| chrono::DateTime::<chrono::Local>::from(t).format("%Y-%m-%d %H:%M").to_string())
            .unwrap_or_else(|_| fl!("backup-never"));
        rows.push(Row::info(fl!("backup-last"), last));
        rows.push(Row::toggle(fl!("backup-daily"), timer_enabled(), set_timer));
        rows.push(Row::button(fl!("backup-now"), move || {
            shell_config::run("/bin/sh", &["-c", &command(&drive)]).map(|_| fl!("backup-done"))
        }));
        rows
    }
}

pub type Page = crate::pages::extra::Page<Backup>;
