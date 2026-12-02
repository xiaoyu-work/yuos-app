// SPDX-License-Identifier: GPL-3.0-only
//! Ask Yu launches for the current Settings page or search.

use serde::Serialize;
use yuos_sdk::ask_yu;

#[derive(Serialize)]
struct SettingsPageContext<'a> {
    page: &'a str,
    title: &'a str,
}

impl ask_yu::Context for SettingsPageContext<'_> {
    const APP_ID: &'static str = "yuos-settings";
}

#[derive(Serialize)]
struct SettingsSearchContext<'a> {
    mode: &'static str,
    query: &'a str,
}

impl ask_yu::Context for SettingsSearchContext<'_> {
    const APP_ID: &'static str = "yuos-settings";
}

pub fn ask_yu_page(page: &str, title: &str) -> Result<(), ask_yu::LaunchError> {
    ask_yu::launch(&SettingsPageContext { page, title })
}

pub fn ask_yu_search(query: &str) -> Result<(), ask_yu::LaunchError> {
    ask_yu::launch(&SettingsSearchContext {
        mode: "search",
        query,
    })
}
