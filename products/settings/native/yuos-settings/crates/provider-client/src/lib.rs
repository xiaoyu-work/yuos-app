// SPDX-License-Identifier: MPL-2.0

use serde_json::{Value, json};
use std::sync::{
    Mutex, OnceLock,
    atomic::{AtomicU64, Ordering},
};

static FAILURE: OnceLock<Mutex<Option<String>>> = OnceLock::new();
static NEXT_REQ_ID: AtomicU64 = AtomicU64::new(1);

pub fn failure() -> Option<String> {
    FAILURE
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap()
        .clone()
}

pub fn refused(error: impl std::fmt::Display) -> String {
    let message = error.to_string();
    *FAILURE.get_or_init(|| Mutex::new(None)).lock().unwrap() = Some(message.clone());
    message
}

fn arguments(service: &str, action: &str, options: Vec<String>) -> Vec<String> {
    let mut args = vec![format!("__{service}"), action.into()];
    args.extend(options);
    args
}

fn confirmed(value: Value) -> Result<Value, String> {
    if value.get("post_state_error").is_some() {
        return Err(refused(
            "The OS admitted the change but could not confirm its final state. Refresh before retrying; no fallback or rollback was attempted.",
        ));
    }
    Ok(value)
}

#[cfg(unix)]
fn call_display_socket(action: &str, options: &[String]) -> Option<Result<Value, String>> {
    use std::io::{Read, Write};
    use std::os::unix::net::UnixStream;
    use std::path::Path;
    use std::time::Duration;

    let socket_path = Path::new("/run/yuos/yuosd.sock");
    if !socket_path.exists() {
        return None;
    }
    let mut params = serde_json::Map::new();
    if let Ok(session) = std::env::var("YUOS_SESSION") {
        if !session.is_empty() {
            params.insert("session".into(), json!(session));
        }
    }
    params.insert("action".into(), json!(action));

    let mut i = 0;
    while i < options.len() {
        if options[i] == "--confirm" {
            params.insert("confirm".into(), json!(true));
            i += 1;
            continue;
        }
        let flag = options[i].as_str();
        let Some(val) = options.get(i + 1) else {
            return Some(Err(format!("{flag} requires a value")));
        };
        match flag {
            "--output" => {
                params.insert("output".into(), json!(val));
            }
            "--from" => {
                params.insert("from".into(), json!(val));
            }
            "--mode" => {
                let (res, rate_part) = match val.split_once('@') {
                    Some((r, rate)) => (r, Some(rate)),
                    None => (val.as_str(), None),
                };
                if let Some((w_str, h_str)) = res.split_once('x') {
                    if let (Ok(w), Ok(h)) = (w_str.parse::<i64>(), h_str.parse::<i64>()) {
                        params.insert("width".into(), json!(w));
                        params.insert("height".into(), json!(h));
                    }
                }
                if let Some(r_str) = rate_part {
                    if let Ok(r) = r_str.trim_end_matches("Hz").parse::<f64>() {
                        params.insert("refresh".into(), json!(r));
                    }
                }
            }
            "--transform" => {
                params.insert("transform".into(), json!(val));
            }
            "--adaptive-sync" => {
                params.insert("adaptive_sync".into(), json!(val));
            }
            "--source" => {
                params.insert("source".into(), json!(val));
            }
            "--backlight" => {
                params.insert("backlight".into(), json!(val));
            }
            "--token" => {
                params.insert("token".into(), json!(val));
            }
            "--scale" => {
                let Ok(n) = val.parse::<f64>() else {
                    return Some(Err(format!("invalid --scale value: {val}")));
                };
                params.insert("scale".into(), json!(n));
            }
            "--refresh" => {
                let Ok(n) = val.parse::<f64>() else {
                    return Some(Err(format!("invalid --refresh value: {val}")));
                };
                params.insert("refresh".into(), json!(n));
            }
            "--width" => {
                let Ok(n) = val.parse::<i64>() else {
                    return Some(Err(format!("invalid --width value: {val}")));
                };
                params.insert("width".into(), json!(n));
            }
            "--height" => {
                let Ok(n) = val.parse::<i64>() else {
                    return Some(Err(format!("invalid --height value: {val}")));
                };
                params.insert("height".into(), json!(n));
            }
            "--x" => {
                let Ok(n) = val.parse::<i64>() else {
                    return Some(Err(format!("invalid --x value: {val}")));
                };
                params.insert("x".into(), json!(n));
            }
            "--y" => {
                let Ok(n) = val.parse::<i64>() else {
                    return Some(Err(format!("invalid --y value: {val}")));
                };
                params.insert("y".into(), json!(n));
            }
            "--percent" => {
                let Ok(n) = val.parse::<u64>() else {
                    return Some(Err(format!("invalid --percent value: {val}")));
                };
                params.insert("percent".into(), json!(n));
            }
            _ => {}
        }
        i += 2;
    }

    let req_id = format!(
        "settings-display-{}-{}",
        std::process::id(),
        NEXT_REQ_ID.fetch_add(1, Ordering::Relaxed)
    );
    let envelope = json!({
        "v": 2,
        "id": req_id,
        "command": "system.display.control",
        "params": Value::Object(params),
    });
    let body = serde_json::to_vec(&envelope).ok()?;
    let mut stream = UnixStream::connect(socket_path).ok()?;
    let timeout = Some(Duration::from_secs(15));
    let _ = stream.set_read_timeout(timeout);
    let _ = stream.set_write_timeout(timeout);

    let mut frame = Vec::with_capacity(10 + body.len());
    frame.extend_from_slice(b"CBK1");
    frame.push(0x01);
    frame.push(0x00);
    frame.extend_from_slice(&(body.len() as u32).to_be_bytes());
    frame.extend_from_slice(&body);
    if let Err(err) = stream.write_all(&frame).and_then(|()| stream.flush()) {
        return Some(Err(format!("write yuosd display request: {err}")));
    }

    let mut header = [0u8; 10];
    if let Err(err) = stream.read_exact(&mut header) {
        return Some(Err(format!("read yuosd display response header: {err}")));
    }
    if (&header[0..4] != b"CBK1" && &header[0..4] != b"YOS1") || header[4] != 0x02 {
        return Some(Err("invalid yuosd display response header".into()));
    }
    let len = u32::from_be_bytes([header[6], header[7], header[8], header[9]]) as usize;
    if len > 16 * 1024 * 1024 {
        return Some(Err("yuosd display response exceeds size limit".into()));
    }
    let mut resp_bytes = vec![0u8; len];
    if let Err(err) = stream.read_exact(&mut resp_bytes) {
        return Some(Err(format!("read yuosd display response body: {err}")));
    }
    let resp: Value = match serde_json::from_slice(&resp_bytes) {
        Ok(v) => v,
        Err(err) => return Some(Err(format!("decode yuosd display response: {err}"))),
    };
    if resp["ok"].as_bool() == Some(true) {
        Some(confirmed(resp.get("result").cloned().unwrap_or(Value::Null)))
    } else {
        let msg = resp["error"]["message"]
            .as_str()
            .or_else(|| resp["error"].as_str())
            .unwrap_or("display control request failed")
            .to_string();
        Some(Err(msg))
    }
}

