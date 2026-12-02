// SPDX-License-Identifier: GPL-3.0-only
//
// Thin sync adapter over `yuos-sdk` for yuos-edit.
//
// Each function turns a `BridgeError` into a plain `io::Error` so call
// sites can keep their `match … { Ok / Err(io::Error) }` shape. A
// kernel "denied" decision surfaces as `io::ErrorKind::PermissionDenied`;
// only OS-owned consent can authorize a retry.
//
// AI helpers (`summarize` / `explain` / `rewrite`) live in the [`ai`]
// submodule. They are `async` and return `Result<_, String>` because
// the MCP server and any future UI surface want a flat
// human-presentable error, not an `io::Error`.

pub mod ai;

use std::io;
use std::path::Path;

use yuos_sdk::{ask_yu, desktop, filesystem};
use yuos_sdk::BridgeError;
use serde::Serialize;

#[allow(dead_code)]
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub enum FileSelection {
    Existing(String, u64),
    Create(String, u64),
}

fn map_err(err: BridgeError) -> io::Error {
    let kind = if err.is_denied() {
        io::ErrorKind::PermissionDenied
    } else {
        io::ErrorKind::Other
    };
    io::Error::new(kind, err.to_string())
}

fn path_str(path: &Path) -> io::Result<&str> {
    path.to_str().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "path is not valid UTF-8 (yuos-sdk requires UTF-8 paths)",
        )
    })
}

/// User-intent file read (reload tab from disk after an external change).
pub fn read_to_string(path: &Path) -> io::Result<String> {
    if yuos_sdk::gui::is_gui_launch()
        && std::env::var("YUOS_MCP_SERVER").as_deref() != Ok("1")
    {
        return std::fs::read_to_string(path);
    }
    let p = path_str(path)?;
    filesystem::read(p).map(|r| r.content).map_err(map_err)
}

/// User-intent file save.
pub fn write_text(path: &Path, contents: &str, selection: Option<&FileSelection>) -> io::Result<()> {
    if yuos_sdk::gui::is_gui_launch()
        && std::env::var("YUOS_MCP_SERVER").as_deref() != Ok("1")
    {
        let _selection = selection.ok_or_else(|| io::Error::new(
            io::ErrorKind::PermissionDenied, "this file needs a separate protected write selection",
        ))?;
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)?;
        }
        return std::fs::write(path, contents);
    }
    let p = path_str(path)?;
    filesystem::write(p, contents).map(|_| ()).map_err(map_err)
}

/// Open another editor through the fixed OS desktop target.
pub fn new_window() -> io::Result<()> {
    desktop::open_editor(None).map_err(map_err)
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
