// SPDX-License-Identifier: GPL-3.0-only

use std::path::PathBuf;

/// Reads the outputs from Hyprland (`hyprctl -j monitors all`).
pub async fn list() -> Result<cosmic_randr_shell::List, String> {
    let output = tokio::process::Command::new("hyprctl")
        .args(["-j", "monitors", "all"])
        .output()
        .await
        .map_err(|why| format!("hyprctl: {why}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    let monitors: serde_json::Value =
        serde_json::from_slice(&output.stdout).map_err(|_| {
            String::from_utf8_lossy(&output.stdout).trim().to_string()
        })?;
    let mut randr = cosmic_randr_shell::List::default();
    for monitor in monitors.as_array().into_iter().flatten() {
        let number = |key: &str| monitor[key].as_f64().unwrap_or_default();
        let size = (number("width") as u32, number("height") as u32);
        let refresh_rate = (number("refreshRate") * 1000.0).round() as u32;
        let mut modes = Vec::new();
        let mut current = None;
        for mode in monitor["availableModes"].as_array().into_iter().flatten() {
            let Some((mode_size, rate)) = mode.as_str().and_then(parse_mode) else {
                continue;
            };
            let key = randr.modes.insert(cosmic_randr_shell::Mode {
                size: mode_size,
                refresh_rate: rate,
                preferred: modes.is_empty(),
            });
            if mode_size == size && rate.abs_diff(refresh_rate) < 500 {
                current = Some(key);
            }
            modes.push(key);
        }
        if current.is_none() && size != (0, 0) {
            let key = randr.modes.insert(cosmic_randr_shell::Mode {
                size,
                refresh_rate,
                preferred: false,
            });
            modes.push(key);
            current = Some(key);
        }
        let text = |key: &str| monitor[key].as_str().unwrap_or_default().to_string();
        randr.outputs.insert(cosmic_randr_shell::Output {
            name: text("name"),
            enabled: monitor["disabled"] != true,
            make: Some(text("make")),
            model: text("model"),
            serial_number: text("serial"),
            mirroring: monitor["mirrorOf"]
                .as_str()
                .filter(|name| *name != "none")
                .map(str::to_owned),
            physical: (0, 0),
            position: (number("x") as i32, number("y") as i32),
            scale: monitor["scale"].as_f64().unwrap_or(1.0),
            transform: Some(transform_from_hyprland(number("transform") as u8)),
            modes,
            current,
            adaptive_sync: Some(if monitor["vrr"] == true {
                cosmic_randr_shell::AdaptiveSyncState::Always
            } else {
                cosmic_randr_shell::AdaptiveSyncState::Disabled
            }),
            adaptive_sync_availability: None,
            xwayland_primary: None,
        });
    }
    Ok(randr)
}

/// Parses a Hyprland mode such as `1920x1080@59.95Hz`.
fn parse_mode(mode: &str) -> Option<((u32, u32), u32)> {
    let (size, rate) = mode.trim_end_matches("Hz").split_once('@')?;
    let (width, height) = size.split_once('x')?;
    let rate: f64 = rate.parse().ok()?;
    Some((
        (width.parse().ok()?, height.parse().ok()?),
        (rate * 1000.0).round() as u32,
    ))
}

fn transform_from_hyprland(transform: u8) -> cosmic_randr_shell::Transform {
    use cosmic_randr_shell::Transform;
    match transform {
        1 => Transform::Rotate90,
        2 => Transform::Rotate180,
        3 => Transform::Rotate270,
        4 => Transform::Flipped,
        5 => Transform::Flipped90,
        6 => Transform::Flipped180,
        7 => Transform::Flipped270,
        _ => Transform::Normal,
    }
}

pub fn transform_to_hyprland(transform: cosmic_randr_shell::Transform) -> u8 {
    use cosmic_randr_shell::Transform;
    match transform {
        Transform::Normal => 0,
        Transform::Rotate90 => 1,
        Transform::Rotate180 => 2,
        Transform::Rotate270 => 3,
        Transform::Flipped => 4,
        Transform::Flipped90 => 5,
        Transform::Flipped180 => 6,
        Transform::Flipped270 => 7,
    }
}

/// Applies a Hyprland monitor rule (`hyprctl keyword monitor <rule>`).
pub async fn apply_monitor_rule(rule: String) -> std::io::Result<()> {
    let output = tokio::process::Command::new("hyprctl")
        .args(["keyword", "monitor", &rule])
        .output()
        .await?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    if output.status.success() && stdout.trim() == "ok" {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    Err(std::io::Error::other(
        format!("{} {}", stdout.trim(), stderr.trim()).trim().to_string(),
    ))
}

pub fn owner_home() -> Option<PathBuf> {
    dirs::home_dir()
}

pub fn ensure_builtin_wallpapers_dir() -> PathBuf {
    let dir = owner_home()
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join(".local/share/yuos/wallpapers");
    let _ = std::fs::create_dir_all(&dir);
    let sys_default = std::path::Path::new("/usr/share/backgrounds/yuos/yuos-default.jpg");
    if sys_default.is_file() {
        let dst = dir.join("00-yuos-default.jpg");
        if !dst.exists() {
            let _ = std::fs::copy(sys_default, &dst);
        }
    }
    let presets: [(&str, [u8; 3], [u8; 3], [u8; 3]); 6] = [
        ("01-yuos-obsidian.png", [13, 16, 33], [30, 27, 75], [49, 46, 129]),
        ("02-yuos-aurora.png", [7, 25, 38], [13, 74, 86], [16, 185, 129]),
        ("03-yuos-daylight.png", [212, 230, 255], [235, 244, 255], [252, 254, 255]),
        ("04-yuos-sunset.png", [31, 17, 53], [109, 40, 107], [245, 158, 11]),
        ("05-yuos-ocean.png", [6, 24, 44], [12, 74, 110], [56, 189, 248]),
        ("06-yuos-forest.png", [8, 28, 21], [27, 67, 50], [82, 183, 136]),
    ];
    for (name, c1, c2, c3) in presets {
        let path = dir.join(name);
        if !path.exists() {
            write_gradient_wallpaper(&path, c1, c2, c3);
        }
    }
    if let Some(home) = owner_home() {
        let shell_dir = home.join(".local/share/yuos/apps/desktop-shell/desktop-shell/wallpapers");
        let _ = std::fs::create_dir_all(&shell_dir);
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for entry in rd.flatten() {
                let dst = shell_dir.join(entry.file_name());
                if !dst.exists() {
                    let _ = std::fs::copy(entry.path(), dst);
                }
            }
        }
    }
    dir
}

fn write_gradient_wallpaper(path: &std::path::Path, c1: [u8; 3], c2: [u8; 3], c3: [u8; 3]) {
    use image::ImageEncoder;
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    let (w, h) = (1280u32, 800u32);
    let mut buf = vec![0u8; (w * h * 3) as usize];
    for y in 0..h {
        let t = y as f32 / (h - 1) as f32;
        let (r, g, b) = if t < 0.5 {
            let u = t * 2.0;
            (
                (c1[0] as f32 * (1.0 - u) + c2[0] as f32 * u) as u8,
                (c1[1] as f32 * (1.0 - u) + c2[1] as f32 * u) as u8,
                (c1[2] as f32 * (1.0 - u) + c2[2] as f32 * u) as u8,
            )
        } else {
            let u = (t - 0.5) * 2.0;
            (
                (c2[0] as f32 * (1.0 - u) + c3[0] as f32 * u) as u8,
                (c2[1] as f32 * (1.0 - u) + c3[1] as f32 * u) as u8,
                (c2[2] as f32 * (1.0 - u) + c3[2] as f32 * u) as u8,
            )
        };
        let row_bytes = [r, g, b].repeat(w as usize);
        let start = (y * w * 3) as usize;
        buf[start..start + row_bytes.len()].copy_from_slice(&row_bytes);
    }
    if let Ok(file) = std::fs::File::create(path) {
        let writer = std::io::BufWriter::new(file);
        let encoder = PngEncoder::new_with_quality(writer, CompressionType::Fast, FilterType::Sub);
        let _ = encoder.write_image(&buf, w, h, image::ExtendedColorType::Rgb8);
    }
}

pub async fn sync_wallpaper_path(selected_path: PathBuf) {
    let Some(home) = owner_home() else {
        return;
    };
    let file_name = selected_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("01-yuos-obsidian.png");
    let target_in_shell = if file_name == "00-yuos-default.jpg"
        && std::path::Path::new("/usr/share/backgrounds/yuos/yuos-default.jpg").is_file()
    {
        PathBuf::from("/usr/share/backgrounds/yuos/yuos-default.jpg")
    } else {
        home.join(".local/share/yuos/apps/desktop-shell/desktop-shell/wallpapers")
            .join(file_name)
    };
    let target_str = target_in_shell.to_string_lossy().into_owned();
    for rel in [
        ".local/share/yuos/apps/desktop-shell/desktop-shell/.local/state/caelestia/wallpaper/path.txt",
        ".local/share/yuos/apps/desktop-shell/.local/state/caelestia/wallpaper/path.txt",
        ".local/state/caelestia/wallpaper/path.txt",
    ] {
        let p = home.join(rel);
        if let Some(parent) = p.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(&p, format!("{target_str}\n"));
    }
}

pub async fn sync_wallpaper_color(color: &yuos_settings_wallpaper::Color) {
    let Some(home) = owner_home() else {
        return;
    };
    let rgb = match color {
        yuos_settings_wallpaper::Color::Single([r, g, b]) => [
            (r.clamp(0.0, 1.0) * 255.0).round() as u8,
            (g.clamp(0.0, 1.0) * 255.0).round() as u8,
            (b.clamp(0.0, 1.0) * 255.0).round() as u8,
        ],
        yuos_settings_wallpaper::Color::Gradient(yuos_settings_wallpaper::Gradient {
            colors,
            ..
        }) => {
            let [r, g, b] = colors.first().copied().unwrap_or([0.1, 0.1, 0.15]);
            [
                (r.clamp(0.0, 1.0) * 255.0).round() as u8,
                (g.clamp(0.0, 1.0) * 255.0).round() as u8,
                (b.clamp(0.0, 1.0) * 255.0).round() as u8,
            ]
        }
    };
    let target_in_shell = home
        .join(".local/share/yuos/apps/desktop-shell/desktop-shell/wallpapers/yuos-solid-wall.png");
    if let Some(parent) = target_in_shell.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    write_gradient_wallpaper(&target_in_shell, rgb, rgb, rgb);
    let target_str = target_in_shell.to_string_lossy().into_owned();
    for rel in [
        ".local/share/yuos/apps/desktop-shell/desktop-shell/.local/state/caelestia/wallpaper/path.txt",
        ".local/share/yuos/apps/desktop-shell/.local/state/caelestia/wallpaper/path.txt",
        ".local/state/caelestia/wallpaper/path.txt",
    ] {
        let p = home.join(rel);
        if let Some(parent) = p.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(&p, format!("{target_str}\n"));
    }
}

pub fn read_bar_position_sync() -> Option<String> {
    let home = owner_home()?;
    for rel in [
        ".local/share/yuos/apps/desktop-shell/desktop-shell/quiet-desktop.json",
        ".local/share/yuos/apps/desktop-shell/quiet-desktop.json",
    ] {
        let path = home.join(rel);
        if let Ok(raw) = std::fs::read_to_string(&path) {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                if let Some(pos) = val.get("barPosition").and_then(|v| v.as_str()) {
                    if !pos.is_empty() {
                        return Some(pos.to_string());
                    }
                }
            }
        }
    }
    None
}

pub async fn sync_bar_position(anchor_str: &str) {
    let Some(home) = owner_home() else {
        return;
    };
    for rel in [
        ".local/share/yuos/apps/desktop-shell/desktop-shell/quiet-desktop.json",
        ".local/share/yuos/apps/desktop-shell/quiet-desktop.json",
    ] {
        let path = home.join(rel);
        let mut obj = std::fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
            .and_then(|val| val.as_object().cloned())
            .unwrap_or_default();
        obj.insert(
            "barPosition".into(),
            serde_json::Value::String(anchor_str.into()),
        );
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(serialized) = serde_json::to_string(&serde_json::Value::Object(obj)) {
            let _ = std::fs::write(&path, format!("{serialized}\n"));
        }
    }
}
