// SPDX-License-Identifier: GPL-3.0-only
//! A private presentation cache of the OS owner's preferences, never an owner mount.

use cosmic::cosmic_config as local;
pub use local::{ConfigGet, ConfigSet, CosmicConfigEntry, Error};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

static FAILURE: OnceLock<Mutex<Option<String>>> = OnceLock::new();
static CANDIDATE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static SNAPSHOT_CACHE: OnceLock<
    Mutex<std::collections::HashMap<String, (std::time::Instant, Vec<Entry>)>>,
> = OnceLock::new();

pub fn failure() -> Option<String> {
    FAILURE
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap()
        .clone()
        .or_else(yuos_settings_provider_client::failure)
}

pub fn user_keyboard_layouts() -> Result<xkb_data::KeyboardLayouts, Error> {
    let entries = call("keyboard-catalog", "read", &[])?;
    let parent = std::env::var_os("YUOS_DATA_DIR")
        .map(PathBuf::from)
        .ok_or_else(|| {
            failed("owner keyboard catalog requires the authenticated App data binding")
        })?
        .join(".cache")
        .join("owner-preferences");
    std::fs::create_dir_all(&parent)?;
    let path = parent.join(format!(
        "catalog-{}-{}",
        std::process::id(),
        CANDIDATE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::create_dir(&path)?;
    let _cache = Cache(path.clone());
    let mut layouts = Vec::new();
    for entry in entries {
        if !matches!(entry.key.as_str(), "xdg" | "legacy") {
            return Err(failed("invalid owner keyboard catalog source"));
        }
        let xml = path.join("catalog.xml");
        std::fs::write(&xml, entry.value)?;
        let catalog = xkb_data::get_keyboard_layouts(
            xml.to_str()
                .ok_or_else(|| failed("private keyboard catalog path is not UTF-8"))?,
        )?;
        layouts.extend(catalog.layout_list.layout);
    }
    Ok(xkb_data::KeyboardLayouts {
        layout_list: xkb_data::LayoutList { layout: layouts },
    })
}

fn failed(error: impl std::fmt::Display) -> Error {
    let message = error.to_string();
    *FAILURE.get_or_init(|| Mutex::new(None)).lock().unwrap() = Some(message.clone());
    Error::Io(std::io::Error::other(message))
}

fn canonical_id(id: &str) -> &str {
    // Retained shared types keep upstream IDs; the installed OS owns these namespaces.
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

fn namespace(id: &str) -> Option<&'static str> {
    let id = canonical_id(id);
    Some(match id {
        "com.yuos.Comp" => "compositor",
        "com.yuos.Workspaces" => "workspaces",
        "com.yuos.Tk" => "toolkit",
        "com.yuos.Theme.Mode" => "theme-mode",
        "com.yuos.Theme.Light" => "theme-light",
        "com.yuos.Theme.Dark" => "theme-dark",
        "com.yuos.Theme.Light.Builder" => "theme-builder-light",
        "com.yuos.Theme.Dark.Builder" => "theme-builder-dark",
        "com.yuos.Panel.Panel" => "panel",
        "com.yuos.Panel.Dock" => "dock",
        "com.yuos.Panel" => "panel-container",
        "com.yuos.Idle" => "idle",
        "com.yuos.Audio" => "audio",
        "com.yuos.SettingsDaemon" => "daemon",
        "com.yuos.AppletTime" => "time",
        "com.yuos.Settings.Shortcuts" => "shortcuts",
        "com.yuos.Settings.WindowRules" => "window-rules",
        "com.yuos.Background" => "background",
        "com.yuos.Settings" => "regional",
        _ => return None,
    })
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Entry {
    key: String,
    value: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    action: String,
    namespace: String,
    version: u8,
    #[serde(default)]
    status: Option<String>,
    entries: Vec<Entry>,
}

fn namespace_config_id(namespace: &str) -> Option<&'static str> {
    Some(match namespace {
        "compositor" => "com.yuos.Comp",
        "workspaces" => "com.yuos.Workspaces",
        "toolkit" => "com.yuos.Tk",
        "theme-mode" => "com.yuos.Theme.Mode",
        "theme-light" => "com.yuos.Theme.Light",
        "theme-dark" => "com.yuos.Theme.Dark",
        "theme-builder-light" => "com.yuos.Theme.Light.Builder",
        "theme-builder-dark" => "com.yuos.Theme.Dark.Builder",
        "panel" => "com.yuos.Panel.Panel",
        "dock" => "com.yuos.Panel.Dock",
        "panel-container" => "com.yuos.Panel",
        "idle" => "com.yuos.Idle",
        "audio" => "com.yuos.Audio",
        "daemon" => "com.yuos.SettingsDaemon",
        "time" => "com.yuos.AppletTime",
        "shortcuts" => "com.yuos.Settings.Shortcuts",
        "window-rules" => "com.yuos.Settings.WindowRules",
        "background" | "background-state" => "com.yuos.Background",
        "regional" => "com.yuos.Settings",
        _ => return None,
    })
}

fn call_preferences_host_direct(
    namespace: &str,
    action: &str,
    entries: &[Entry],
) -> Option<Result<Vec<Entry>, Error>> {
    if std::env::var_os("YUOS_HOST_DIRECT").is_none()
        || std::env::var_os("YUOS_KERNEL_BIN").is_some()
    {
        return None;
    }
    let home = crate::display_settings::owner_home()?;
    if namespace == "keyboard-catalog" {
        if action != "read" {
            return None;
        }
        let mut out = Vec::new();
        for (key, rel) in [
            ("xdg", ".config/xkb/rules/evdev.extras.xml"),
            ("legacy", ".xkb/rules/evdev.extras.xml"),
        ] {
            let p = home.join(rel);
            if let Ok(value) = std::fs::read_to_string(&p) {
                out.push(Entry {
                    key: key.to_string(),
                    value,
                });
            }
        }
        return Some(Ok(out));
    }
    let config_id = namespace_config_id(namespace)?;
    let dir = if namespace == "background-state" {
        home.join(".local/state/cosmic").join(config_id).join("v1")
    } else {
        home.join(".config/cosmic").join(config_id).join("v1")
    };
    match action {
        "read" => {
            if !dir.is_dir() {
                return Some(Ok(Vec::new()));
            }
            let mut out = Vec::new();
            let rd = match std::fs::read_dir(&dir) {
                Ok(rd) => rd,
                Err(e) => return Some(Err(Error::from(e))),
            };
            for item in rd.flatten() {
                let Ok(ft) = item.file_type() else { continue };
                if !ft.is_file() {
                    continue;
                }
                let key = item.file_name().to_string_lossy().into_owned();
                if !valid_key(&key) {
                    continue;
                }
                if let Ok(value) = std::fs::read_to_string(item.path()) {
                    out.push(Entry { key, value });
                }
            }
            out.sort_by(|a, b| a.key.cmp(&b.key));
            Some(Ok(out))
        }
        "write" => {
            if let Err(e) = std::fs::create_dir_all(&dir) {
                return Some(Err(Error::from(e)));
            }
            for entry in entries {
                if !valid_key(&entry.key) {
                    return Some(Err(Error::InvalidName(entry.key.clone())));
                }
                if let Err(e) = std::fs::write(dir.join(&entry.key), &entry.value) {
                    return Some(Err(Error::from(e)));
                }
            }
            Some(Ok(entries.to_vec()))
        }
        _ => None,
    }
}

#[cfg(unix)]
fn call_preferences_socket(
    namespace: &str,
    action: &str,
    entries: &[Entry],
) -> Option<Result<Value, String>> {
    use std::io::{Read, Write};
    use std::os::unix::net::UnixStream;
    use std::time::Duration;

    if std::env::var_os("YUOS_KERNEL_BIN").is_some() {
        return None;
    }
    let session = std::env::var("YUOS_SESSION").ok().filter(|s| !s.is_empty())?;
    let socket_path = std::env::var_os("YUOS_BROKER_SOCKET")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/run/yuos/yuosd.sock"));
    if !socket_path.exists() {
        return None;
    }

    let mut params = json!({
        "session": session,
        "namespace": namespace,
        "version": 1,
        "action": action,
    });
    if action == "write" {
        params["entries"] = serde_json::to_value(entries).ok()?;
    }
    let req_id = format!(
        "pref-{}-{}",
        std::process::id(),
        CANDIDATE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    );
    let envelope = json!({
        "v": 2,
        "id": req_id,
        "command": "system.desktop-preferences.control",
        "params": params,
    });
    let body = serde_json::to_vec(&envelope).ok()?;
    let mut stream = UnixStream::connect(&socket_path).ok()?;
    let timeout = Some(Duration::from_secs(10));
    let _ = stream.set_read_timeout(timeout);
    let _ = stream.set_write_timeout(timeout);

    let mut frame = Vec::with_capacity(10 + body.len());
    frame.extend_from_slice(b"CBK1");
    frame.push(0x01);
    frame.push(0x00);
    frame.extend_from_slice(&(body.len() as u32).to_be_bytes());
    frame.extend_from_slice(&body);
    stream.write_all(&frame).and_then(|()| stream.flush()).ok()?;

    let mut header = [0u8; 10];
    stream.read_exact(&mut header).ok()?;
    if (&header[0..4] != b"CBK1" && &header[0..4] != b"YOS1") || header[4] != 0x02 {
        return None;
    }
    let len = u32::from_be_bytes([header[6], header[7], header[8], header[9]]) as usize;
    if len > 16 * 1024 * 1024 {
        return None;
    }
    let mut resp_bytes = vec![0u8; len];
    stream.read_exact(&mut resp_bytes).ok()?;
    let resp: Value = serde_json::from_slice(&resp_bytes).ok()?;
    if resp["ok"].as_bool() == Some(true) {
        Some(Ok(resp.get("result").cloned().unwrap_or(Value::Null)))
    } else {
        let msg = resp["error"]["message"]
            .as_str()
            .or_else(|| resp["error"].as_str())
            .unwrap_or("desktop preferences request failed")
            .to_string();
        Some(Err(msg))
    }
}

#[cfg(not(unix))]
fn call_preferences_socket(
    _namespace: &str,
    _action: &str,
    _entries: &[Entry],
) -> Option<Result<Value, String>> {
    None
}

/// Owner-preference namespaces whose latest read failed, so only the pages that
/// depend on them report the failure.
static READ_FAILURES: OnceLock<Mutex<std::collections::HashMap<String, String>>> = OnceLock::new();

/// The latest read failure for any owner-preference namespace the page depends on.
pub fn page_failure(page_id: &str) -> Option<String> {
    let namespaces: &[&str] = match page_id {
        "accessibility" => &[
            "daemon",
            "theme-mode",
            "theme-light",
            "theme-dark",
            "theme-builder-light",
            "theme-builder-dark",
        ],
        "accessibility_magnifier" => &["compositor", "shortcuts"],
        "appearance" => &[
            "theme-mode",
            "theme-light",
            "theme-dark",
            "theme-builder-light",
            "theme-builder-dark",
            "toolkit",
            "compositor",
            "panel",
            "dock",
        ],
        "dock" | "dock_applets" => &["dock", "panel-container"],
        "panel" | "panel_applets" => &["panel", "panel-container"],
        "keyboard" => &["compositor", "keyboard-catalog"],
        "legacy-applications" | "touchpad" | "mouse" | "input-devices" => &["compositor"],
        "power" => &["idle"],
        "sound" => &["audio"],
        "time-date" => &["time"],
        "time-region" => &["regional", "time"],
        "wallpaper" => &["background", "background-state"],
        "window-management" => &["compositor", "toolkit", "shortcuts"],
        "workspaces" => &["compositor", "workspaces"],
        "default-apps"
        | "keyboard-shortcuts"
        | "custom-shortcuts"
        | "accessibility-shortcuts"
        | "manage-windows"
        | "move-windows"
        | "nav-shortcuts"
        | "window-tiling"
        | "system-shortcut" => &["shortcuts"],
        _ => return None,
    };
    let failures = READ_FAILURES
        .get_or_init(|| Mutex::new(std::collections::HashMap::new()))
        .lock()
        .unwrap();
    namespaces
        .iter()
        .find_map(|namespace| failures.get(*namespace).cloned())
}

fn call(namespace: &str, action: &str, entries: &[Entry]) -> Result<Vec<Entry>, Error> {
    let result = call_provider(namespace, action, entries);
    if action == "read" {
        let mut failures = READ_FAILURES
            .get_or_init(|| Mutex::new(std::collections::HashMap::new()))
            .lock()
            .unwrap();
        match &result {
            Ok(_) => {
                failures.remove(namespace);
            }
            Err(error) => {
                failures.insert(namespace.to_string(), error.to_string());
            }
        }
    }
    result
}

fn call_provider(namespace: &str, action: &str, entries: &[Entry]) -> Result<Vec<Entry>, Error> {
    if action == "read" {
        if let Some((ts, cached)) = SNAPSHOT_CACHE
            .get_or_init(|| Mutex::new(std::collections::HashMap::new()))
            .lock()
            .unwrap()
            .get(namespace)
        {
            if ts.elapsed() < std::time::Duration::from_secs(3) {
                return Ok(cached.clone());
            }
        }
    } else if action == "write" {
        SNAPSHOT_CACHE
            .get_or_init(|| Mutex::new(std::collections::HashMap::new()))
            .lock()
            .unwrap()
            .remove(namespace);
    }

    if let Some(direct_res) = call_preferences_host_direct(namespace, action, entries) {
        let res = direct_res?;
        if action == "read" {
            SNAPSHOT_CACHE
                .get_or_init(|| Mutex::new(std::collections::HashMap::new()))
                .lock()
                .unwrap()
                .insert(
                    namespace.to_string(),
                    (std::time::Instant::now(), res.clone()),
                );
        }
        return Ok(res);
    }

    let response = if let Some(sock_res) = call_preferences_socket(namespace, action, entries) {
        sock_res.map_err(failed)?
    } else {
        let mut request = json!({"namespace":namespace,"version":1,"action":action});
        if action == "write" {
            request["entries"] = serde_json::to_value(entries).map_err(failed)?;
        }
        let input = serde_json::to_vec(&request).map_err(failed)?;
        std::thread::Builder::new()
            .name("owner-preferences-wire".into())
            .spawn(move || {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|error| error.to_string())?;
                runtime
                    .block_on(yuos_sdk::yu_call_json_async_with_stdin_binary(
                        "/usr/local/bin/yu",
                        "desktop-preferences",
                        "control",
                        ["__desktop-preferences", "--request-stdin"],
                        &input,
                    ))
                    .map_err(|error| error.to_string())
            })
            .map_err(failed)?
            .join()
            .map_err(|_| failed("OS preference transport stopped; the outcome is unconfirmed"))?
            .map_err(failed)?
    };
    let decoded = decode(namespace, action, entries, response)?;
    if action == "read" {
        SNAPSHOT_CACHE
            .get_or_init(|| Mutex::new(std::collections::HashMap::new()))
            .lock()
            .unwrap()
            .insert(
                namespace.to_string(),
                (std::time::Instant::now(), decoded.clone()),
            );
    } else if action == "write" {
        SNAPSHOT_CACHE
            .get_or_init(|| Mutex::new(std::collections::HashMap::new()))
            .lock()
            .unwrap()
            .remove(namespace);
    }
    Ok(decoded)
}

fn decode(
    namespace: &str,
    action: &str,
    requested: &[Entry],
    value: Value,
) -> Result<Vec<Entry>, Error> {
    if value.to_string().len() > 256 * 1024 {
        return Err(failed("OS preference snapshot exceeded its bound"));
    }
    let snapshot: Snapshot = serde_json::from_value(value).map_err(failed)?;
    if snapshot.namespace != namespace
        || snapshot.action != action
        || snapshot.version != 1
        || snapshot.entries.len() > 128
        || (action == "write"
            && (snapshot.status.as_deref() != Some("applied") || snapshot.entries != requested))
        || (action == "read" && snapshot.status.is_some())
    {
        return Err(failed(
            "OS did not confirm the requested desktop preferences",
        ));
    }
    let mut keys = std::collections::BTreeSet::new();
    for entry in &snapshot.entries {
        if !valid_key(&entry.key)
            || !keys.insert(&entry.key)
            || entry.value.len() > 64 * 1024
            || entry.value.contains('\0')
        {
            return Err(failed("invalid OS desktop preference entry"));
        }
    }
    Ok(snapshot.entries)
}

fn valid_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 64
        && key
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
        && !key.starts_with('.')
}

