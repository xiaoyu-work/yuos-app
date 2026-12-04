// SPDX-License-Identifier: GPL-3.0-only

use crate::pages::extra::{Row, Spec};
use crate::shell_config;

pub struct Sharing;

impl Spec for Sharing {
    const ID: &'static str = "sharing";
    const ICON: &'static str = "network-server-symbolic";

    fn title() -> String {
        fl!("sharing")
    }

    fn description() -> String {
        fl!("sharing-description")
    }

    fn rows() -> Vec<Row> {
        let ssh = shell_config::run("systemctl", &["is-active", "ssh"])
            .is_ok_and(|out| out.trim() == "active");
        let mut rows = vec![Row::toggle(fl!("sharing-ssh"), ssh, |on| {
            let action = if on { "enable" } else { "disable" };
            shell_config::run("pkexec", &["systemctl", action, "--now", "ssh"]).map(|_| ())
        })];
        if ssh {
            let user = std::env::var("USER").unwrap_or_default();
            let addresses = shell_config::run("hostname", &["-I"]).unwrap_or_default();
            for address in addresses.split_whitespace().filter(|a| !a.contains(':')) {
                rows.push(Row::info(fl!("sharing-connect"), format!("ssh {user}@{address}")));
            }
        }
        rows.push(Row::Note(fl!("sharing-note")));
        rows
    }
}

pub type Page = crate::pages::extra::Page<Sharing>;
