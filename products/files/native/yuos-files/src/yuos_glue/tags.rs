//! macOS Finder-style file & folder tags backed by a fast owner index and
//! synchronized with per-directory `.yuos-meta.json` sidecars.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, RwLock};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

const META_FILENAME: &str = ".yuos-meta.json";
const STORE_FILENAME: &str = "finder-tags.json";

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TagColor {
    Red,
    Orange,
    Yellow,
    Green,
    Blue,
    Purple,
    Gray,
    #[default]
    None,
}

impl TagColor {
    pub const COLORED: [Self; 7] = [
        Self::Red,
        Self::Orange,
        Self::Yellow,
        Self::Green,
        Self::Blue,
        Self::Purple,
        Self::Gray,
    ];

    pub const ALL: [Self; 8] = [
        Self::Red,
        Self::Orange,
        Self::Yellow,
        Self::Green,
        Self::Blue,
        Self::Purple,
        Self::Gray,
        Self::None,
    ];

    pub const fn rgb(self) -> Option<(u8, u8, u8)> {
        match self {
            Self::Red => Some((0xFF, 0x3B, 0x30)),
            Self::Orange => Some((0xFF, 0x95, 0x00)),
            Self::Yellow => Some((0xFF, 0xCC, 0x00)),
            Self::Green => Some((0x34, 0xC7, 0x59)),
            Self::Blue => Some((0x00, 0x7A, 0xFF)),
            Self::Purple => Some((0xAF, 0x52, 0xDE)),
            Self::Gray => Some((0x8E, 0x8E, 0x93)),
            Self::None => None,
        }
    }

