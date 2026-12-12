// SPDX-License-Identifier: GPL-3.0-only

use std::path::PathBuf;

fn hyprland_socket_path() -> std::io::Result<PathBuf> {
    let runtime = std::env::var("XDG_RUNTIME_DIR")
        .ok()
        .filter(|v| !v.is_empty());
    let bases: Vec<PathBuf> = runtime
        .into_iter()
        .map(|r| PathBuf::from(r).join("hypr"))
        .chain(std::iter::once(PathBuf::from("/tmp/hypr")))
        .collect();
    if let Ok(sig) = std::env::var("HYPRLAND_INSTANCE_SIGNATURE")
        && !sig.is_empty()
    {
        for base in &bases {
            let sock = base.join(&sig).join(".socket.sock");
            if sock.exists() {
                return Ok(sock);
            }
        }
    }
    let mut newest: Option<(std::time::SystemTime, PathBuf)> = None;
    for base in bases {
        let Ok(entries) = std::fs::read_dir(&base) else {
            continue;
        };
        for entry in entries.flatten() {
            let sock = entry.path().join(".socket.sock");
            let Ok(meta) = std::fs::metadata(&sock) else {
                continue;
            };
            let mtime = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
            if newest.as_ref().is_none_or(|(best, _)| mtime > *best) {
                newest = Some((mtime, sock));
            }
        }
    }
    newest.map(|(_, path)| path).ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "Hyprland IPC socket not found",
        )
    })
}

async fn hypr_ipc(request: String) -> std::io::Result<String> {
    tokio::task::spawn_blocking(move || {
        use std::io::{Read, Write};
        use std::os::unix::net::UnixStream;
        let path = hyprland_socket_path()?;
        let mut stream = UnixStream::connect(&path)?;
        let timeout = Some(std::time::Duration::from_secs(3));
        let _ = stream.set_read_timeout(timeout);
        let _ = stream.set_write_timeout(timeout);
        stream.write_all(request.as_bytes())?;
        let _ = stream.shutdown(std::net::Shutdown::Write);
        let mut response = String::new();
        stream.read_to_string(&mut response)?;
        Ok(response)
    })
    .await
    .map_err(std::io::Error::other)?
}

