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
) -> Result<(Vec<WorkspaceEntry>, String), String> {
    if paths.is_empty() {
        return Ok((list_active()?, String::new()));
    }
    let view = workspaces::get(workspace_id).map_err(|e| e.to_string())?;
    let ws_name = view.workspace.name.clone();
    let norm_paths: Vec<PathBuf> = paths.iter().map(|p| normalize_path(p)).collect();
    let all_direct = norm_paths.iter().all(|p| {
        let p_str = p.to_string_lossy();
        view.tags.iter().any(|t| t.path == p_str.as_ref())
    });

    let notice = if all_direct {
        for p in &norm_paths {
            let p_str = p.to_string_lossy();
            if let Some(tag) = view.tags.iter().find(|t| t.path == p_str.as_ref()) {
                workspaces::unshare_path(workspace_id, &tag.id).map_err(|e| e.to_string())?;
            }
        }
        format!("Removed from Workspace \"{ws_name}\"")
    } else {
        for p in &norm_paths {
            let p_str = p.to_string_lossy();
            if !view.tags.iter().any(|t| t.path == p_str.as_ref()) {
                workspaces::share_path(workspace_id, &p_str).map_err(|e| e.to_string())?;
            }
        }
        format!("Added to Workspace \"{ws_name}\"")
    };
    Ok((list_active()?, notice))
}

pub fn create_and_share(
    name: &str,
    paths: &[PathBuf],
) -> Result<(Vec<WorkspaceEntry>, String), String> {
    let clean = name.trim();
    if clean.is_empty() {
        return Err("Workspace name cannot be empty".into());
    }
    let existing = workspaces::list_workspaces()
        .unwrap_or_default()
        .into_iter()
        .find(|ws| {
            ws.state == workspaces::WorkspaceState::Active && ws.name.eq_ignore_ascii_case(clean)
        });
    let view = match existing {
        Some(ws) => workspaces::get(&ws.id).map_err(|e| e.to_string())?,
        None => workspaces::create(clean, "", "").map_err(|e| e.to_string())?,
    };
    let ws_id = view.workspace.id.clone();
    let ws_name = view.workspace.name.clone();
    for p in paths {
        let norm = normalize_path(p);
        let p_str = norm.to_string_lossy();
        if !view.tags.iter().any(|t| t.path == p_str.as_ref()) {
            workspaces::share_path(&ws_id, &p_str).map_err(|e| e.to_string())?;
        }
    }
    Ok((list_active()?, format!("Added to Workspace \"{ws_name}\"")))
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
