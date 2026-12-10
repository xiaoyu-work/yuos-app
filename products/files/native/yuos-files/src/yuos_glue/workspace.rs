//! Native OS Workspace integration for Files.
//!
//! Uses `yuos_sdk::workspaces` both for direct context-menu Workspace
//! membership (`list_active`, `toggle_membership`, `create_and_share`) and
//! for the Ask Yu offer fallback (`offer`).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use yuos_sdk::{ask_yu, workspaces};

/// Maximum selected items supported by a single Workspace context-menu action.
pub const MAX_PATHS: usize = workspaces::MAX_OFFER_ITEMS;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WorkspaceMembership {
    All,
    Some,
    None,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorkspaceEntry {
    pub id: String,
    pub name: String,
    pub tags: Vec<workspaces::ResourceTag>,
}

impl WorkspaceEntry {
    pub fn membership(&self, paths: &[PathBuf]) -> WorkspaceMembership {
        if paths.is_empty() {
            return WorkspaceMembership::None;
        }
        let mut hits = 0usize;
        for path in paths {
            let norm = normalize_path(path);
            if self.tags.iter().any(|t| t.covers(&norm)) {
                hits += 1;
            }
        }
        if hits == 0 {
            WorkspaceMembership::None
        } else if hits == paths.len() {
            WorkspaceMembership::All
        } else {
            WorkspaceMembership::Some
        }
    }
}

fn normalize_path(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

pub fn offer(paths: &[String]) -> Result<(), ask_yu::LaunchError> {
    workspaces::offer("yuos-files", paths, &[])
}

pub fn list_active() -> Result<Vec<WorkspaceEntry>, String> {
    let active: Vec<workspaces::Workspace> = workspaces::list_workspaces()
        .map_err(|e| e.to_string())?
        .into_iter()
        .filter(|ws| ws.state == workspaces::WorkspaceState::Active)
        .collect();
    if active.is_empty() {
        return Ok(Vec::new());
    }
    let views: Vec<Option<WorkspaceEntry>> = std::thread::scope(|scope| {
        let handles: Vec<_> = active
            .iter()
            .map(|ws| {
                scope.spawn(move || {
                    workspaces::get(&ws.id).ok().map(|view| WorkspaceEntry {
                        id: view.workspace.id,
                        name: view.workspace.name,
                        tags: view.tags,
                    })
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().ok().flatten())
            .collect()
    });
    Ok(views.into_iter().flatten().collect())
}

pub fn toggle_membership(
    workspace_id: &str,
    paths: &[PathBuf],
) -> Result<Vec<WorkspaceEntry>, String> {
    if paths.is_empty() {
        return list_active();
    }
    let view = workspaces::get(workspace_id).map_err(|e| e.to_string())?;
    let norm_paths: Vec<PathBuf> = paths.iter().map(|p| normalize_path(p)).collect();
    let all_direct = norm_paths.iter().all(|p| {
        let p_str = p.to_string_lossy();
        view.tags.iter().any(|t| t.path == p_str.as_ref())
    });

    if all_direct {
        for p in &norm_paths {
            let p_str = p.to_string_lossy();
            let _ = workspaces::unshare_path(workspace_id, &p_str);
        }
    } else {
        for p in &norm_paths {
            let p_str = p.to_string_lossy();
            if !view.tags.iter().any(|t| t.path == p_str.as_ref()) {
                workspaces::share_path(workspace_id, &p_str).map_err(|e| e.to_string())?;
            }
        }
    }
    list_active()
}

pub fn create_and_share(
    name: &str,
    paths: &[PathBuf],
) -> Result<Vec<WorkspaceEntry>, String> {
    let clean = name.trim();
    if clean.is_empty() {
        return Err("Workspace name cannot be empty".into());
    }
    let created = workspaces::create(clean, "", "").map_err(|e| e.to_string())?;
    for p in paths {
        let norm = normalize_path(p);
        let p_str = norm.to_string_lossy();
        let _ = workspaces::share_path(&created.workspace.id, &p_str);
    }
    list_active()
}

pub fn open_app(paths: &[PathBuf]) -> Result<(), String> {
    let args: Vec<String> = paths
        .iter()
        .map(|p| normalize_path(p).to_string_lossy().into_owned())
        .collect();
    let direct = Command::new("yuos-workspace")
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    if direct.is_ok() {
        return Ok(());
    }
    Command::new("/usr/local/bin/yu")
        .args(["app", "workspace", "--gui"])
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("launch Workspace app: {e}"))
}

#[cfg(test)]
mod tests {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/test/unit/yuos_glue/workspace.rs"));
}