/// Reads the outputs from Hyprland over its IPC socket (`j/monitors all`).
pub async fn list() -> Result<cosmic_randr_shell::List, String> {
    let raw = hypr_ipc("j/monitors all".to_string())
        .await
        .map_err(|why| format!("hyprland ipc: {why}"))?;
    let monitors: serde_json::Value = serde_json::from_str(&raw).map_err(|why| {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            format!("hyprland ipc: {why}")
        } else {
            trimmed.to_string()
        }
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

/// Evaluates Lua in the running Hyprland.
pub fn hypr_eval(code: &str) -> Result<(), String> {
    use std::io::{Read, Write};
    let mut stream =
        std::os::unix::net::UnixStream::connect(hyprland_socket_path().map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    stream
        .write_all(format!("eval {code}").as_bytes())
        .map_err(|e| e.to_string())?;
    let _ = stream.shutdown(std::net::Shutdown::Write);
    let mut response = String::new();
    stream
        .read_to_string(&mut response)
        .map_err(|e| e.to_string())?;
    if response.trim() == "ok" {
        Ok(())
    } else {
        Err(response.trim().to_owned())
    }
}

/// Applies a Hyprland monitor rule (`/keyword monitor <rule>`).
pub async fn apply_monitor_rule(rule: String) -> std::io::Result<()> {
    let response = hypr_ipc(format!("/keyword monitor {rule}")).await?;
    let trimmed = response.trim();
    if trimmed == "ok" {
        return Ok(());
    }
    Err(std::io::Error::other(if trimmed.is_empty() {
        "empty response from Hyprland IPC".to_string()
    } else {
        trimmed.to_string()
    }))
}

pub fn owner_home() -> Option<PathBuf> {
    dirs::home_dir()
}

pub fn ensure_builtin_wallpapers_dir() -> PathBuf {
    let dir = owner_home()
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join(".local/share/yuos/wallpapers");
    let _ = std::fs::create_dir_all(&dir);
    for (i, name) in ["default", "daylight", "sage", "sand", "silk", "midnight"]
        .iter()
        .enumerate()
    {
        let src = PathBuf::from(format!("/usr/share/backgrounds/yuos/yuos-{name}.jpg"));
        let dst = dir.join(format!("{i:02}-yuos-{name}.jpg"));
        if src.is_file() && !dst.exists() {
            let _ = std::fs::copy(&src, &dst);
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

const SHELL_WALLPAPER_STATE_DIRS: [&str; 3] = [
    ".local/share/yuos/apps/desktop-shell/desktop-shell/.local/state/caelestia/wallpaper",
    ".local/share/yuos/apps/desktop-shell/.local/state/caelestia/wallpaper",
    ".local/state/caelestia/wallpaper",
];

fn write_shell_wallpaper_state(
    home: &std::path::Path,
    name: &str,
    contents: &str,
) -> std::io::Result<()> {
    for dir in SHELL_WALLPAPER_STATE_DIRS {
        let dir = home.join(dir);
        std::fs::create_dir_all(&dir)?;
        let tmp = dir.join(format!(".{name}.tmp"));
        std::fs::write(&tmp, contents)?;
        std::fs::rename(&tmp, dir.join(name))?;
    }
    Ok(())
}

pub fn set_wallpaper_file(path: &std::path::Path) -> color_eyre::Result<()> {
    use cosmic::cosmic_config::{ConfigGet, ConfigSet};
    use std::hash::{DefaultHasher, Hash, Hasher};

    let bytes = std::fs::read(path)?;
    let format = image::guess_format(&bytes)?;
    image::load_from_memory_with_format(&bytes, format)?;

    let home = owner_home().ok_or_else(|| color_eyre::eyre::eyre!("Home directory is unavailable"))?;
    let directory = home.join(".local/share/yuos/wallpapers");
    std::fs::create_dir_all(&directory)?;
    let mut hash = DefaultHasher::new();
    bytes.hash(&mut hash);
    let saved = directory.join(format!(
        "imported-{:016x}.{}",
        hash.finish(),
        format.extensions_str()[0],
    ));
    let temporary = saved.with_extension("tmp");
    std::fs::write(&temporary, &bytes)?;
    std::fs::rename(&temporary, &saved)?;

    let images_config = crate::owner_config::Config::new("com.yuos.Settings.Wallpaper", 1)?;
    let mut images: Vec<PathBuf> = match images_config.get("custom-images") {
        Ok(images) => images,
        Err(cosmic::cosmic_config::Error::NotFound
            | cosmic::cosmic_config::Error::NoConfigDirectory) => Vec::new(),
        Err(cosmic::cosmic_config::Error::GetKey(_, cause))
            if cause.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(error) => return Err(error.into()),
    };
    if !images.contains(&saved) {
        images.push(saved.clone());
        images_config.set("custom-images", images)?;
    }

    let background = crate::owner_config::Config::new(cosmic_bg_config::NAME, 1)?;
    let entry = cosmic_bg_config::Entry::new(
        "all".to_owned(),
        cosmic_bg_config::Source::Path(saved.clone()),
    );
    background.set("all", entry)?;
    background.set("same-on-all", true)?;
    write_shell_wallpaper_state(&home, "path.txt", &format!("{}\n", saved.display()))?;
    Ok(())
}

/// The path the desktop shell uses for a selected wallpaper.
fn shell_wallpaper_path(home: &std::path::Path, selected_path: &std::path::Path) -> PathBuf {
    let file_name = selected_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("00-yuos-default.jpg");
    if file_name == "00-yuos-default.jpg"
        && std::path::Path::new("/usr/share/backgrounds/yuos/yuos-default.jpg").is_file()
    {
        PathBuf::from("/usr/share/backgrounds/yuos/yuos-default.jpg")
    } else if selected_path.is_file() && !selected_path.starts_with("/run/user/") {
        selected_path.to_path_buf()
    } else {
        home.join(".local/share/yuos/apps/desktop-shell/desktop-shell/wallpapers")
            .join(file_name)
    }
}

pub async fn sync_wallpaper_path(selected_path: PathBuf) -> std::io::Result<()> {
    let home = owner_home().ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::NotFound, "Home directory is unavailable")
    })?;
    let target_in_shell = shell_wallpaper_path(&home, &selected_path);
    if selected_path.is_file() && selected_path != target_in_shell {
        if let Some(parent) = target_in_shell.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(&selected_path, &target_in_shell)?;
    }
    write_shell_wallpaper_state(
        &home,
        "path.txt",
        &format!("{}\n", target_in_shell.to_string_lossy()),
    )
}

/// Video wallpaper playback shared with the desktop shell: sound and per-video clip ranges in seconds.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct VideoWallpaper {
    #[serde(default)]
    pub sound: bool,
    #[serde(default)]
    pub clips: std::collections::HashMap<String, (f64, f64)>,
}

impl VideoWallpaper {
    pub fn load() -> Self {
        owner_home()
            .and_then(|home| {
                std::fs::read(home.join(SHELL_WALLPAPER_STATE_DIRS[2]).join("video.json")).ok()
            })
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn clip(&self, video: &std::path::Path) -> Option<(f64, f64)> {
        let home = owner_home()?;
        let key = shell_wallpaper_path(&home, video);
        self.clips.get(key.to_string_lossy().as_ref()).copied()
    }

    pub fn set_clip(&mut self, video: &std::path::Path, clip: (f64, f64)) {
        if let Some(home) = owner_home() {
            let key = shell_wallpaper_path(&home, video);
            self.clips.insert(key.to_string_lossy().into_owned(), clip);
        }
    }

    pub fn save(&self) {
        if let (Some(home), Ok(json)) = (owner_home(), serde_json::to_string(self)) {
            if let Err(error) = write_shell_wallpaper_state(&home, "video.json", &json) {
                tracing::error!(%error, "could not save video wallpaper settings");
            }
        }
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
    if let Err(error) = write_shell_wallpaper_state(
        &home,
        "path.txt",
        &format!("{}\n", target_in_shell.to_string_lossy()),
    ) {
        tracing::error!(%error, "could not apply wallpaper color");
    }
}

pub const ALL_DOCK_WIDGETS: &[&str] = &[
    "weather",
    "cpu_sparkline",
    "net_sparkline",
    "dot_progress",
    "now_playing",
    "pomodoro",
    "quick_actions",
];

#[derive(Clone, Debug, PartialEq)]
pub struct PanelSettings {
    pub position: String,
    pub floating: bool,
    pub edge_gap: u32,
    pub magnify: bool,
    pub live_island: bool,
    pub liquid_glass: bool,
    pub genie: bool,
    pub dock_widgets: bool,
    pub dock_widget_items: Vec<String>,
    pub alignment: String,
    pub height: u32,
    pub icon_size: String,
    pub auto_hide: bool,
    pub show_all_displays: bool,
    pub opacity: f32,
    pub appearance: String,
    pub show_agent: bool,
    pub show_media: bool,
    pub show_badges: bool,
    pub show_seconds: bool,
    pub show_date: bool,
    pub show_battery_percent: bool,
}

impl Default for PanelSettings {
    fn default() -> Self {
        Self {
            position: "top".into(),
            floating: true,
            edge_gap: 10,
            magnify: true,
            live_island: true,
            liquid_glass: true,
            genie: true,
            dock_widgets: true,
            dock_widget_items: ALL_DOCK_WIDGETS.iter().map(|s| (*s).to_string()).collect(),
            alignment: "left".into(),
            height: 48,
            icon_size: "medium".into(),
            auto_hide: false,
            show_all_displays: true,
            opacity: 0.94,
            appearance: "light".into(),
            show_agent: true,
            show_media: true,
            show_badges: true,
            show_seconds: false,
            show_date: true,
            show_battery_percent: true,
        }
    }
}

fn quiet_desktop_paths() -> Vec<PathBuf> {
    let Some(home) = owner_home() else {
        return Vec::new();
    };
    vec![
        home.join(".local/share/yuos/apps/desktop-shell/quiet-desktop.json"),
        home.join(".local/share/yuos/apps/desktop-shell/desktop-shell/quiet-desktop.json"),
    ]
}

pub fn take_pending_settings_page() -> Option<String> {
    for path in quiet_desktop_paths() {
        let Some(dir) = path.parent() else {
            continue;
        };
        let trigger = dir.join("settings-page");
        if let Ok(raw) = std::fs::read_to_string(&trigger) {
            let _ = std::fs::remove_file(&trigger);
            let trimmed = raw.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

pub fn watch_settings_page() -> cosmic::iced::Subscription<()> {
    use cosmic::iced::{
        Subscription,
        futures::{self, SinkExt},
        stream,
    };
    use notify::{Config, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
    use tokio::sync::mpsc;

    Subscription::run_with("yuos-settings-page-watch", |_| {
        stream::channel(
            4,
            move |mut output: futures::channel::mpsc::Sender<()>| async move {
                let (tx, mut rx) = mpsc::channel(8);
                let tx_cb = tx.clone();

                let watcher = RecommendedWatcher::new(
                    move |res: Result<notify::Event, notify::Error>| {
                        if let Ok(event) = res {
                            if matches!(event.kind, EventKind::Create(_) | EventKind::Modify(_)) {
                                let relevant = event.paths.is_empty()
                                    || event.paths.iter().any(|p| {
                                        matches!(
                                            p.file_name().and_then(|n| n.to_str()),
                                            Some("settings-page" | "quiet-desktop.json")
                                        )
                                    });
                                if relevant {
                                    let _ = tx_cb.try_send(());
                                }
                            }
                        }
                    },
                    Config::default(),
                );

                if let Ok(mut watcher) = watcher {
                    for path in quiet_desktop_paths() {
                        if let Some(dir) = path.parent() {
                            if !dir.exists() {
                                let _ = std::fs::create_dir_all(dir);
                            }
                            let _ = watcher.watch(dir, RecursiveMode::NonRecursive);
                        }
                    }

                    // Catch any pending deep-link written right before the watcher attached.
                    let _ = tx.try_send(());

                    while rx.recv().await.is_some() {
                        let _ = output.send(()).await;
                    }
                }

                futures::future::pending().await
            },
        )
    })
}

pub fn read_panel_settings_sync() -> PanelSettings {
    let mut out = PanelSettings::default();
    let Some(val) = quiet_desktop_paths().into_iter().find_map(|path| {
        std::fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
    }) else {
        return out;
    };
    if let Some(pos) = val.get("barPosition").and_then(|v| v.as_str()) {
        let lower = pos.to_lowercase();
        if matches!(lower.as_str(), "top" | "bottom" | "left" | "right") {
            out.position = lower;
        }
    }
    if let Some(v) = val.get("barFloating").and_then(|v| v.as_bool()) {
        out.floating = v;
    }
    if let Some(g) = val.get("barEdgeGap").and_then(|v| v.as_u64()) {
        out.edge_gap = (g as u32).clamp(0, 24);
    }
    if let Some(v) = val.get("barMagnify").and_then(|v| v.as_bool()) {
        out.magnify = v;
    }
    if let Some(v) = val.get("barLiveIsland").and_then(|v| v.as_bool()) {
        out.live_island = v;
    }
    if let Some(v) = val.get("barLiquidGlass").and_then(|v| v.as_bool()) {
        out.liquid_glass = v;
    }
    if let Some(v) = val.get("barGenie").and_then(|v| v.as_bool()) {
        out.genie = v;
    }
    if let Some(v) = val.get("barDockWidgets").and_then(|v| v.as_bool()) {
        out.dock_widgets = v;
    }
    if let Some(arr) = val.get("dockWidgets").and_then(|v| v.as_array()) {
        let mut items = Vec::new();
        for entry in arr {
            if let Some(s) = entry.as_str() {
                let id = s.trim();
                if ALL_DOCK_WIDGETS.contains(&id) && !items.iter().any(|x| x == id) {
                    items.push(id.to_string());
                }
            }
        }
        out.dock_widget_items = items;
    }
    if let Some(align) = val.get("barAlignment").and_then(|v| v.as_str()) {
        if align.eq_ignore_ascii_case("center") {
            out.alignment = "center".into();
        }
    }
    if let Some(h) = val.get("barHeight").and_then(|v| v.as_u64()) {
        out.height = (h as u32).clamp(36, 64);
    }
    if let Some(sz) = val.get("barIconSize").and_then(|v| v.as_str()) {
        let lower = sz.to_lowercase();
        if matches!(lower.as_str(), "small" | "medium" | "large") {
            out.icon_size = lower;
        }
    }
    if let Some(v) = val.get("barAutoHide").and_then(|v| v.as_bool()) {
        out.auto_hide = v;
    }
    if let Some(v) = val.get("barShowAllDisplays").and_then(|v| v.as_bool()) {
        out.show_all_displays = v;
    }
    if let Some(v) = val.get("barOpacity").and_then(|v| v.as_f64()) {
        if v.is_finite() && v > 0.0 {
            out.opacity = (v as f32).clamp(0.5, 1.0);
        }
    }
    if let Some(a) = val.get("barAppearance").and_then(|v| v.as_str()) {
        let lower = a.to_lowercase();
        if matches!(lower.as_str(), "light" | "dark") {
            out.appearance = lower;
        } else {
            let preset = val
                .get("themePreset")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_lowercase();
            let app_mode = val
                .get("appearance")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_lowercase();
            out.appearance = if preset == "daylight" || preset == "light" || app_mode == "light" {
                "light".into()
            } else {
                "dark".into()
            };
        }
    }
    if let Some(v) = val.get("barShowAgent").and_then(|v| v.as_bool()) {
        out.show_agent = v;
    }
    if let Some(v) = val.get("barShowMedia").and_then(|v| v.as_bool()) {
        out.show_media = v;
    }
    if let Some(v) = val.get("barShowBadges").and_then(|v| v.as_bool()) {
        out.show_badges = v;
    }
    if let Some(v) = val.get("barShowSeconds").and_then(|v| v.as_bool()) {
        out.show_seconds = v;
    }
    if let Some(v) = val.get("barShowDate").and_then(|v| v.as_bool()) {
        out.show_date = v;
    }
    if let Some(v) = val.get("barShowBatteryPercent").and_then(|v| v.as_bool()) {
        out.show_battery_percent = v;
    }
    out
}

pub async fn sync_panel_settings(settings: PanelSettings) {
    let paths = quiet_desktop_paths();
    let mut written = false;
    for (idx, path) in paths.into_iter().enumerate() {
        if idx > 0 && !path.exists() && written {
            continue;
        }
        let mut obj = std::fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
            .and_then(|val| val.as_object().cloned())
            .unwrap_or_default();
        obj.insert(
            "barPosition".into(),
            serde_json::Value::String(settings.position.clone()),
        );
        obj.insert(
            "barFloating".into(),
            serde_json::Value::Bool(settings.floating),
        );
        obj.insert(
            "barEdgeGap".into(),
            serde_json::Value::from(settings.edge_gap.clamp(0, 24)),
        );
        obj.insert(
            "barMagnify".into(),
            serde_json::Value::Bool(settings.magnify),
        );
        obj.insert(
            "barLiveIsland".into(),
            serde_json::Value::Bool(settings.live_island),
        );
        obj.insert(
            "barLiquidGlass".into(),
            serde_json::Value::Bool(settings.liquid_glass),
        );
        obj.insert("barGenie".into(), serde_json::Value::Bool(settings.genie));
        obj.insert(
            "barDockWidgets".into(),
            serde_json::Value::Bool(settings.dock_widgets),
        );
        obj.insert(
            "dockWidgets".into(),
            serde_json::Value::Array(
                settings
                    .dock_widget_items
                    .iter()
                    .cloned()
                    .map(serde_json::Value::String)
                    .collect(),
            ),
        );
        obj.insert(
            "barAlignment".into(),
            serde_json::Value::String(settings.alignment.clone()),
        );
        obj.insert(
            "barHeight".into(),
            serde_json::Value::from(settings.height.clamp(36, 64)),
        );
        obj.insert(
            "barIconSize".into(),
            serde_json::Value::String(settings.icon_size.clone()),
        );
        obj.insert(
            "barAutoHide".into(),
            serde_json::Value::Bool(settings.auto_hide),
        );
        obj.insert(
            "barShowAllDisplays".into(),
            serde_json::Value::Bool(settings.show_all_displays),
        );
        let opacity_rounded = ((settings.opacity.clamp(0.5, 1.0) * 100.0).round() / 100.0) as f64;
        obj.insert(
            "barOpacity".into(),
            serde_json::Value::from(opacity_rounded),
        );
        let theme_mode = if settings.appearance.eq_ignore_ascii_case("dark") {
            "dark"
        } else {
            "light"
        };
        obj.insert(
            "barAppearance".into(),
            serde_json::Value::String(theme_mode.into()),
        );
        obj.insert(
            "appearance".into(),
            serde_json::Value::String(theme_mode.into()),
        );
        obj.insert(
            "themePreset".into(),
            serde_json::Value::String(theme_mode.into()),
        );
        obj.insert(
            "barShowAgent".into(),
            serde_json::Value::Bool(settings.show_agent),
        );
        obj.insert(
            "barShowMedia".into(),
            serde_json::Value::Bool(settings.show_media),
        );
        obj.insert(
            "barShowBadges".into(),
            serde_json::Value::Bool(settings.show_badges),
        );
        obj.insert(
            "barShowSeconds".into(),
            serde_json::Value::Bool(settings.show_seconds),
        );
        obj.insert(
            "barShowDate".into(),
            serde_json::Value::Bool(settings.show_date),
        );
        obj.insert(
            "barShowBatteryPercent".into(),
            serde_json::Value::Bool(settings.show_battery_percent),
        );
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(serialized) = serde_json::to_string(&serde_json::Value::Object(obj)) {
            if std::fs::write(&path, format!("{serialized}\n")).is_ok() {
                written = true;
            }
        }
    }
}

pub fn read_shell_pref(key: &str) -> Option<String> {
    quiet_desktop_paths().into_iter().find_map(|path| {
        let raw = std::fs::read_to_string(path).ok()?;
        let val = serde_json::from_str::<serde_json::Value>(&raw).ok()?;
        val.get(key)?.as_str().map(str::to_string)
    })
}

pub fn write_shell_pref(key: &str, value: &str) {
    for (idx, path) in quiet_desktop_paths().into_iter().enumerate() {
        if idx > 0 && !path.exists() {
            continue;
        }
        let mut obj = std::fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
            .and_then(|val| val.as_object().cloned())
            .unwrap_or_default();
        obj.insert(key.into(), serde_json::Value::String(value.into()));
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(serialized) = serde_json::to_string(&serde_json::Value::Object(obj)) {
            let _ = std::fs::write(&path, format!("{serialized}\n"));
        }
    }
}

pub fn read_bar_position_sync() -> Option<String> {
    Some(read_panel_settings_sync().position)
}

pub async fn sync_bar_position(anchor_str: &str) {
    let mut settings = read_panel_settings_sync();
    settings.position = anchor_str.to_string();
    sync_panel_settings(settings).await;
}
