// Copyright 2023 System76 <info@system76.com>
// SPDX-License-Identifier: GPL-3.0-only

use crate::app;
use crate::owner_config::{self as cosmic_config, ConfigGet, ConfigSet};
use cosmic::Task;
use cosmic_comp_config::input::{
    AccelConfig, AccelProfile, ClickMethod, InputConfig, ScrollConfig, ScrollMethod, TapButtonMap,
    TapConfig,
};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use yuos_settings_page as page;
use tracing::error;

pub mod input_method;
pub mod keyboard;
pub mod mouse;
pub mod touchpad;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum GestureFingers {
    Off,
    Three,
    Four,
    #[default]
    Both,
}

impl GestureFingers {
    pub fn to_index(self) -> u16 {
        match self {
            Self::Off => 0,
            Self::Three => 1,
            Self::Four => 2,
            Self::Both => 3,
        }
    }

    pub fn from_index(idx: u16) -> Self {
        match idx {
            0 => Self::Off,
            1 => Self::Three,
            2 => Self::Four,
            _ => Self::Both,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TouchpadGestures {
    #[serde(default)]
    pub mission_control: GestureFingers,
    #[serde(default)]
    pub switch_spaces: GestureFingers,
    #[serde(default)]
    pub drag_3fg: bool,
    #[serde(default = "default_true")]
    pub launcher_pinch: bool,
}

fn default_true() -> bool {
    true
}

impl Default for TouchpadGestures {
    fn default() -> Self {
        Self {
            mission_control: GestureFingers::Both,
            switch_spaces: GestureFingers::Both,
            drag_3fg: false,
            launcher_pinch: true,
        }
    }
}

fn macos_touchpad_defaults() -> InputConfig {
    let mut cfg = InputConfig::default();
    cfg.click_method = Some(ClickMethod::Clickfinger);
    cfg.disable_while_typing = Some(true);
    cfg.scroll_config = Some(ScrollConfig {
        method: Some(ScrollMethod::TwoFinger),
        natural_scroll: Some(true),
        scroll_button: None,
        scroll_factor: Some(1.0),
    });
    cfg.tap_config = Some(TapConfig {
        enabled: true,
        button_map: Some(TapButtonMap::LeftRightMiddle),
        drag: true,
        drag_lock: false,
    });
    cfg
}

fn gesture_fingers_model(selected: GestureFingers) -> cosmic::widget::segmented_button::SingleSelectModel {
    let mut model = cosmic::widget::segmented_button::SingleSelectModel::builder()
        .insert(|b| b.text(fl!("gesture-fingers", "off")))
        .insert(|b| b.text(fl!("gesture-fingers", "three")))
        .insert(|b| b.text(fl!("gesture-fingers", "four")))
        .insert(|b| b.text(fl!("gesture-fingers", "both")))
        .build();
    model.activate_position(selected.to_index());
    model
}

fn reload_hyprland_input() {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    let Some(hypr_dir) = runtime.map(|dir| dir.join("hypr")) else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(hypr_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let sock = entry.path().join(".socket.sock");
        if let Ok(mut stream) = UnixStream::connect(sock) {
            let _ = stream.write_all(b"reload");
        }
    }
}

#[derive(Clone, Debug)]
pub enum Message {
    // seperate close message, to make sure another isn't closed?
    DisableWhileTyping(bool, bool),
    PrimaryButtonSelected(cosmic::widget::segmented_button::Entity, bool),
    SetAcceleration(bool, bool),
    SetMouseSpeed(f64, bool),
    SetNaturalScroll(bool, bool),
    SetSecondaryClickBehavior(Option<ClickMethod>, bool),
    SetScrollFactor(f64, bool),
    SetScrollMethod(Option<ScrollMethod>, bool),
    TapToClick(bool),
    TapAndDrag(bool),
    DragLock(bool),
    ThreeFingerDrag(bool),
    MissionControlSelected(cosmic::widget::segmented_button::Entity),
    SwitchSpacesSelected(cosmic::widget::segmented_button::Entity),
    LauncherPinch(bool),
    LongRightPressAction(usize),
    LongRightPressLanguage(usize),
    LongRightPressPrompt(String),
}

pub struct Page {
    config: cosmic_config::Config,
    input_default: InputConfig,
    #[allow(dead_code)]
    input_touchpad: InputConfig,
    touchpad_gestures: TouchpadGestures,

    // Mouse
    primary_button: cosmic::widget::segmented_button::SingleSelectModel,
    long_right_press_actions: Vec<String>,
    long_right_press_action: usize,
    long_right_press_languages: Vec<String>,
    long_right_press_language: usize,
    long_right_press_prompt: String,

    // Touchpad
    touchpad_primary_button: cosmic::widget::segmented_button::SingleSelectModel,
    mission_control_model: cosmic::widget::segmented_button::SingleSelectModel,
    switch_spaces_model: cosmic::widget::segmented_button::SingleSelectModel,
}

fn get_config<T: Default + serde::de::DeserializeOwned>(
    config: &cosmic_config::Config,
    key: &str,
) -> T {
    config.get(key).unwrap_or_else(|why| {
        if why.is_err() {
            error!(?why, "Failed to read config '{}'", key);
        }

        T::default()
    })
}

impl Default for Page {
    fn default() -> Self {
        let config = cosmic_config::Config::new("com.yuos.Comp", 1).unwrap();
        let input_default: InputConfig = get_config(&config, "input_default");
        let input_touchpad: InputConfig = config.get("input_touchpad").unwrap_or_else(|why| {
            if why.is_err() {
                error!(?why, "Failed to read config 'input_touchpad'");
            }
            macos_touchpad_defaults()
        });
        let touchpad_gestures: TouchpadGestures = get_config(&config, "touchpad_gestures");

        let mut primary_button = mouse::default_primary_button();
        let idx = input_default.left_handed.unwrap_or(false) as u16;
        primary_button.activate_position(idx);

        let mut touchpad_primary_button = mouse::default_primary_button();
        let idx = input_touchpad.left_handed.unwrap_or(false) as u16;
        touchpad_primary_button.activate_position(idx);

        let action = crate::display_settings::read_shell_pref("longRightPress");
        let language = crate::display_settings::read_shell_pref("longRightPressLanguage");

        let mission_control_model = gesture_fingers_model(touchpad_gestures.mission_control);
        let switch_spaces_model = gesture_fingers_model(touchpad_gestures.switch_spaces);

        Self {
            config,
            input_default,
            input_touchpad,
            touchpad_gestures,

            // Mouse
            primary_button,
            long_right_press_actions: mouse::long_right_press_action_labels(),
            long_right_press_action: mouse::LONG_RIGHT_PRESS_ACTIONS
                .iter()
                .position(|a| Some(*a) == action.as_deref())
                .unwrap_or(1),
            long_right_press_prompt: crate::display_settings::read_shell_pref("longRightPressPrompt")
                .unwrap_or_default(),
            long_right_press_languages: mouse::long_right_press_language_labels(),
            long_right_press_language: mouse::LONG_RIGHT_PRESS_LANGUAGES
                .iter()
                .position(|l| Some(*l) == language.as_deref())
                .unwrap_or(0),

            // Touchpad
            touchpad_primary_button,
            mission_control_model,
            switch_spaces_model,
        }
    }
}

impl Page {
    fn update_input<F: Fn(&mut InputConfig)>(&mut self, touchpad: bool, f: F) {
        let (name, input_config) = if touchpad {
            ("input_touchpad", &mut self.input_touchpad)
        } else {
            ("input_default", &mut self.input_default)
        };
        f(input_config);
        if let Err(err) = self.config.set(name, input_config) {
            error!(?err, "Failed to set config '{}'", name);
        } else {
            reload_hyprland_input();
        }
    }

    fn update_gestures<F: FnOnce(&mut TouchpadGestures)>(&mut self, f: F) {
        f(&mut self.touchpad_gestures);
        if let Err(err) = self.config.set("touchpad_gestures", &self.touchpad_gestures) {
            error!(?err, "Failed to set config 'touchpad_gestures'");
        } else {
            reload_hyprland_input();
        }
    }

    #[allow(clippy::too_many_lines)]
    pub fn update(&mut self, message: Message) -> Task<app::Message> {
        match message {
            Message::SetAcceleration(value, touchpad) => {
                let profile = if value {
                    AccelProfile::Adaptive
                } else {
                    AccelProfile::Flat
                };

                self.update_input(touchpad, |x| {
                    x.acceleration.get_or_insert(AccelConfig::default()).profile = Some(profile);
                });
            }

            Message::SetMouseSpeed(value, touchpad) => self.update_input(touchpad, |x| {
                x.acceleration.get_or_insert(AccelConfig::default()).speed = value;
            }),

            Message::DisableWhileTyping(disabled, touchpad) => {
                self.update_input(touchpad, |conf| {
                    conf.disable_while_typing = Some(disabled);
                });
            }

            Message::SetNaturalScroll(enabled, touchpad) => self.update_input(touchpad, |x| {
                x.scroll_config
                    .get_or_insert(ScrollConfig::default())
                    .natural_scroll = Some(enabled);
            }),

            Message::SetSecondaryClickBehavior(click_method, touchpad) => {
                self.update_input(touchpad, |x| {
                    x.click_method = click_method;
                });
            }

            Message::SetScrollFactor(value, touchpad) => self.update_input(touchpad, |x| {
                x.scroll_config
                    .get_or_insert(ScrollConfig::default())
                    .scroll_factor = Some(value);
            }),

            Message::SetScrollMethod(method, touchpad) => {
                self.update_input(touchpad, |conf| {
                    conf.scroll_config
                        .get_or_insert(ScrollConfig::default())
                        .method = method;
                });
            }

            Message::PrimaryButtonSelected(entity, touchpad) => {
                let select_model = if touchpad {
                    &mut self.touchpad_primary_button
                } else {
                    &mut self.primary_button
                };
                select_model.activate(entity);

                let Some(left_entity) = select_model.entity_at(1) else {
                    return Task::none();
                };

                let left_handed = select_model.active() == left_entity;
                self.update_input(touchpad, |x| x.left_handed = Some(left_handed));
            }

            Message::TapToClick(enabled) => {
                self.update_input(true, |conf| {
                    conf.tap_config
                        .get_or_insert(TapConfig {
                            enabled: true,
                            button_map: Some(TapButtonMap::LeftRightMiddle),
                            drag: true,
                            drag_lock: false,
                        })
                        .enabled = enabled;
                });
            }

            Message::TapAndDrag(enabled) => {
                self.update_input(true, |conf| {
                    conf.tap_config
                        .get_or_insert(TapConfig {
                            enabled: true,
                            button_map: Some(TapButtonMap::LeftRightMiddle),
                            drag: true,
                            drag_lock: false,
                        })
                        .drag = enabled;
                });
            }

            Message::DragLock(enabled) => {
                self.update_input(true, |conf| {
                    conf.tap_config
                        .get_or_insert(TapConfig {
                            enabled: true,
                            button_map: Some(TapButtonMap::LeftRightMiddle),
                            drag: true,
                            drag_lock: false,
                        })
                        .drag_lock = enabled;
                });
            }

            Message::ThreeFingerDrag(enabled) => {
                self.update_gestures(|g| g.drag_3fg = enabled);
            }

            Message::MissionControlSelected(entity) => {
                self.mission_control_model.activate(entity);
                if let Some(pos) = self.mission_control_model.position(entity) {
                    self.update_gestures(|g| g.mission_control = GestureFingers::from_index(pos));
                }
            }

            Message::SwitchSpacesSelected(entity) => {
                self.switch_spaces_model.activate(entity);
                if let Some(pos) = self.switch_spaces_model.position(entity) {
                    self.update_gestures(|g| g.switch_spaces = GestureFingers::from_index(pos));
                }
            }

            Message::LauncherPinch(enabled) => {
                self.update_gestures(|g| g.launcher_pinch = enabled);
            }

            Message::LongRightPressAction(idx) => {
                self.long_right_press_action = idx;
                crate::display_settings::write_shell_pref(
                    "longRightPress",
                    mouse::LONG_RIGHT_PRESS_ACTIONS[idx],
                );
                reload_hyprland_input();
            }

            Message::LongRightPressPrompt(prompt) => {
                crate::display_settings::write_shell_pref("longRightPressPrompt", &prompt);
                self.long_right_press_prompt = prompt;
            }

            Message::LongRightPressLanguage(idx) => {
                self.long_right_press_language = idx;
                crate::display_settings::write_shell_pref(
                    "longRightPressLanguage",
                    mouse::LONG_RIGHT_PRESS_LANGUAGES[idx],
                );
            }
        }

        Task::none()
    }
}

impl page::Page<crate::pages::Message> for Page {
    fn info(&self) -> page::Info {
        // XXX icon?
        page::Info::new("input-devices", "preferences-input-devices-symbolic")
            .title(fl!("input-devices"))
            .description(fl!("xdg-entry-input-comment"))
    }
}

impl page::AutoBind<crate::pages::Message> for Page {
    fn sub_pages(page: page::Insert<crate::pages::Message>) -> page::Insert<crate::pages::Message> {
        let insert = page
            .sub_page::<keyboard::Page>()
            .sub_page::<input_method::Page>()
            .sub_page::<mouse::Page>();

        if system_has_touchpad() {
            insert.sub_page::<touchpad::Page>()
        } else {
            insert
        }
    }
}

/// Uses `udev` to check if a touchpad device exists on the system.
fn system_has_touchpad() -> bool {
    let Ok(mut enumerator) = udev::Enumerator::new() else {
        return false;
    };

    let _res = enumerator.match_subsystem("input");

    let Ok(mut devices) = enumerator.scan_devices() else {
        return false;
    };

    devices.any(|device| {
        device
            .property_value("ID_INPUT_TOUCHPAD")
            .is_some_and(|value| value == "1")
    })
}
