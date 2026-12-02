// SPDX-License-Identifier: GPL-3.0-only
//
// Thin adapter for yuos-edit: files are read and written directly and other
// editor windows are opened through the desktop entry.
//
// AI helpers (`summarize` / `explain` / `rewrite`) live in the [`ai`]
// submodule. They are `async` and return `Result<_, String>` because
// the MCP server and any future UI surface want a flat
// human-presentable error, not an `io::Error`.

pub mod ai;

use std::io;
use std::path::{Path, PathBuf};

use yuos_sdk::ask_yu;
use serde::Serialize;

#[allow(dead_code)]
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub enum FileSelection {
    Existing(String, u64),
    Create(String, u64),
}

/// Agent (MCP) file access: Yu OS App permission check, then the file itself.
pub fn authorize(verb: &str, path: &str) -> Result<PathBuf, String> {
    let path = std::path::absolute(path).map_err(|e| e.to_string())?;
    yuos_sdk::policy::require(verb, yuos_sdk::policy::Scope::path(path.to_string_lossy()))
        .map_err(|e| e.to_string())?;
    Ok(path)
}

/// User-intent file read (reload tab from disk after an external change).
pub fn read_to_string(path: &Path) -> io::Result<String> {
    std::fs::read_to_string(path)
}

/// User-intent file save.
pub fn write_text(path: &Path, contents: &str, selection: Option<&FileSelection>) -> io::Result<()> {
    let _selection = selection.ok_or_else(|| io::Error::new(
        io::ErrorKind::PermissionDenied, "this file needs a separate protected write selection",
    ))?;
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, contents)
}

/// Open the Editor through its desktop entry, optionally with one file.
pub fn open_editor(path: Option<&Path>) -> io::Result<()> {
    let mut command = std::process::Command::new("gtk4-launch");
    command.arg("com.yuos.Edit");
    if let Some(path) = path {
        command.arg(path);
    }
    let output = command.output()?;
    if !output.status.success() {
        return Err(io::Error::other(String::from_utf8_lossy(&output.stderr).trim().to_string()));
    }
    Ok(())
}

/// Open another editor window.
pub fn new_window() -> io::Result<()> {
    open_editor(None)
}
#[derive(Serialize)]
struct EditContext<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    file: Option<&'a str>,
}

impl ask_yu::Context for EditContext<'_> {
    const APP_ID: &'static str = "yuos-edit";
}

/// Open Ask Yu OS with the optional active document path.
pub fn ask_yu_overlay(file: Option<&Path>) -> Result<(), ask_yu::LaunchError> {
    let file = file.and_then(Path::to_str);
    ask_yu::launch(&EditContext { file })
}
