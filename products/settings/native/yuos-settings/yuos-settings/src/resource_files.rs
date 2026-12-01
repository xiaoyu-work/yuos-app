// SPDX-License-Identifier: GPL-3.0-only
//! Exact file authority remains in the OS, independently of chooser metadata.

use serde::Deserialize;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_FS_REQ_ID: AtomicU64 = AtomicU64::new(1);

#[cfg(unix)]
fn call_filesystem_socket(action: &str, request: &Value) -> Option<Result<Value, String>> {
    use std::io::{Read, Write};
    use std::os::unix::net::UnixStream;
    use std::time::Duration;

    if std::env::var_os("YUOS_KERNEL_BIN").is_some() {
        return None;
    }
    let session = std::env::var("YUOS_SESSION").ok().filter(|s| !s.is_empty())?;
    let socket_path = std::env::var_os("YUOS_BROKER_SOCKET")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/run/yuos/yuosd.sock"));
    if !socket_path.exists() {
        return None;
    }
    let command = match action {
        "read" => "system.filesystem.read",
        "write" => "system.filesystem.write",
        _ => return None,
    };
    let req_id = format!(
        "fs-{}-{}",
        std::process::id(),
        NEXT_FS_REQ_ID.fetch_add(1, Ordering::Relaxed)
    );
    let envelope = json!({
        "v": 2,
        "id": req_id,
        "command": command,
        "params": {
            "session": session,
            "request": request,
        },
    });
    let body = serde_json::to_vec(&envelope).ok()?;
    let mut stream = UnixStream::connect(&socket_path).ok()?;
    let timeout = Some(Duration::from_secs(10));
    let _ = stream.set_read_timeout(timeout);
    let _ = stream.set_write_timeout(timeout);

    let mut frame = Vec::with_capacity(10 + body.len());
    frame.extend_from_slice(b"CBK1");
    frame.push(0x01);
    frame.push(0x00);
    frame.extend_from_slice(&(body.len() as u32).to_be_bytes());
    frame.extend_from_slice(&body);
    stream.write_all(&frame).and_then(|()| stream.flush()).ok()?;

    let mut header = [0u8; 10];
    stream.read_exact(&mut header).ok()?;
    if (&header[0..4] != b"CBK1" && &header[0..4] != b"YOS1") || header[4] != 0x02 {
        return None;
    }
    let len = u32::from_be_bytes([header[6], header[7], header[8], header[9]]) as usize;
    if len > 16 * 1024 * 1024 {
        return None;
    }
    let mut resp_bytes = vec![0u8; len];
    stream.read_exact(&mut resp_bytes).ok()?;
    let resp: Value = serde_json::from_slice(&resp_bytes).ok()?;
    if resp["ok"].as_bool() == Some(true) {
        Some(Ok(resp.get("result").cloned().unwrap_or(Value::Null)))
    } else {
        let msg = resp["error"]["message"]
            .as_str()
            .or_else(|| resp["error"].as_str())
            .unwrap_or("filesystem request failed")
            .to_string();
        Some(Err(msg))
    }
}

#[cfg(not(unix))]
fn call_filesystem_socket(_action: &str, _request: &Value) -> Option<Result<Value, String>> {
    None
}

async fn call(action: &str, request: Value) -> Result<Value, String> {
    if let Some(res) = call_filesystem_socket(action, &request) {
        return res;
    }
    let input = serde_json::to_vec(&request).map_err(|error| error.to_string())?;
    yuos_sdk::yu_call_json_async_with_stdin_binary(
        "/usr/local/bin/yu",
        "filesystem",
        action,
        ["__filesystem", action, "--request-stdin"],
        &input,
    )
    .await
    .map_err(|error| error.to_string())
}

fn path(path: &Path) -> Result<&str, String> {
    path.to_str()
        .filter(|value| path.is_absolute() && !value.contains('\0'))
        .ok_or_else(|| "resource path must be absolute UTF-8".to_string())
}

pub async fn read_text(source: &Path) -> Result<String, String> {
    if std::env::var_os("YUOS_HOST_DIRECT").is_some()
        && std::env::var_os("YUOS_KERNEL_BIN").is_none()
    {
        return std::fs::read_to_string(source).map_err(|error| error.to_string());
    }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Read {
        path: String,
        content: String,
    }
    let source = path(source)?;
    let value = call("read", json!({"action":"read","path":source})).await?;
    let result: Read = serde_json::from_value(value).map_err(|error| error.to_string())?;
    if result.path != source {
        return Err("OS file read returned a different resource".to_string());
    }
    Ok(result.content)
}

pub async fn write_text(target: &Path, content: &str) -> Result<(), String> {
    if std::env::var_os("YUOS_HOST_DIRECT").is_some()
        && std::env::var_os("YUOS_KERNEL_BIN").is_none()
    {
        if let Some(parent) = target.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        return std::fs::write(target, content).map_err(|error| error.to_string());
    }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Written {
        path: String,
        bytes: u64,
    }
    let target = path(target)?;
    let value = call(
        "write",
        json!({"action":"write","path":target,"content":content}),
    )
    .await?;
    let result: Written = serde_json::from_value(value).map_err(|error| error.to_string())?;
    if result.path != target || usize::try_from(result.bytes).ok() != Some(content.len()) {
        return Err("OS file write did not confirm the requested resource and bytes".to_string());
    }
    Ok(())
}
