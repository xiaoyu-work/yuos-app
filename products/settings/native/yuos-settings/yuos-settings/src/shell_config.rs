// SPDX-License-Identifier: GPL-3.0-only

//! Live Yu OS desktop shell configuration (`~/.config/caelestia/shell.json`).
//! The shell watches this file and applies changes immediately.

use std::path::PathBuf;
use std::process::Command;

use serde_json::{Map, Value};

fn path() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_default()
        .join(".config/caelestia/shell.json")
}

fn read() -> Value {
    std::fs::read_to_string(path())
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| Value::Object(Map::new()))
}

pub fn get(key: &str) -> Option<Value> {
    let mut node = read();
    for part in key.split('.') {
        node = node.get(part)?.clone();
    }
    Some(node)
}

pub fn get_bool(key: &str, default: bool) -> bool {
    get(key).and_then(|v| v.as_bool()).unwrap_or(default)
}

pub fn get_f64(key: &str, default: f64) -> f64 {
    get(key).and_then(|v| v.as_f64()).unwrap_or(default)
}

pub fn get_str(key: &str, default: &str) -> String {
    get(key)
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_else(|| default.to_owned())
}

pub fn set(key: &str, value: Value) -> Result<(), String> {
    let mut root = read();
    let mut node = &mut root;
    let parts: Vec<&str> = key.split('.').collect();
    for part in &parts[..parts.len() - 1] {
        let object = node.as_object_mut().ok_or("invalid shell configuration")?;
        let child = object
            .entry(*part)
            .or_insert_with(|| Value::Object(Map::new()));
        if !child.is_object() {
            *child = Value::Object(Map::new());
        }
        node = child;
    }
    node.as_object_mut()
        .ok_or("invalid shell configuration")?
        .insert(parts[parts.len() - 1].to_owned(), value);
    let path = path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string(&root).map_err(|e| e.to_string())?;
    std::fs::write(path, format!("{text}\n")).map_err(|e| e.to_string())
}

/// Run a command and return trimmed stdout, or the error output on failure.
pub fn run(program: &str, args: &[&str]) -> Result<String, String> {
    let output = Command::new(program)
        .args(args)
        .output()
        .map_err(|e| format!("{program}: {e}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if output.status.success() {
        Ok(stdout)
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        Err(if stderr.is_empty() { stdout } else { stderr })
    }
}
