//! Offer files and folders to the Workspace center.
//!
//! The hand-off only asks the OS-owned Agent UI to pre-fill its sharing form.
//! Files holds no Workspace authority; the owner picks a Workspace and confirms
//! each path there.

use serde::Serialize;
use yuos_sdk::ask_yu;

/// The Agent UI refuses larger offers, so the menu item is hidden above this.
pub const MAX_PATHS: usize = 16;

#[derive(Serialize)]
struct ShareContext<'a> {
    intent: &'static str,
    paths: &'a [String],
}

impl ask_yu::Context for ShareContext<'_> {
    const APP_ID: &'static str = "yuos-files";
}

pub fn offer(paths: &[String]) -> Result<(), ask_yu::LaunchError> {
    ask_yu::launch(&ShareContext {
        intent: "workspace_share",
        paths,
    })
}

#[cfg(test)]
mod tests {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/test/unit/yuos_glue/workspace.rs"));
}