#[derive(Clone, Debug)]
pub struct Config {
    local: local::Config,
    namespace: Option<&'static str>,
    path: Option<PathBuf>,
    id: String,
    ready: bool,
    _cache: Option<Arc<Cache>>,
}

#[derive(Debug)]
struct Cache(PathBuf);

impl Drop for Cache {
    fn drop(&mut self) {
        if let Err(error) = std::fs::remove_dir_all(&self.0) {
            tracing::warn!(%error, "could not retire private owner-preference cache");
        }
    }
}

impl std::ops::Deref for Config {
    type Target = local::Config;

    fn deref(&self) -> &Self::Target {
        &self.local
    }
}

impl Config {
    pub fn new(id: &str, version: u64) -> Result<Self, Error> {
        let id = canonical_id(id);
        let namespace = namespace(id).ok_or_else(|| Error::InvalidName(id.into()))?;
        if version != 1 {
            return Err(Error::InvalidName(format!("{id}/v{version}")));
        }
        let data = std::env::var_os("YUOS_DATA_DIR")
            .map(PathBuf::from)
            .or_else(|| {
                if std::env::var_os("YUOS_HOST_DIRECT").is_some() {
                    crate::display_settings::owner_home()
                        .map(|h| h.join(".local/share/yuos/apps/yuos-settings"))
                } else {
                    None
                }
            });
        let Some(data) = data else {
            let _ = failed("owner preferences require the authenticated App data binding");
            return Ok(Self {
                local: local::Config::system(id, version)?,
                namespace: Some(namespace),
                path: None,
                id: id.into(),
                ready: false,
                _cache: None,
            });
        };
        let parent = data.join(".cache").join("owner-preferences");
        std::fs::create_dir_all(&parent)?;
        let base = parent.join(format!(
            "{namespace}-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(failed)?
                .as_nanos(),
            CANDIDATE.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        ));
        std::fs::create_dir(&base)?;
        let cache = Arc::new(Cache(base.clone()));
        let path = base.join("cosmic").join(id).join("v1");
        let local = local::Config::with_custom_path(id, version, base)?;
        let mut config = Self {
            local,
            namespace: Some(namespace),
            path: Some(path),
            id: id.into(),
            ready: false,
            _cache: Some(cache),
        };
        let _ = config.refresh();
        Ok(config)
    }

