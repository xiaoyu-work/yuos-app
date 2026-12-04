// SPDX-License-Identifier: GPL-3.0-only

use crate::pages::extra::{Row, Spec};
use crate::shell_config;

pub struct Security;

fn read(path: &str) -> String {
    std::fs::read_to_string(path).unwrap_or_default().trim().to_owned()
}

fn on_off(on: bool) -> String {
    if on { fl!("security-on") } else { fl!("security-off") }
}

impl Spec for Security {
    const ID: &'static str = "device-security";
    const ICON: &'static str = "security-high-symbolic";

    fn title() -> String {
        fl!("security")
    }

    fn description() -> String {
        fl!("security-description")
    }

    fn rows() -> Vec<Row> {
        let secure_boot = shell_config::run("mokutil", &["--sb-state"])
            .is_ok_and(|out| out.contains("SecureBoot enabled"));
        let tpm = read("/sys/class/tpm/tpm0/tpm_version_major");
        let root = shell_config::run("findmnt", &["-no", "SOURCE", "/"]).unwrap_or_default();
        let encrypted = shell_config::run("lsblk", &["-no", "TYPE", "-s", root.trim()])
            .is_ok_and(|out| out.lines().any(|t| t.trim() == "crypt"));
        let lockdown = read("/sys/kernel/security/lockdown");
        let lockdown = lockdown
            .split_whitespace()
            .find_map(|m| m.strip_prefix('[')?.strip_suffix(']'))
            .unwrap_or("none")
            .to_owned();
        vec![
            Row::info(fl!("security-secure-boot"), on_off(secure_boot)),
            Row::info(
                fl!("security-tpm"),
                if tpm.is_empty() { fl!("security-none") } else { format!("TPM {tpm}.0") },
            ),
            Row::info(fl!("security-encryption"), on_off(encrypted)),
            Row::info(fl!("security-apparmor"), on_off(read("/sys/module/apparmor/parameters/enabled") == "Y")),
            Row::info(fl!("security-lockdown"), lockdown),
            Row::button(fl!("security-firmware-check"), || {
                let _ = shell_config::run("fwupdmgr", &["refresh"]);
                let out = shell_config::run("fwupdmgr", &["get-updates", "--json"])?;
                let json: serde_json::Value =
                    serde_json::from_str(&out).map_err(|e| e.to_string())?;
                let devices: Vec<String> = json["Devices"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|d| d["Name"].as_str().map(str::to_owned))
                    .collect();
                Ok(if devices.is_empty() {
                    fl!("security-firmware-current")
                } else {
                    fl!("security-firmware-updates", devices = devices.join(", "))
                })
            }),
        ]
    }
}

pub type Page = crate::pages::extra::Page<Security>;
