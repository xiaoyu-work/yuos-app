// SPDX-License-Identifier: GPL-3.0-only

//! Night light through a Hyprland screen shader. A generated Lua file applies
//! the tint and checks the schedule every minute; the user Hyprland config
//! loads it at login.

use std::path::PathBuf;

use serde_json::json;

use crate::pages::extra::{Row, Spec};

pub struct NightLight;

const MODES: [&str; 3] = ["off", "on", "schedule"];
const WARMTH: [[f32; 3]; 4] = [
    [1.0, 0.93, 0.85],
    [1.0, 0.85, 0.70],
    [1.0, 0.76, 0.54],
    [1.0, 0.66, 0.38],
];
const MARKER: &str = "-- yuos-night-light";

fn dir() -> PathBuf {
    dirs::home_dir().unwrap_or_default().join(".config/hypr")
}

fn state() -> (usize, usize) {
    let value: serde_json::Value = std::fs::read_to_string(dir().join("yuos-night-light.json"))
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    let mode = MODES
        .iter()
        .position(|m| value["mode"] == *m)
        .unwrap_or(0);
    let warmth = value["warmth"].as_u64().map_or(1, |w| (w as usize).min(3));
    (mode, warmth)
}

fn apply(mode: usize, warmth: usize) -> Result<(), String> {
    let dir = dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let shader = dir.join("yuos-night-light.frag");
    let script = dir.join("yuos-night-light.lua");
    let [r, g, b] = WARMTH[warmth];
    std::fs::write(
        &shader,
        format!(
            "#version 300 es\nprecision highp float;\nin vec2 v_texcoord;\nuniform sampler2D tex;\nout vec4 fragColor;\n\nvoid main() {{\n    vec4 color = texture(tex, v_texcoord);\n    fragColor = vec4(color.rgb * vec3({r:.2}, {g:.2}, {b:.2}), color.a);\n}}\n"
        ),
    )
    .map_err(|e| e.to_string())?;
    std::fs::write(
        &script,
        format!(
            r#"local shader = "{shader}"
local mode = "{mode}"
_G.__yuos_night_light_last = nil
_G.yuos_night_light = function()
    local hour = tonumber(os.date("%H"))
    local on = mode == "on" or (mode == "schedule" and (hour >= 19 or hour < 7))
    if on == _G.__yuos_night_light_last or (not on and _G.__yuos_night_light_last == nil and mode == "off") then
        return
    end
    _G.__yuos_night_light_last = on
    hl.config({{ decoration = {{ screen_shader = on and shader or "[[EMPTY]]" }} }})
end
_G.yuos_night_light()
if not _G.__yuos_night_light_timer then
    _G.__yuos_night_light_timer = true
    hl.timer(function() _G.yuos_night_light() end, {{ timeout = 60000, type = "repeat" }})
end
"#,
            shader = shader.display(),
            mode = MODES[mode],
        ),
    )
    .map_err(|e| e.to_string())?;
    std::fs::write(
        dir.join("yuos-night-light.json"),
        json!({"mode": MODES[mode], "warmth": warmth}).to_string(),
    )
    .map_err(|e| e.to_string())?;

    let config = dir.join("hyprland.lua");
    let text = std::fs::read_to_string(&config).unwrap_or_default();
    if !text.contains(MARKER) {
        let line = format!("pcall(dofile, \"{}\") {MARKER}\n", script.display());
        let separator = if text.is_empty() || text.ends_with('\n') { "" } else { "\n" };
        std::fs::write(&config, format!("{text}{separator}{line}")).map_err(|e| e.to_string())?;
    }
    let off = if mode == 0 {
        "hl.config({ decoration = { screen_shader = \"[[EMPTY]]\" } })"
    } else {
        ""
    };
    crate::display_settings::hypr_eval(&format!("dofile(\"{}\") {off}", script.display()))
}

impl Spec for NightLight {
    const ID: &'static str = "night-light";
    const ICON: &'static str = "night-light-symbolic";

    fn title() -> String {
        fl!("night-light")
    }

    fn description() -> String {
        fl!("night-light-page-description")
    }

    fn rows() -> Vec<Row> {
        let (mode, warmth) = state();
        vec![
            Row::choice(
                fl!("night-light"),
                vec![
                    fl!("night-light-off"),
                    fl!("night-light-on"),
                    fl!("night-light-schedule"),
                ],
                Some(mode),
                move |index| apply(index, state().1),
            ),
            Row::choice(
                fl!("night-light-warmth"),
                vec![
                    fl!("night-light-warmth-low"),
                    fl!("widgets-medium"),
                    fl!("night-light-warmth-high"),
                    fl!("night-light-warmth-max"),
                ],
                Some(warmth),
                move |index| apply(state().0, index),
            ),
        ]
    }
}

pub type Page = crate::pages::extra::Page<NightLight>;
