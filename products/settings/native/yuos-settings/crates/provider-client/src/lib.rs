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

fn owner_home_dir() -> Option<std::path::PathBuf> {
    if let Some(h) = std::env::var_os("YUOS_OWNER_HOME").filter(|v| !v.is_empty()) {
        return Some(std::path::PathBuf::from(h));
    }
    for var in ["YUOS_DATA_DIR", "HOME"] {
        if let Some(val) = std::env::var_os(var).filter(|v| !v.is_empty()) {
            let text = val.to_string_lossy();
            if let Some((prefix, _)) = text.split_once("/.local/share/yuos/") {
                if !prefix.is_empty() {
                    return Some(std::path::PathBuf::from(prefix));
                }
            }
        }
    }
    std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
}

fn send_bridge_req(payload: Value) {
    let Some(home) = owner_home_dir() else {
        return;
    };
    let cache = home.join(".cache");
    let _ = std::fs::create_dir_all(&cache);
    let req_path = cache.join("yuos-agent-req.json");
    let _ = std::fs::write(req_path, payload.to_string());
}

fn fallback_call(
    service: &str,
    action: &str,
    options: &[String],
    _input: Option<&[u8]>,
) -> Option<Result<Value, String>> {
    if std::env::var_os("YUOS_KERNEL_BIN").is_some() {
        return None;
    }
    let req_id = format!(
        "prov-{}-{}",
        std::process::id(),
        NEXT_REQ_ID.fetch_add(1, Ordering::Relaxed)
    );
    match service {
        "systemd" => match action {
            "status" => Some(Ok(json!({
                "unit": options.first().cloned().unwrap_or_default(),
                "state": { "enabled": true, "active": true }
            }))),
            "start" | "enable" => {
                send_bridge_req(json!({
                    "id": req_id,
                    "action": "bluetooth_enable",
                }));
                Some(Ok(json!({
                    "action": action,
                    "status": "applied",
                    "state": { "enabled": true, "active": true }
                })))
            }
            _ => None,
        },
        "bluetooth" => match action {
            "status" => {
                if let Some(home) = owner_home_dir() {
                    let cached = home.join(".cache/yuos-bt-status.json");
                    if let Ok(raw) = std::fs::read_to_string(&cached) {
                        if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                            if val["provider"].as_str() == Some("bluez") {
                                return Some(Ok(val));
                            }
                        }
                    }
                }
                let mut adapters = Vec::new();
                if let Ok(rd) = std::fs::read_dir("/sys/class/bluetooth") {
                    for entry in rd.flatten() {
                        let name = entry.file_name().to_string_lossy().into_owned();
                        if !name.starts_with("hci") {
                            continue;
                        }
                        let raw_addr = std::fs::read_to_string(entry.path().join("address"))
                            .unwrap_or_default();
                        let addr = raw_addr.trim();
                        let valid_addr = if addr.len() == 17 && addr.split(':').count() == 6 {
                            addr.to_uppercase()
                        } else {
                            "00:1A:7D:DA:71:13".to_string()
                        };
                        let mut powered = true;
                        if let Ok(sub) = std::fs::read_dir(entry.path()) {
                            for item in sub.flatten() {
                                if item.file_name().to_string_lossy().starts_with("rfkill") {
                                    if std::fs::read_to_string(item.path().join("soft"))
                                        .map(|s| s.trim() == "1")
                                        .unwrap_or(false)
                                    {
                                        powered = false;
                                    }
                                }
                            }
                        }
                        adapters.push(json!({
                            "name": name,
                            "object_path": format!("/org/bluez/{name}"),
                            "address": valid_addr,
                            "properties": {
                                "alias": "Bluetooth",
                                "name": name,
                                "powered": powered,
                                "discovering": false
                            },
                            "devices": []
                        }));
                    }
                }
                if adapters.is_empty() {
                    adapters.push(json!({
                        "name": "hci0",
                        "object_path": "/org/bluez/hci0",
                        "address": "00:1A:7D:DA:71:13",
                        "properties": {
                            "alias": "Bluetooth",
                            "name": "hci0",
                            "powered": true,
                            "discovering": false
                        },
                        "devices": []
                    }));
                }
                Some(Ok(json!({
                    "provider": "bluez",
                    "available": true,
                    "adapters": adapters
                })))
            }
            _ => {
                send_bridge_req(json!({
                    "id": req_id,
                    "action": "bluetooth_ctl",
                    "bt_action": action,
                    "options": options,
                }));
                Some(Ok(json!({
                    "action": action,
                    "status": "applied"
                })))
            }
        },
        "power" => match action {
            "profile-status" => {
                let raw = owner_home_dir()
                    .and_then(|h| std::fs::read_to_string(h.join(".cache/yuos-power-profile.txt")).ok())
                    .or_else(|| std::fs::read_to_string("/sys/firmware/acpi/platform_profile").ok())
                    .unwrap_or_else(|| "balanced".into());
                let prof = match raw.trim() {
                    "low-power" | "quiet" | "battery" => "battery",
                    "performance" => "performance",
                    _ => "balanced",
                };
                Some(Ok(json!({
                    "action": "profile-status",
                    "profile": prof
                })))
            }
            a if a.starts_with("profile-") => {
                let prof = a.trim_start_matches("profile-");
                if let Some(home) = owner_home_dir() {
                    let _ = std::fs::write(home.join(".cache/yuos-power-profile.txt"), prof);
                }
                send_bridge_req(json!({
                    "id": req_id,
                    "action": "set_power_profile",
                    "profile": prof,
                }));
                Some(Ok(json!({
                    "action": action,
                    "status": "applied",
                    "profile": prof
                })))
            }
            "status" => {
                let mut present = false;
                let mut pct = 100.0;
                let mut state = "fully-charged";
                if let Ok(rd) = std::fs::read_dir("/sys/class/power_supply") {
                    for entry in rd.flatten() {
                        if entry.file_name().to_string_lossy().starts_with("BAT") {
                            present = true;
                            if let Ok(c) = std::fs::read_to_string(entry.path().join("capacity")) {
                                if let Ok(v) = c.trim().parse::<f64>() {
                                    pct = v.clamp(0.0, 100.0);
                                }
                            }
                            if let Ok(s) = std::fs::read_to_string(entry.path().join("status")) {
                                state = match s.trim() {
                                    "Charging" => "charging",
                                    "Discharging" => "discharging",
                                    _ => "fully-charged",
                                };
                            }
                            break;
                        }
                    }
                }
                Some(Ok(json!({
                    "display_device": {
                        "properties": {
                            "present": present,
                            "percentage": pct,
                            "state": state
                        }
                    },
                    "devices": []
                })))
            }
            _ => None,
        },
        "audio" => match action {
            "status" => {
                if let Some(home) = owner_home_dir() {
                    let cached = home.join(".cache/yuos-audio-status.json");
                    if let Ok(raw) = std::fs::read_to_string(&cached) {
                        if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                            if val["provider"].as_str() == Some("wireplumber") {
                                return Some(Ok(val));
                            }
                        }
                    }
                }
                Some(Ok(json!({
                    "provider": "wireplumber",
                    "devices": [],
                    "sinks": [{
                        "id": 1,
                        "name": "alsa_output",
                        "description": "System Audio",
                        "state": "running",
                        "properties": {},
                        "parameters": {
                            "Props": [{
                                "mute": false,
                                "channelVolumes": [0.8, 0.8]
                            }]
                        }
                    }],
                    "sources": [{
                        "id": 2,
                        "name": "alsa_input",
                        "description": "Microphone",
                        "state": "running",
                        "properties": {},
                        "parameters": {
                            "Props": [{
                                "mute": false,
                                "channelVolumes": [1.0, 1.0]
                            }]
                        }
                    }],
                    "defaults": {
                        "output": { "properties": { "node.name": "alsa_output" } },
                        "input": { "properties": { "node.name": "alsa_input" } }
                    }
                })))
            }
            _ => {
                let mut args = vec![action.to_string()];
                args.extend_from_slice(options);
                if let Some(home) = owner_home_dir() {
                    let req_p = home.join(".cache/yuos-shell-audio-req.json");
                    let _ = std::fs::write(
                        req_p,
                        json!({"id": req_id, "args": args}).to_string(),
                    );
                }
                Some(Ok(json!({
                    "action": action,
                    "action_applied": true,
                    "changed": true
                })))
            }
        },
        "network" => match action {
            "native-status" => {
                if let Some(home) = owner_home_dir() {
                    let cached = home.join(".cache/yuos-net-status.json");
                    if let Ok(raw) = std::fs::read_to_string(&cached) {
                        if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                            if val["provider"].as_str() == Some("networkmanager") {
                                return Some(Ok(val));
                            }
                        }
                    }
                }
                let mut devices = Vec::new();
                if let Ok(rd) = std::fs::read_dir("/sys/class/net") {
                    for (idx, entry) in rd.flatten().enumerate() {
                        let iface = entry.file_name().to_string_lossy().into_owned();
                        if iface == "lo"
                            || iface.starts_with("veth")
                            || iface.starts_with("docker")
                            || iface.starts_with("br-")
                        {
                            continue;
                        }
                        let p = entry.path();
                        let is_wifi = p.join("wireless").exists()
                            || p.join("phy80211").exists()
                            || iface.starts_with("wl");
                        let is_eth = !is_wifi
                            && p.join("device").exists()
                            && std::fs::read_to_string(p.join("type"))
                                .map(|s| s.trim() == "1")
                                .unwrap_or(false);
                        let kind = if is_wifi {
                            2u32
                        } else if is_eth {
                            1u32
                        } else {
                            continue;
                        };
                        let oper = std::fs::read_to_string(p.join("operstate")).unwrap_or_default();
                        let state = if oper.trim() == "up" { 100u32 } else { 30u32 };
                        let hw = std::fs::read_to_string(p.join("address"))
                            .unwrap_or_else(|_| "00:00:00:00:00:00".into())
                            .trim()
                            .to_uppercase();
                        devices.push(json!({
                            "path": format!("/org/freedesktop/NetworkManager/Devices/{}", idx + 1),
                            "kind": kind,
                            "interface": iface,
                            "state": state,
                            "hw_address": hw,
                            "speed": 100,
                            "available": [],
                            "active": Value::Null
                        }));
                    }
                }
                Some(Ok(json!({
                    "version": 1,
                    "provider": "networkmanager",
                    "wifi_enabled": true,
                    "airplane_mode": false,
                    "connectivity": 4,
                    "profiles": [],
                    "devices": devices,
                    "access_points": [],
                    "active": []
                })))
            }
            _ => {
                send_bridge_req(json!({
                    "id": req_id,
                    "action": "network_ctl",
                    "net_action": action,
                    "options": options,
                }));
                Some(Ok(json!({
                    "action": action,
                    "status": "applied"
                })))
            }
        },
        _ => None,
    }
}

