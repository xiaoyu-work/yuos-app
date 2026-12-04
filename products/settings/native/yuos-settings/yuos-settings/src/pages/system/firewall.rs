// SPDX-License-Identifier: GPL-3.0-only

//! Inbound firewall through nftables. The page generates `/etc/nftables.conf`
//! and installs it with `pkexec`, which asks for the administrator password.

use crate::pages::extra::{Row, Spec};
use crate::shell_config;

pub struct Firewall;

const CONFIG: &str = "/etc/nftables.conf";
const ON: &str = "# yuos-firewall on";
const SSH: &str = "# yuos-allow-ssh";
const AIRDROP: &str = "# yuos-allow-airdrop";

#[derive(Clone, Copy)]
struct State {
    on: bool,
    ssh: bool,
    airdrop: bool,
}

fn state() -> State {
    let text = std::fs::read_to_string(CONFIG).unwrap_or_default();
    let managed = text.contains("# yuos-firewall");
    State {
        on: text.contains(ON)
            && shell_config::run("systemctl", &["is-enabled", "nftables"])
                .is_ok_and(|out| out.trim() == "enabled"),
        ssh: !managed || text.contains(SSH),
        airdrop: !managed || text.contains(AIRDROP),
    }
}

fn ruleset(state: State) -> String {
    let mut text = String::from("#!/usr/sbin/nft -f\n");
    text.push_str(if state.on { ON } else { "# yuos-firewall off" });
    text.push('\n');
    if state.ssh {
        text += &format!("{SSH}\n");
    }
    if state.airdrop {
        text += &format!("{AIRDROP}\n");
    }
    text.push_str("flush ruleset\n\ntable inet filter {\n\tchain input {\n");
    if state.on {
        text.push_str(
            "\t\ttype filter hook input priority filter; policy drop;\n\
             \t\tct state established,related accept\n\
             \t\tct state invalid drop\n\
             \t\tiif lo accept\n\
             \t\tmeta l4proto { icmp, ipv6-icmp } accept\n\
             \t\tudp dport { 68, 546, 5353 } accept\n",
        );
        if state.ssh {
            text.push_str("\t\ttcp dport 22 accept\n");
        }
        if state.airdrop {
            text.push_str("\t\tiifname \"awdl0\" tcp dport { 8770, 8771 } accept\n");
        }
    } else {
        text.push_str("\t\ttype filter hook input priority filter;\n");
    }
    text.push_str("\t}\n\tchain forward {\n\t\ttype filter hook forward priority filter;");
    text.push_str(if state.on { " policy drop;\n" } else { "\n" });
    text.push_str("\t}\n\tchain output {\n\t\ttype filter hook output priority filter;\n\t}\n}\n");
    text
}

fn apply(state: State) -> Result<(), String> {
    let path = dirs::runtime_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("yuos-firewall.nft");
    std::fs::write(&path, ruleset(state)).map_err(|e| e.to_string())?;
    let enable = if state.on { "enable" } else { "disable" };
    let result = shell_config::run(
        "pkexec",
        &[
            "/bin/sh",
            "-c",
            &format!(
                "install -m 644 \"$0\" {CONFIG} && /usr/sbin/nft -f {CONFIG} && systemctl {enable} nftables"
            ),
            &path.to_string_lossy(),
        ],
    );
    let _ = std::fs::remove_file(path);
    result.map(|_| ())
}

impl Spec for Firewall {
    const ID: &'static str = "firewall";
    const ICON: &'static str = "network-wired-symbolic";

    fn title() -> String {
        fl!("firewall")
    }

    fn description() -> String {
        fl!("firewall-description")
    }

    fn rows() -> Vec<Row> {
        let current = state();
        let mut rows = vec![Row::toggle(fl!("firewall"), current.on, move |on| {
            apply(State { on, ..state() })
        })];
        rows.push(Row::Note(fl!("firewall-note")));
        if current.on {
            rows.push(Row::toggle(fl!("firewall-ssh"), current.ssh, |ssh| {
                apply(State { ssh, ..state() })
            }));
            rows.push(Row::toggle(fl!("firewall-airdrop"), current.airdrop, |airdrop| {
                apply(State { airdrop, ..state() })
            }));
        }
        rows
    }
}

pub type Page = crate::pages::extra::Page<Firewall>;
