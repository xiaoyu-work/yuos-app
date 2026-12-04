// SPDX-License-Identifier: GPL-3.0-only

//! Reduce motion: turns off Hyprland window animations through a generated Lua
//! file loaded by the user Hyprland config, and zeroes shell animation
//! durations.

use std::path::PathBuf;

use serde_json::json;

use crate::pages::extra::{Row, Spec};
use crate::shell_config;

pub struct Motion;

const MARKER: &str = "-- yuos-reduce-motion";

fn script() -> PathBuf {
    dirs::home_dir().unwrap_or_default().join(".config/hypr/yuos-reduce-motion.lua")
}

fn set(on: bool) -> Result<(), String> {
    let script = script();
    std::fs::write(
        &script,
        format!("hl.config({{ animations = {{ enabled = {} }} }})\n", !on),
    )
    .map_err(|e| e.to_string())?;
    let config = script.with_file_name("hyprland.lua");
    let text = std::fs::read_to_string(&config).unwrap_or_default();
    if !text.contains(MARKER) {
        let separator = if text.is_empty() || text.ends_with('\n') { "" } else { "\n" };
        let line = format!("pcall(dofile, \"{}\") {MARKER}\n", script.display());
        std::fs::write(&config, format!("{text}{separator}{line}")).map_err(|e| e.to_string())?;
    }
    shell_config::set("appearance.anim.durations.scale", json!(if on { 0 } else { 1 }))?;
    crate::display_settings::hypr_eval(&format!("dofile(\"{}\")", script.display()))
}

impl Spec for Motion {
    const ID: &'static str = "motion";
    const ICON: &'static str = "preferences-desktop-accessibility-symbolic";

    fn title() -> String {
        fl!("motion")
    }

    fn description() -> String {
        fl!("motion-description")
    }

    fn rows() -> Vec<Row> {
        let on = std::fs::read_to_string(script()).is_ok_and(|s| s.contains("enabled = false"));
        vec![Row::toggle(fl!("motion-reduce"), on, set)]
    }
}

pub type Page = crate::pages::extra::Page<Motion>;