    pub const fn default_name(self) -> &'static str {
        match self {
            Self::Red => "Red",
            Self::Orange => "Orange",
            Self::Yellow => "Yellow",
            Self::Green => "Green",
            Self::Blue => "Blue",
            Self::Purple => "Purple",
            Self::Gray => "Gray",
            Self::None => "Untinted",
        }
    }

    pub fn from_label_guess(name: &str) -> Self {
        match name.trim().to_ascii_lowercase().as_str() {
            "red" | "urgent" | "important" | "红" | "红色" | "紧急" => Self::Red,
            "orange" | "橙" | "橙色" => Self::Orange,
            "yellow" | "黄" | "黄色" => Self::Yellow,
            "green" | "done" | "approved" | "绿" | "绿色" | "已完成" => Self::Green,
            "blue" | "work" | "project" | "蓝" | "蓝色" => Self::Blue,
            "purple" | "design" | "紫" | "紫色" => Self::Purple,
            "gray" | "grey" | "archive" | "灰" | "灰色" => Self::Gray,
            _ => Self::Blue,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct TagDef {
    pub name: String,
    pub color: TagColor,
    #[serde(default = "default_true")]
    pub favorite: bool,
    #[serde(default = "default_true")]
    pub sidebar: bool,
}

const fn default_true() -> bool {
    true
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TagPresence {
    All,
    Some,
    None,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct PersistedTagStore {
    #[serde(default = "default_tags")]
    tags: Vec<TagDef>,
    #[serde(default)]
    paths: BTreeMap<String, Vec<String>>,
}

impl Default for PersistedTagStore {
    fn default() -> Self {
        Self {
            tags: default_tags(),
            paths: BTreeMap::new(),
        }
    }
}

fn default_tags() -> Vec<TagDef> {
    TagColor::COLORED
        .into_iter()
        .map(|color| TagDef {
            name: color.default_name().to_string(),
            color,
            favorite: true,
            sidebar: true,
        })
        .collect()
}

static CACHE: LazyLock<RwLock<Option<PersistedTagStore>>> = LazyLock::new(|| RwLock::new(None));

fn store_path() -> PathBuf {
    if let Some(dir) = std::env::var_os("YUOS_DATA_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(dir).join(STORE_FILENAME);
    }
    let home = std::env::var_os("YUOS_OWNER_HOME")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    home.join(".local/share/yuos/apps/yuos-files")
        .join(STORE_FILENAME)
}

fn normalize_path_key(path: &Path) -> String {
    let resolved = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let mut text = resolved.to_string_lossy().into_owned();
    while text.len() > 1 && text.ends_with('/') {
        text.pop();
    }
    text
}

fn load_from_disk() -> PersistedTagStore {
    let path = store_path();
    let Ok(raw) = fs::read_to_string(&path) else {
        return PersistedTagStore::default();
    };
    serde_json::from_str::<PersistedTagStore>(&raw).unwrap_or_default()
}

fn save_to_disk(store: &PersistedTagStore) -> Result<(), String> {
    let path = store_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("json.tmp");
    let payload = serde_json::to_vec_pretty(store).map_err(|e| e.to_string())?;
    let mut file = fs::File::create(&tmp).map_err(|e| e.to_string())?;
    file.write_all(&payload).map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())?;
    fs::rename(&tmp, &path).map_err(|e| e.to_string())
}

fn with_read<R>(f: impl FnOnce(&PersistedTagStore) -> R) -> R {
    {
        let guard = CACHE.read().unwrap_or_else(|e| e.into_inner());
        if let Some(store) = guard.as_ref() {
            return f(store);
        }
    }
    let loaded = load_from_disk();
    let out = f(&loaded);
    let mut guard = CACHE.write().unwrap_or_else(|e| e.into_inner());
    if guard.is_none() {
        *guard = Some(loaded);
    }
    out
}

fn with_write<R>(
    f: impl FnOnce(&mut PersistedTagStore) -> Result<(R, bool), String>,
) -> Result<R, String> {
    let mut guard = CACHE.write().unwrap_or_else(|e| e.into_inner());
    if guard.is_none() {
        *guard = Some(load_from_disk());
    }
    let store = guard.as_mut().expect("initialized");
    let (result, dirty) = f(store)?;
    if dirty {
        save_to_disk(store)?;
    }
    Ok(result)
}

fn validate_tag_name(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Tag name cannot be empty".into());
    }
    if trimmed.len() > 64 {
        return Err("Tag name is too long".into());
    }
    if trimmed.chars().any(char::is_control) {
        return Err("Tag name cannot contain control characters".into());
    }
    Ok(trimmed.to_string())
}

fn ensure_tag_defined(store: &mut PersistedTagStore, name: &str, preferred: Option<TagColor>) {
    if store.tags.iter().any(|t| t.name == name) {
        return;
    }
    let fav_count = store.tags.iter().filter(|t| t.favorite).count();
    store.tags.push(TagDef {
        name: name.to_string(),
        color: preferred.unwrap_or_else(|| TagColor::from_label_guess(name)),
        favorite: fav_count < 7,
        sidebar: true,
    });
}

fn write_sidecar_for_path(path: &Path, tags: &[String]) {
    let Some(parent) = path.parent() else {
        return;
    };
    let Some(base) = path.file_name().and_then(|n| n.to_str()) else {
        return;
    };
    if base.is_empty() || base == META_FILENAME {
        return;
    }
    let meta_path = parent.join(META_FILENAME);
    if fs::symlink_metadata(&meta_path).is_ok_and(|m| m.file_type().is_symlink()) {
        return;
    }
    let mut root_map: Map<String, Value> = fs::read_to_string(&meta_path)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| match v {
            Value::Object(map) => Some(map),
            _ => None,
        })
        .unwrap_or_default();

    if tags.is_empty() {
        let remove_entry = match root_map.get_mut(base) {
            Some(Value::Object(obj)) => {
                obj.remove("tags");
                obj.is_empty()
            }
            _ => true,
        };
        if remove_entry {
            root_map.remove(base);
        }
    } else {
        let entry = root_map
            .entry(base.to_string())
            .or_insert_with(|| Value::Object(Map::new()));
        if !entry.is_object() {
            *entry = Value::Object(Map::new());
        }
        if let Value::Object(obj) = entry {
            obj.insert(
                "tags".to_string(),
                Value::Array(tags.iter().cloned().map(Value::String).collect()),
            );
        }
    }

    if root_map.is_empty() {
        let _ = fs::remove_file(&meta_path);
        return;
    }
    let tmp = parent.join(".yuos-meta.json.tmp");
    if let Ok(bytes) = serde_json::to_vec_pretty(&Value::Object(root_map))
        && let Ok(mut f) = fs::File::create(&tmp)
        && f.write_all(&bytes).is_ok()
    {
        let _ = f.sync_all();
        let _ = fs::rename(&tmp, &meta_path);
    }
}

/// Reconcile `<dir>/.yuos-meta.json` tags (e.g. written via `fs.tag` MCP) into the GUI index.
pub fn sync_directory_sidecar(dir: &Path) {
    let meta_path = dir.join(META_FILENAME);
    let Ok(meta_stat) = fs::symlink_metadata(&meta_path) else {
        return;
    };
    if meta_stat.file_type().is_symlink() || !meta_stat.is_file() {
        return;
    }
    let Ok(raw) = fs::read_to_string(&meta_path) else {
        return;
    };
    let Ok(Value::Object(map)) = serde_json::from_str::<Value>(&raw) else {
        return;
    };
    let _ = with_write(|store| {
        let mut changed = false;
        for (file_name, entry) in map {
            let Some(arr) = entry.get("tags").and_then(Value::as_array) else {
                continue;
            };
            let parsed: Vec<String> = arr
                .iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .collect();
            if parsed.is_empty() {
                continue;
            }
            let full = dir.join(&file_name);
            if !full.exists() {
                continue;
            }
            let key = normalize_path_key(&full);
            for tag in &parsed {
                ensure_tag_defined(store, tag, None);
            }
            let current = store.paths.entry(key).or_default();
            for tag in parsed {
                if !current.contains(&tag) {
                    current.push(tag);
                    changed = true;
                }
            }
        }
        Ok(((), changed))
    });
}

pub fn all_tags() -> Vec<TagDef> {
    with_read(|store| store.tags.clone())
}

pub fn sidebar_tags() -> Vec<TagDef> {
    with_read(|store| store.tags.iter().filter(|t| t.sidebar).cloned().collect())
}

pub fn favorite_tags() -> Vec<TagDef> {
    with_read(|store| {
        let mut favs: Vec<TagDef> = store.tags.iter().filter(|t| t.favorite).take(7).cloned().collect();
        if favs.is_empty() {
            favs.extend(store.tags.iter().take(7).cloned());
        }
        favs
    })
}

pub fn tags_for_path(path: &Path) -> Vec<TagDef> {
    let key = path.to_string_lossy();
    let trimmed = key.trim_end_matches('/');
    with_read(|store| {
        let names = store
            .paths
            .get(trimmed)
            .or_else(|| {
                fs::canonicalize(path)
                    .ok()
                    .and_then(|c| store.paths.get(c.to_string_lossy().trim_end_matches('/')))
            });
        let Some(names) = names else {
            return Vec::new();
        };
        names
            .iter()
            .map(|name| {
                store
                    .tags
                    .iter()
                    .find(|t| &t.name == name)
                    .cloned()
                    .unwrap_or(TagDef {
                        name: name.clone(),
                        color: TagColor::from_label_guess(name),
                        favorite: false,
                        sidebar: true,
                    })
            })
            .collect()
    })
}

pub fn presence_for_paths(paths: &[PathBuf], tag_name: &str) -> TagPresence {
    if paths.is_empty() {
        return TagPresence::None;
    }
    with_read(|store| {
        let mut hits = 0usize;
        for path in paths {
            let key = normalize_path_key(path);
            if store
                .paths
                .get(&key)
                .is_some_and(|list| list.iter().any(|t| t == tag_name))
            {
                hits += 1;
            }
        }
        if hits == 0 {
            TagPresence::None
        } else if hits == paths.len() {
            TagPresence::All
        } else {
            TagPresence::Some
        }
    })
}

pub fn toggle_tag_on_paths(paths: &[PathBuf], tag_name: &str) -> Result<bool, String> {
    let tag_name = validate_tag_name(tag_name)?;
    if paths.is_empty() {
        return Ok(false);
    }
    let keys: Vec<(PathBuf, String)> = paths
        .iter()
        .map(|p| (p.clone(), normalize_path_key(p)))
        .collect();

    let (added, sidecar_updates) = with_write(|store| {
        ensure_tag_defined(store, &tag_name, None);
        let all_have = keys.iter().all(|(_, k)| {
            store
                .paths
                .get(k)
                .is_some_and(|list| list.iter().any(|t| t == &tag_name))
        });
        let mut updates = Vec::with_capacity(keys.len());
        if all_have {
            for (orig, key) in &keys {
                let next = if let Some(list) = store.paths.get_mut(key) {
                    list.retain(|t| t != &tag_name);
                    let cloned = list.clone();
                    if list.is_empty() {
                        store.paths.remove(key);
                    }
                    cloned
                } else {
                    Vec::new()
                };
                updates.push((orig.clone(), next));
            }
            Ok(((false, updates), true))
        } else {
            for (orig, key) in &keys {
                let list = store.paths.entry(key.clone()).or_default();
                if !list.contains(&tag_name) {
                    list.push(tag_name.clone());
                }
                updates.push((orig.clone(), list.clone()));
            }
            Ok(((true, updates), true))
        }
    })?;

    for (path, next_tags) in sidecar_updates {
        write_sidecar_for_path(&path, &next_tags);
    }
    Ok(added)
}

pub fn create_tag(
    name: &str,
    color: TagColor,
    apply_to: &[PathBuf],
) -> Result<String, String> {
    let clean = validate_tag_name(name)?;
    let keys: Vec<(PathBuf, String)> = apply_to
        .iter()
        .map(|p| (p.clone(), normalize_path_key(p)))
        .collect();

    let updates = with_write(|store| {
        if let Some(existing) = store.tags.iter_mut().find(|t| t.name.eq_ignore_ascii_case(&clean)) {
            existing.color = color;
            existing.sidebar = true;
            let canonical_name = existing.name.clone();
            let mut sidecars = Vec::new();
            for (orig, key) in &keys {
                let list = store.paths.entry(key.clone()).or_default();
                if !list.contains(&canonical_name) {
                    list.push(canonical_name.clone());
                }
                sidecars.push((orig.clone(), list.clone()));
            }
            return Ok(((canonical_name, sidecars), true));
        }
        let fav_count = store.tags.iter().filter(|t| t.favorite).count();
        store.tags.push(TagDef {
            name: clean.clone(),
            color,
            favorite: fav_count < 7,
            sidebar: true,
        });
        let mut sidecars = Vec::new();
        for (orig, key) in &keys {
            let list = store.paths.entry(key.clone()).or_default();
            if !list.contains(&clean) {
                list.push(clean.clone());
            }
            sidecars.push((orig.clone(), list.clone()));
        }
        Ok(((clean.clone(), sidecars), true))
    })?;

    let (final_name, sidecars) = updates;
    for (path, next_tags) in sidecars {
        write_sidecar_for_path(&path, &next_tags);
    }
    Ok(final_name)
}

pub fn set_tag_color(name: &str, color: TagColor) -> Result<(), String> {
    with_write(|store| {
        let Some(tag) = store.tags.iter_mut().find(|t| t.name == name) else {
            return Err(format!("Tag `{name}` not found"));
        };
        if tag.color == color {
            return Ok(((), false));
        }
        tag.color = color;
        Ok(((), true))
    })
}

pub fn rename_tag(old_name: &str, new_name: &str, color: TagColor) -> Result<String, String> {
    let clean = validate_tag_name(new_name)?;
    let (final_name, sidecars) = with_write(|store| {
        if old_name != clean && store.tags.iter().any(|t| t.name == clean) {
            return Err(format!("Tag `{clean}` already exists"));
        }
        let Some(tag) = store.tags.iter_mut().find(|t| t.name == old_name) else {
            return Err(format!("Tag `{old_name}` not found"));
        };
        tag.name = clean.clone();
        tag.color = color;

        let mut updates = Vec::new();
        if old_name != clean {
            for (key, list) in &mut store.paths {
                let mut touched = false;
                for item in list.iter_mut() {
                    if item == old_name {
                        *item = clean.clone();
                        touched = true;
                    }
                }
                if touched {
                    let mut dedup = HashSet::new();
                    list.retain(|x| dedup.insert(x.clone()));
                    updates.push((PathBuf::from(key.clone()), list.clone()));
                }
            }
        }
        Ok(((clean.clone(), updates), true))
    })?;

    for (path, next_tags) in sidecars {
        write_sidecar_for_path(&path, &next_tags);
    }
    Ok(final_name)
}

pub fn delete_tag(name: &str) -> Result<(), String> {
    let sidecars = with_write(|store| {
        let before = store.tags.len();
        store.tags.retain(|t| t.name != name);
        let mut updates = Vec::new();
        let mut empty_keys = Vec::new();
        for (key, list) in &mut store.paths {
            let had = list.len();
            list.retain(|t| t != name);
            if list.len() != had {
                updates.push((PathBuf::from(key.clone()), list.clone()));
                if list.is_empty() {
                    empty_keys.push(key.clone());
                }
            }
        }
        for key in empty_keys {
            store.paths.remove(&key);
        }
        Ok((updates.clone(), store.tags.len() != before || !updates.is_empty()))
    })?;

    for (path, next_tags) in sidecars {
        write_sidecar_for_path(&path, &next_tags);
    }
    Ok(())
}

pub fn paths_for_tag(tag_name: &str) -> Vec<PathBuf> {
    with_read(|store| {
        store
            .paths
            .iter()
            .filter_map(|(key, list)| {
                if list.iter().any(|t| t == tag_name) {
                    let p = PathBuf::from(key);
                    p.exists().then_some(p)
                } else {
                    None
                }
            })
            .collect()
    })
}
