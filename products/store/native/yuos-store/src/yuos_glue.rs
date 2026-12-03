//! Human Store UI adapters.

use std::{io, path::Path};
use yuos_sdk::BridgeError;

pub fn user_message(err: &BridgeError) -> String {
    if err.is_denied() {
        format!("This action requires permission ({err}). Ask the Agent to explain the request.")
    } else {
        err.to_string()
    }
}

pub(crate) fn human_ui() -> Result<(), BridgeError> {
    if std::env::var("YUOS_MCP_SERVER").as_deref() == Ok("1") {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "human UI access is unavailable in MCP").into());
    }
    Ok(())
}

pub(crate) fn read_path(path: &Path) -> Result<std::path::PathBuf, BridgeError> {
    human_ui()?;
    Ok(std::path::absolute(path)?)
}

pub fn read_bytes(path: &Path) -> Result<Vec<u8>, BridgeError> {
    Ok(std::fs::read(read_path(path)?)?)
}
