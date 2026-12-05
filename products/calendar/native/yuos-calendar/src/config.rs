// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{BTreeMap, BTreeSet};

use cosmic::cosmic_config::{
    self, cosmic_config_derive::CosmicConfigEntry, ConfigGet, CosmicConfigEntry,
};
use cosmic::theme;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const YUOS_THEME_MODE_ID: &str = "com.yuos.Theme.Mode";

#[derive(Debug, Default, Clone, Copy, Deserialize, Serialize, Eq, PartialEq)]
pub enum AppTheme {
    #[default]
    System,
    Dark,
    Light,
}

impl AppTheme {
    pub const OPTIONS: [Self; 3] = [Self::System, Self::Dark, Self::Light];

    pub fn theme(self) -> theme::Theme {
        let dark = match self {
            Self::System => cosmic_config::Config::new(YUOS_THEME_MODE_ID, 1)
                .and_then(|config| config.get::<bool>("is_dark"))
                .unwrap_or(false),
            Self::Dark => true,
            Self::Light => false,
        };
        if dark {
            theme::Theme::dark()
        } else {
            theme::Theme::light()
        }
    }
}

#[derive(Debug, Default, Clone, CosmicConfigEntry, Eq, PartialEq)]
#[version = 1]
pub struct Config {
    demo: String,
    pub display_timezone: String,
    pub app_theme: AppTheme,
    pub photon_endpoint: String,
    pub disabled_accounts: BTreeSet<Uuid>,
    pub hidden_remote_calendars: BTreeMap<Uuid, BTreeSet<String>>,
}

impl Config {
    pub(crate) fn remote_calendar_hidden(&self, account_id: Uuid, calendar_id: &str) -> bool {
        self.hidden_remote_calendars
            .get(&account_id)
            .is_some_and(|calendars| calendars.contains(calendar_id))
    }
}