    pub fn system(id: &str, version: u64) -> Result<Self, Error> {
        let id = canonical_id(id);
        Ok(Self {
            local: local::Config::system(id, version)?,
            namespace: None,
            path: None,
            id: id.into(),
            ready: true,
            _cache: None,
        })
    }

    pub fn new_state(id: &str, version: u64) -> Result<Self, Error> {
        let id = canonical_id(id);
        if id != "com.yuos.Background" {
            return Err(Error::InvalidName(id.into()));
        }
        let mut config = Self::new(id, version)?;
        config.namespace = Some("background-state");
        let _ = config.refresh();
        Ok(config)
    }

    pub fn refresh(&mut self) -> Result<(), Error> {
        self.ready = false;
        let Some(namespace) = self.namespace else {
            return Ok(());
        };
        let Some(path) = self.path.as_ref() else {
            return Err(failed("owner preference cache is unavailable"));
        };
        // A denied refresh must not reuse a previous session's owner snapshot.
        for entry in std::fs::read_dir(path)? {
            let entry = entry?;
            if entry.file_type()?.is_file() {
                std::fs::remove_file(entry.path())?;
            }
        }
        install_defaults(&self.id, path)?;
        let entries = call(namespace, "read", &[])?;
        install(path, &entries)?;
        self.ready = true;
        Ok(())
    }