#[cfg(not(unix))]
fn call_display_socket(_action: &str, _options: &[String]) -> Option<Result<Value, String>> {
    None
}

pub fn call(service: &str, action: &str, options: Vec<String>) -> Result<Value, String> {
    if service == "display" {
        if let Some(result) = call_display_socket(action, &options) {
            return result;
        }
    }
    confirmed(
        yuos_sdk::yu_call_json_with_binary(
            "/usr/local/bin/yu",
            "settings",
            service,
            arguments(service, action, options),
        )
        .map_err(refused)?,
    )
}

pub async fn call_stdin_async(
    service: &str,
    action: &str,
    options: Vec<String>,
    input: &[u8],
) -> Result<Value, String> {
    confirmed(
        yuos_sdk::yu_call_json_async_with_stdin_binary(
            "/usr/local/bin/yu",
            "settings",
            service,
            arguments(service, action, options),
            input,
        )
        .await
        .map_err(refused)?,
    )
}

pub async fn call_async(
    service: &str,
    action: &str,
    options: Vec<String>,
) -> Result<Value, String> {
    if service == "display" {
        if let Some(result) = call_display_socket(action, &options) {
            return result;
        }
    }
    confirmed(
        yuos_sdk::yu_call_json_async_with_binary(
            "/usr/local/bin/yu",
            "settings",
            service,
            arguments(service, action, options),
        )
        .await
        .map_err(refused)?,
    )
}

pub async fn call_json(service: &str, args: &[&str]) -> Result<Value, String> {
    let action = args.first().copied().unwrap_or_default();
    let options = args.iter().skip(1).map(|s| (*s).to_string()).collect();
    call_async(service, action, options).await
}
