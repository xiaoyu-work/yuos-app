// SPDX-License-Identifier: GPL-3.0-only
//! The logged-in user's desktop preferences, read and written directly with cosmic-config.

use cosmic::cosmic_config as local;
pub use local::{ConfigGet, ConfigSet, CosmicConfigEntry, Error};
use std::borrow::Cow;
use std::sync::Arc;

/// Upstream shared config types keep their upstream IDs; Yu OS components use `com.yuos.*`.
fn canonical_id(id: &str) -> &str {
    match id {
        id if id == cosmic_settings_config::shortcuts::ID => "com.yuos.Settings.Shortcuts",
        id if id == cosmic_settings_config::window_rules::ID => "com.yuos.Settings.WindowRules",
        id if id == cosmic_bg_config::NAME => "com.yuos.Background",
        id if id == cosmic_settings_daemon_config::NAME => "com.yuos.SettingsDaemon",
        "com.system76.CosmicPanel" => "com.yuos.Panel",
        "com.system76.CosmicPanel.Panel" => "com.yuos.Panel.Panel",
        "com.system76.CosmicPanel.Dock" => "com.yuos.Panel.Dock",
        _ => id,
    }
}

#[derive(Clone, Debug)]
pub struct Config(local::Config);

impl std::ops::Deref for Config {
    type Target = local::Config;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl Config {
    pub fn new(id: &str, version: u64) -> Result<Self, Error> {
        local::Config::new(canonical_id(id), version).map(Self)
    }

    pub fn system(id: &str, version: u64) -> Result<Self, Error> {
        local::Config::system(canonical_id(id), version).map(Self)
    }

    pub fn new_state(id: &str, version: u64) -> Result<Self, Error> {
        local::Config::new_state(canonical_id(id), version).map(Self)
    }

    pub fn entry<T: CosmicConfigEntry>(&self) -> Result<T, Error> {
        read_entry(&self.0)
    }

    pub fn write_entry<T: CosmicConfigEntry>(&self, entry: &T) -> Result<(), Error> {
        entry.write_entry(&self.0)
    }

    pub fn edit<T: Clone + CosmicConfigEntry, R>(
        &self,
        value: &mut T,
        change: impl FnOnce(&mut T, &local::Config) -> Result<R, Error>,
    ) -> Result<R, Error> {
        change(value, &self.0)
    }

    pub fn edit_raw<T: Clone, R>(
        &self,
        value: &mut T,
        change: impl FnOnce(&mut T, &local::Config) -> Result<R, Error>,
    ) -> Result<R, Error> {
        change(value, &self.0)
    }
}

impl ConfigGet for Config {
    fn get<T: serde::de::DeserializeOwned>(&self, key: &str) -> Result<T, Error> {
        self.0.get(key)
    }

    fn get_local<T: serde::de::DeserializeOwned>(&self, key: &str) -> Result<T, Error> {
        self.0.get_local(key)
    }

    fn get_system_default<T: serde::de::DeserializeOwned>(&self, key: &str) -> Result<T, Error> {
        self.0.get_system_default(key)
    }
}

impl ConfigSet for Config {
    fn set<T: serde::Serialize>(&self, key: &str, value: T) -> Result<(), Error> {
        self.0.set(key, value)
    }
}

/// Missing keys fall back to defaults; any other read error is reported.
fn read_entry<T: CosmicConfigEntry>(config: &local::Config) -> Result<T, Error> {
    match T::get_entry(config) {
        Ok(value) => Ok(value),
        Err((errors, value)) => match errors.into_iter().find(|error| {
            !matches!(error, Error::NotFound | Error::NoConfigDirectory)
                && !matches!(error, Error::GetKey(_, cause) if cause.kind() == std::io::ErrorKind::NotFound)
        }) {
            Some(error) => Err(error),
            None => Ok(value),
        },
    }
}

pub fn theme() -> Result<cosmic::Theme, Error> {
    let mode = Config::new(cosmic::cosmic_theme::THEME_MODE_ID, 1)?
        .entry::<cosmic::cosmic_theme::ThemeMode>()?;
    let id = if mode.is_dark {
        cosmic::cosmic_theme::DARK_THEME_ID
    } else {
        cosmic::cosmic_theme::LIGHT_THEME_ID
    };
    let theme = Config::new(id, 1)?.entry::<cosmic::cosmic_theme::Theme>()?;
    Ok(cosmic::Theme {
        theme_type: cosmic::theme::ThemeType::Custom(Arc::new(theme)),
        ..cosmic::Theme::default()
    })
}

pub fn watch<T>(id: &'static str) -> cosmic::iced::Subscription<local::Update<T>>
where
    T: 'static + Send + Sync + PartialEq + Clone + CosmicConfigEntry,
{
    local::config_subscription(id, Cow::Borrowed(canonical_id(id)), T::VERSION)
}

pub fn watch_state<T>(id: &'static str) -> cosmic::iced::Subscription<local::Update<T>>
where
    T: 'static + Send + Sync + PartialEq + Clone + CosmicConfigEntry,
{
    local::config_state_subscription(id, Cow::Borrowed(canonical_id(id)), T::VERSION)
}

#[cfg(feature = "wayland")]
pub fn panel(name: &str) -> Result<Config, Error> {
    Config::new(&format!("com.yuos.Panel.{name}"), 1)
}

#[cfg(feature = "wayland")]
pub fn panels() -> Result<cosmic_panel_config::CosmicPanelContainerConfig, Error> {
    let names = Config::new("com.yuos.Panel", 1)?.get::<Vec<String>>("entries")?;
    let mut config_list = Vec::new();
    for name in names {
        let helper = panel(&name)?;
        config_list.push(
            cosmic_panel_config::CosmicPanelConfig::get_entry(&helper)
                .unwrap_or_else(|(_, value)| value),
        );
    }
    Ok(cosmic_panel_config::CosmicPanelContainerConfig { config_list })
}

#[cfg(feature = "wayland")]
pub fn write_panels(config: &cosmic_panel_config::CosmicPanelContainerConfig) -> Result<(), Error> {
    for entry in &config.config_list {
        panel(&entry.name)?.write_entry(entry)?;
    }
    Config::new("com.yuos.Panel", 1)?.set(
        "entries",
        config
            .config_list
            .iter()
            .map(|entry| entry.name.as_str())
            .collect::<Vec<_>>(),
    )
}
