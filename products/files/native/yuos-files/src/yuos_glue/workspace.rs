//! Offer files and folders to the Workspace center.
//!
//! Uses the unified `yuos_sdk::workspaces` hand-off so Files needs no Workspace
//! authority; the owner picks a Workspace and confirms each path there.

use yuos_sdk::{ask_yu, workspaces};

/// The Agent UI refuses larger offers, so the menu item is hidden above this.
pub const MAX_PATHS: usize = workspaces::MAX_OFFER_ITEMS;

pub fn offer(paths: &[String]) -> Result<(), ask_yu::LaunchError> {
    workspaces::offer("yuos-files", paths, &[])
}

#[cfg(test)]
mod tests {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/test/unit/yuos_glue/workspace.rs"));
}
