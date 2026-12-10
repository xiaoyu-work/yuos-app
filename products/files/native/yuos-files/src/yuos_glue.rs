//! UI mutations share Files business logic and OS policy/snapshot services.

pub mod agent;
pub mod ai;
pub(crate) mod product;
pub mod tags;
pub mod workspace;

use std::io;
use std::path::Path;

use yuos_sdk::ask_yu;
use serde::Serialize;

pub fn write_bytes(path: &Path, content: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, content)
}

pub fn write_text(path: &Path, content: &str) -> io::Result<()> {
    write_bytes(path, content.as_bytes())
}

pub fn mkdir_all(path: &Path) -> io::Result<()> {
    std::fs::create_dir_all(path)
}

pub fn remove(path: &Path) -> io::Result<()> {
    let meta = std::fs::symlink_metadata(path)?;
    if meta.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    }
}

/// Open Files at the path's directory through its desktop entry.
pub fn reveal(path: &Path) -> Result<String, String> {
    let path = std::fs::canonicalize(path).map_err(|error| error.to_string())?;
    let directory = if path.is_dir() { path.as_path() } else { path.parent().unwrap_or(&path) };
    let uri = url::Url::from_file_path(directory).map_err(|_| "invalid local path")?;
    let output = std::process::Command::new("gtk4-launch")
        .args(["com.yuos.Files", uri.as_str()])
        .output()
        .map_err(|error| format!("gtk4-launch: {error}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    Ok(directory.to_string_lossy().into_owned())
}

#[derive(Serialize)]
struct FilesContext<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    cwd: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    selection: Option<&'a str>,
}

impl ask_yu::Context for FilesContext<'_> {
    const APP_ID: &'static str = "yuos-files";
}

pub fn ask_yu(cwd: Option<&str>, selection: Option<&str>) -> Result<(), ask_yu::LaunchError> {
    ask_yu::launch(&FilesContext { cwd, selection })
}