    pub fn entry<T: CosmicConfigEntry>(&self) -> Result<T, Error> {
        if !self.ready {
            return Err(failed(
                "owner preference snapshot was not authorized or available",
            ));
        }
        read_entry(&self.local)
    }

    fn write(&self, entries: &[Entry]) -> Result<(), Error> {
        let namespace = self
            .namespace
            .ok_or_else(|| failed("system defaults are read-only"))?;
        call(namespace, "write", entries)?;
        if let Some(path) = &self.path {
            install(path, entries).map_err(|error| {
                failed(format!(
                    "OS saved the preferences but the presentation cache failed: {error}; refresh before retrying"
                ))
            })?;
        }
        Ok(())
    }

    pub fn transaction(&self) -> Transaction<'_> {
        Transaction {
            config: self,
            entries: Mutex::new(Vec::new()),
        }
    }

    pub fn write_entry<T: CosmicConfigEntry>(&self, entry: &T) -> Result<(), Error> {
        self.edit_raw(&mut (), |_, config| entry.write_entry(config))
    }

    pub fn edit<T: Clone + CosmicConfigEntry, R>(
        &self,
        value: &mut T,
        change: impl FnOnce(&mut T, &local::Config) -> Result<R, Error>,
    ) -> Result<R, Error> {
        self.edit_raw(value, |next, local| {
            *next = read_entry(local)?;
            change(next, local)
        })
    }

    pub fn edit_raw<T: Clone, R>(
        &self,
        value: &mut T,
        change: impl FnOnce(&mut T, &local::Config) -> Result<R, Error>,
    ) -> Result<R, Error> {
        let path = self
            .path
            .as_ref()
            .ok_or_else(|| failed("no App preference cache"))?;
        let namespace = self
            .namespace
            .ok_or_else(|| failed("system defaults are read-only"))?;
        let current = call(namespace, "read", &[])?;
        for entry in std::fs::read_dir(path)? {
            let entry = entry?;
            if entry.file_type()?.is_file() {
                std::fs::remove_file(entry.path())?;
            }
        }
        install_defaults(&self.id, path)?;
        install(path, &current)?;
        let candidate = path.join(format!(
            ".candidate-{}-{}",
            std::process::id(),
            CANDIDATE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let result = (|| {
            let config = local::Config::with_custom_path(&self.id, 1, candidate.clone())?;
            let directory = candidate.join("cosmic").join(&self.id).join("v1");
            for entry in std::fs::read_dir(path)? {
                let entry = entry?;
                if entry.file_type()?.is_file() {
                    std::fs::copy(entry.path(), directory.join(entry.file_name()))?;
                }
            }
            let mut next = value.clone();
            let result = change(&mut next, &config)?;
            let mut entries = Vec::new();
            for entry in std::fs::read_dir(directory)? {
                let entry = entry?;
                let key = entry.file_name().to_string_lossy().into_owned();
                if !valid_key(&key) || !entry.file_type()?.is_file() {
                    return Err(failed("invalid private preference candidate"));
                }
                let body = std::fs::read_to_string(entry.path())?;
                if std::fs::read_to_string(path.join(&key)).ok().as_deref() != Some(&body) {
                    entries.push(Entry { key, value: body });
                }
            }
            entries.sort_by(|left, right| left.key.cmp(&right.key));
            if !entries.is_empty() {
                self.write(&entries)?;
            }
            *value = next;
            Ok(result)
        })();
        if candidate.exists() {
            std::fs::remove_dir_all(candidate)?;
        }
        result
    }
}

fn read_entry<T: CosmicConfigEntry>(config: &local::Config) -> Result<T, Error> {
    match T::get_entry(config) {
        Ok(value) => Ok(value),
        Err((errors, value)) => {
            if errors.iter().all(|error| matches!(error, Error::NotFound | Error::NoConfigDirectory)
                || matches!(error, Error::GetKey(_, cause) if cause.kind() == std::io::ErrorKind::NotFound))
            {
                Ok(value)
            } else {
                Err(failed(errors.iter().map(ToString::to_string).collect::<Vec<_>>().join("; ")))
            }
        }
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
    watch_internal::<T>(id, false)
}

pub fn watch_state<T>(id: &'static str) -> cosmic::iced::Subscription<local::Update<T>>
where
    T: 'static + Send + Sync + PartialEq + Clone + CosmicConfigEntry,
{
    watch_internal::<T>(id, true)
}

fn watch_internal<T>(id: &'static str, state: bool) -> cosmic::iced::Subscription<local::Update<T>>
where
    T: 'static + Send + Sync + PartialEq + Clone + CosmicConfigEntry,
{
    cosmic::iced::Subscription::run_with((id, state), |(id, state)| {
        let id = *id;
        let state = *state;
        cosmic::iced::stream::channel(
            4,
            move |mut output: futures::channel::mpsc::Sender<local::Update<T>>| async move {
                use futures::SinkExt;
                let mut previous = None;
                loop {
                    let result = tokio::task::spawn_blocking(move || {
                        (if state {
                            Config::new_state(id, T::VERSION)
                        } else {
                            Config::new(id, T::VERSION)
                        })
                        .map(|config| T::get_entry(&config))
                    })
                    .await;
                    let (errors, value) = match result {
                        Ok(Ok(Ok(value))) => (Vec::new(), value),
                        Ok(Ok(Err((errors, value)))) => (errors, value),
                        Ok(Err(error)) => {
                            let _ = failed(error);
                            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                            continue;
                        }
                        Err(error) => {
                            let _ = failed(error);
                            return;
                        }
                    };
                    if previous.as_ref() != Some(&value) {
                        previous = Some(value.clone());
                        if output
                            .send(local::Update {
                                errors,
                                keys: Vec::new(),
                                config: value,
                            })
                            .await
                            .is_err()
                        {
                            return;
                        }
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                }
            },
        )
    })
}
impl ConfigGet for Config {
    fn get<T: serde::de::DeserializeOwned>(&self, key: &str) -> Result<T, Error> {
        if self.namespace.is_some() && !self.ready {
            return Err(failed(
                "owner preference snapshot was not authorized or available",
            ));
        }
        match self.local.get(key) {
            Ok(value) => Ok(value),
            Err(Error::NotFound | Error::NoConfigDirectory) => self.get_system_default(key),
            Err(Error::GetKey(_, cause)) if cause.kind() == std::io::ErrorKind::NotFound => {
                self.get_system_default(key)
            }
            Err(err) => Err(err),
        }
    }

    fn get_local<T: serde::de::DeserializeOwned>(&self, key: &str) -> Result<T, Error> {
        if self.namespace.is_some() && !self.ready {
            return Err(failed(
                "owner preference snapshot was not authorized or available",
            ));
        }
        self.local.get_local(key)
    }

    fn get_system_default<T: serde::de::DeserializeOwned>(&self, key: &str) -> Result<T, Error> {
        local::Config::system(&self.id, 1)?.get_system_default(key)
    }
}

impl ConfigSet for Config {
    fn set<T: Serialize>(&self, key: &str, value: T) -> Result<(), Error> {
        if !valid_key(key) {
            return Err(Error::InvalidName(key.into()));
        }
        self.write(&[Entry {
            key: key.into(),
            value: ron::ser::to_string_pretty(&value, ron::ser::PrettyConfig::new())?,
        }])
    }
}

pub struct Transaction<'a> {
    config: &'a Config,
    entries: Mutex<Vec<Entry>>,
}

impl ConfigSet for Transaction<'_> {
    fn set<T: Serialize>(&self, key: &str, value: T) -> Result<(), Error> {
        if !valid_key(key) {
            return Err(Error::InvalidName(key.into()));
        }
        self.entries.lock().unwrap().push(Entry {
            key: key.into(),
            value: ron::ser::to_string_pretty(&value, ron::ser::PrettyConfig::new())?,
        });
        Ok(())
    }
}

impl Transaction<'_> {
    pub fn commit(self) -> Result<(), Error> {
        let entries = self.entries.into_inner().unwrap();
        if entries.is_empty() {
            return Ok(());
        }
        self.config.write(&entries)
    }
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

fn install(path: &Path, entries: &[Entry]) -> Result<(), Error> {
    for entry in entries {
        if !valid_key(&entry.key) {
            return Err(Error::InvalidName(entry.key.clone()));
        }
        std::fs::write(path.join(&entry.key), &entry.value)?;
    }
    Ok(())
}

fn install_defaults(id: &str, destination: &Path) -> Result<(), Error> {
    let roots =
        std::env::var_os("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    for root in std::env::split_paths(&roots)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
    {
        let path = root.join("cosmic").join(id).join("v1");
        let entries = match std::fs::read_dir(path) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error.into()),
        };
        for entry in entries {
            let entry = entry?;
            let key = entry.file_name().to_string_lossy().into_owned();
            if valid_key(&key) && entry.file_type()?.is_file() {
                std::fs::copy(entry.path(), destination.join(key))?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/test/unit/owner_config.rs"
    ));
}
