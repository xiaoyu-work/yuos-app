// SPDX-License-Identifier: GPL-3.0-only

use std::process::Command;

use crate::display_settings::hypr_eval;
use crate::pages::extra::{Row, Spec};

pub struct OnlineAccounts;

const PROVIDERS: [(&str, &str, &str); 2] = [
    ("google", "Google", "GOOGLE"),
    ("microsoft", "Microsoft", "MICROSOFT"),
];

fn credential(args: &[&str]) -> Result<serde_json::Value, String> {
    let output = Command::new("/usr/local/bin/yu")
        .env_remove("YUOS_DATA_DIR")
        .env_remove("YUOS_CREDENTIALS_DIR")
        .env("YUOS_APP_ID", "yuos-settings")
        .arg("credential")
        .args(args)
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
    }
    serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())
}

fn stored() -> Vec<String> {
    credential(&["list", "--namespace", "default"])
        .ok()
        .and_then(|value| {
            value["credentials"].as_array().map(|items| {
                items
                    .iter()
                    .filter_map(|item| item["name"].as_str().map(str::to_owned))
                    .collect()
            })
        })
        .unwrap_or_default()
}

fn launch(command: &str) -> Result<String, String> {
    hypr_eval(&format!("hl.exec_cmd({command:?})")).map(|()| String::new())
}

impl Spec for OnlineAccounts {
    const ID: &'static str = "online-accounts";
    const ICON: &'static str = "goa-panel-symbolic";

    fn title() -> String {
        fl!("online-accounts")
    }

    fn description() -> String {
        fl!("online-accounts-description")
    }

    fn rows() -> Vec<Row> {
        let names = stored();
        let mut rows = Vec::new();
        for (id, label, prefix) in PROVIDERS {
            let refresh = format!("{prefix}_REFRESH_TOKEN");
            let connected = names.contains(&refresh);
            rows.push(Row::Heading(label.to_owned()));
            rows.push(Row::info(
                fl!("online-accounts-status"),
                if connected {
                    fl!("online-accounts-connected")
                } else {
                    fl!("online-accounts-not-connected")
                },
            ));
            if connected {
                rows.push(Row::button(fl!("online-accounts-sign-out"), move || {
                    for name in [format!("{prefix}_ACCESS_TOKEN"), refresh.clone()] {
                        credential(&["revoke", &name, "--namespace", "default"])?;
                    }
                    Ok(String::new())
                }));
            } else {
                rows.push(Row::button(fl!("online-accounts-sign-in"), move || {
                    launch(&format!(
                        "yuos-term -e sh -c 'yu credential oauth-login {id}; printf \"\\n[Enter]\"; read _'"
                    ))
                }));
            }
        }
        rows.push(Row::Heading(fl!("online-accounts-mail")));
        rows.push(Row::button(fl!("online-accounts-mail-open"), || launch("yuos-mail")));
        rows.push(Row::Note(fl!("online-accounts-note")));
        rows
    }
}

pub type Page = crate::pages::extra::Page<OnlineAccounts>;
