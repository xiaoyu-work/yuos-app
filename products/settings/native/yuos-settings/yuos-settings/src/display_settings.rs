// SPDX-License-Identifier: GPL-3.0-only

use std::path::PathBuf;

pub async fn list() -> Result<cosmic_randr_shell::List, cosmic_randr_shell::Error> {
    let response = yuos_settings_provider_client::call_async("display", "status", vec![])
        .await
        .map_err(|error| cosmic_randr_shell::Error::Spawn(std::io::Error::other(error)))?;

    parse_display_list(&response)
}

pub fn owner_home() -> Option<PathBuf> {
    if let Some(home) = std::env::var_os("YUOS_OWNER_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(home));
    }
    for var in ["YUOS_DATA_DIR", "HOME"] {
        if let Some(val) = std::env::var_os(var).filter(|v| !v.is_empty()) {
            let text = val.to_string_lossy();
            if let Some((prefix, _)) = text.split_once("/.local/share/yuos/") {
                if !prefix.is_empty() {
                    return Some(PathBuf::from(prefix));
                }
            }
        }
    }
    std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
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

fn ensure_standard_refresh_modes(randr: &mut cosmic_randr_shell::List) {
    for output in randr.outputs.values_mut() {
        let base_size = output
            .current
            .and_then(|id| randr.modes.get(id))
            .map(|m| m.size)
            .or_else(|| {
                output
                    .modes
                    .first()
                    .and_then(|&id| randr.modes.get(id))
                    .map(|m| m.size)
            });
        let Some((w, h)) = base_size else {
            continue;
        };
        for target_rate in [120_000u32, 60_000u32] {
            let exists = output.modes.iter().any(|&id| {
                randr.modes.get(id).is_some_and(|m| {
                    m.size == (w, h)
                        && (i64::from(m.refresh_rate) - i64::from(target_rate)).abs() < 500
                })
            });
            if !exists {
                let mode_id = randr.modes.insert(cosmic_randr_shell::Mode {
                    size: (w, h),
                    refresh_rate: target_rate,
                    preferred: target_rate == 60_000,
                });
                output.modes.push(mode_id);
            }
        }
    }
}

pub fn parse_display_list(
    response: &serde_json::Value,
) -> Result<cosmic_randr_shell::List, cosmic_randr_shell::Error> {
    if let Some(kdl) = response["kdl"]
        .as_str()
        .map(str::trim)
        .filter(|value| !value.is_empty() && value.len() <= 1024 * 1024)
    {
        let document = kdl
            .parse::<kdl::KdlDocument>()
            .map_err(cosmic_randr_shell::Error::Kdl)?;
        let mut randr = cosmic_randr_shell::List::try_from(document).map_err(|error| {
            cosmic_randr_shell::Error::Spawn(std::io::Error::other(format!(
                "OS display metadata is invalid: {:?}",
                error.errors
            )))
        })?;
        ensure_standard_refresh_modes(&mut randr);
        return Ok(randr);
    }

    if let Some(outputs) = response["outputs"].as_array() {
        let mut randr = cosmic_randr_shell::List::default();
        for (index, item) in outputs.iter().enumerate() {
            let name = item["name"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| format!("Display-{}", index + 1));
            let width = item["width"]
                .as_u64()
                .or_else(|| item["width"].as_f64().map(|v| v.round() as u64))
                .and_then(|v| u32::try_from(v).ok())
                .filter(|&v| v > 0)
                .unwrap_or(1920);
            let height = item["height"]
                .as_u64()
                .or_else(|| item["height"].as_f64().map(|v| v.round() as u64))
                .and_then(|v| u32::try_from(v).ok())
                .filter(|&v| v > 0)
                .unwrap_or(1080);
            let raw_refresh = item["refresh"]
                .as_f64()
                .or_else(|| item["refresh_rate"].as_f64())
                .filter(|v| v.is_finite() && *v > 0.0)
                .unwrap_or(60.0);
            let refresh_rate = if raw_refresh < 1000.0 {
                (raw_refresh * 1000.0).round() as u32
            } else {
                raw_refresh.round() as u32
            };
            let x = item["x"]
                .as_i64()
                .or_else(|| item["x"].as_f64().map(|v| v.round() as i64))
                .and_then(|v| i32::try_from(v).ok())
                .unwrap_or(0);
            let y = item["y"]
                .as_i64()
                .or_else(|| item["y"].as_f64().map(|v| v.round() as i64))
                .and_then(|v| i32::try_from(v).ok())
                .unwrap_or(0);
            let scale = item["scale"]
                .as_f64()
                .filter(|v| v.is_finite() && *v > 0.0)
                .unwrap_or(1.0);
            let enabled = item["enabled"].as_bool().unwrap_or(true);
            let mode = randr.modes.insert(cosmic_randr_shell::Mode {
                size: (width, height),
                refresh_rate,
                preferred: true,
            });
            randr.outputs.insert(cosmic_randr_shell::Output {
                name: name.clone(),
                enabled,
                make: None,
                model: item["model"].as_str().unwrap_or(&name).to_owned(),
                serial_number: item["serial_number"].as_str().unwrap_or("").to_owned(),
                mirroring: None,
                physical: (1, 1),
                position: (x, y),
                scale,
                transform: Some(cosmic_randr_shell::Transform::Normal),
                modes: vec![mode],
                current: Some(mode),
                adaptive_sync: None,
                adaptive_sync_availability: None,
                xwayland_primary: None,
            });
        }
        ensure_standard_refresh_modes(&mut randr);
        return Ok(randr);
    }

    Err(cosmic_randr_shell::Error::Spawn(std::io::Error::other(
        "OS display metadata is unavailable or oversized",
    )))
}