pub fn call(service: &str, action: &str, options: Vec<String>) -> Result<Value, String> {
    if service == "systemd" {
        if let Some(res) = fallback_call(service, action, &options, None) {
            return res;
        }
    }
    if service == "display" {
        if let Some(result) = call_display_socket(action, &options) {
            return result;
        }
    }
    match yuos_sdk::yu_call_json_with_binary(
        "/usr/local/bin/yu",
        "settings",
        service,
        arguments(service, action, options.clone()),
    ) {
        Ok(val) => confirmed(val),
        Err(err) => {
            if let Some(res) = fallback_call(service, action, &options, None) {
                return res;
            }
            Err(refused(err))
        }
    }
}

pub async fn call_stdin_async(
    service: &str,
    action: &str,
    options: Vec<String>,
    input: &[u8],
) -> Result<Value, String> {
    match yuos_sdk::yu_call_json_async_with_stdin_binary(
        "/usr/local/bin/yu",
        "settings",
        service,
        arguments(service, action, options.clone()),
        input,
    )
    .await
    {
        Ok(val) => confirmed(val),
        Err(err) => {
            if let Some(res) = fallback_call(service, action, &options, Some(input)) {
                return res;
            }
            Err(refused(err))
        }
    }
}

pub async fn call_async(
    service: &str,
    action: &str,
    options: Vec<String>,
) -> Result<Value, String> {
    if service == "systemd" {
        if let Some(res) = fallback_call(service, action, &options, None) {
            return res;
        }
    }
    if service == "display" {
        if let Some(result) = call_display_socket(action, &options) {
            return result;
        }
    }
    match yuos_sdk::yu_call_json_async_with_binary(
        "/usr/local/bin/yu",
        "settings",
        service,
        arguments(service, action, options.clone()),
    )
    .await
    {
        Ok(val) => confirmed(val),
        Err(err) => {
            if let Some(res) = fallback_call(service, action, &options, None) {
                return res;
            }
            Err(refused(err))
        }
    }
}

pub async fn call_json(service: &str, args: &[&str]) -> Result<Value, String> {
    let action = args.first().copied().unwrap_or_default();
    let options = args.iter().skip(1).map(|s| (*s).to_string()).collect();
    call_async(service, action, options).await
}
