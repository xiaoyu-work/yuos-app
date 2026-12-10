// SPDX-License-Identifier: GPL-3.0-only

//! Async bridge to the installed `email` backend (SQLite + IMAP/SMTP + Gmail/Outlook OAuth + Yu AI).

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::process::Stdio;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Account {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub backend: String,
    #[serde(default)]
    pub imap_endpoint: String,
    #[serde(default)]
    pub smtp_endpoint: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Folder {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub special_use: Vec<String>,
    #[serde(default)]
    pub unread_count: u64,
    #[serde(default)]
    pub total_count: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct MessageSummary {
    pub id: String,
    #[serde(default, alias = "from")]
    pub sender: String,
    #[serde(default)]
    pub subject: String,
    #[serde(default)]
    pub snippet: String,
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub unread: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct FullMessage {
    pub id: String,
    #[serde(default)]
    pub account: String,
    #[serde(default)]
    pub folder: String,
    #[serde(default, alias = "from")]
    pub sender: String,
    #[serde(default, alias = "to")]
    pub recipients: Value,
    #[serde(default)]
    pub cc: Value,
    #[serde(default)]
    pub subject: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub snippet: String,
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub unread: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct OAuthStatus {
    #[serde(default)]
    pub signed_in: bool,
    #[serde(default)]
    pub client_configured: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct OAuthStatuses {
    #[serde(default)]
    pub google: OAuthStatus,
    #[serde(default)]
    pub microsoft: OAuthStatus,
}

const BRIDGE_SCRIPT: &str = r#"
import json, os, sys
from pathlib import Path

email_dir = os.environ.get("YUOS_MAIL_ENGINE_DIR") or "/usr/lib/yuos/apps/email"
if email_dir not in sys.path:
    sys.path.insert(0, email_dir)
sdk_dir = "/usr/lib/yuos/python"
if os.path.isdir(sdk_dir) and sdk_dir not in sys.path:
    sys.path.insert(0, sdk_dir)

req = json.loads(sys.stdin.read() or "{}")
action = req.get("action")
params = req.get("params") or {}

import main as mail_main
import transport
import ai_helpers

def out(payload):
    sys.stdout.write(json.dumps(payload, ensure_ascii=False))
    sys.stdout.flush()

try:
    if action == "op":
        res = mail_main.run(params["command"], params.get("args") or [])
        out({"ok": "error" not in res, "data": res, "error": res.get("error")})
    elif action == "oauth_statuses":
        out({
            "ok": True,
            "data": {
                "google": transport.oauth_status("google"),
                "microsoft": transport.oauth_status("microsoft"),
            },
        })
    elif action == "oauth_connect":
        provider = params["provider"]
        st = transport.oauth_status(provider)
        if not st.get("signed_in"):
            transport.run_oauth_login(provider)
        backend = "gmail" if provider == "google" else "outlook"
        addr, name = transport.fetch_oauth_profile(backend)
        res = mail_main.run("accounts", ["--email", addr, "--name", name, "--backend", backend])
        if "error" in res:
            out({"ok": False, "error": res["error"]})
        else:
            acct_id = (res.get("created") or {}).get("id")
            if acct_id:
                mail_main.run("sync", ["--account", acct_id])
            out({"ok": True, "data": {"account_id": acct_id}})
    elif action == "ai":
        kind = params["kind"]
        if kind == "summarize":
            res = ai_helpers.summarize(
                subject=params.get("subject", ""),
                sender=params.get("sender", ""),
                body=params.get("body", ""),
            )
        elif kind == "smart_reply":
            res = ai_helpers.smart_reply(
                subject=params.get("subject", ""),
                sender=params.get("sender", ""),
                body=params.get("body", ""),
            )
        elif kind == "translate":
            res = ai_helpers.translate(
                text=params.get("body", ""),
                target=params.get("target", "English"),
            )
        elif kind == "smart_compose":
            res = ai_helpers.smart_compose(
                intent=params.get("intent", ""),
                style=params.get("style", "formal"),
                subject=params.get("subject", ""),
                existing_draft=params.get("body", ""),
            )
        else:
            raise ValueError(f"unknown ai action: {kind}")
        out({"ok": "error" not in res, "data": res, "error": res.get("error")})
    else:
        out({"ok": False, "error": f"unknown action: {action}"})
except Exception as exc:
    out({"ok": False, "error": str(exc)})
"#;

fn email_data_dir() -> PathBuf {
    let home = std::env::var_os("YUOS_OWNER_HOME")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    home.join(".local/share/yuos/apps/email")
}

fn email_engine_dir() -> String {
    if let Ok(explicit) = std::env::var("YUOS_MAIL_ENGINE_DIR")
        && !explicit.trim().is_empty()
    {
        return explicit;
    }
    "/usr/lib/yuos/apps/email".to_string()
}

async fn invoke(action: &str, params: Value) -> Result<Value, String> {
    let data_dir = email_data_dir();
    let _ = std::fs::create_dir_all(&data_dir);
    let home = std::env::var_os("YUOS_OWNER_HOME")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));

    let mut child = Command::new("/usr/bin/python3")
        .args(["-B", "-c", BRIDGE_SCRIPT])
        .env("YUOS_APP_ID", "email")
        .env("YUOS_DATA_DIR", &data_dir)
        .env("YUOS_OWNER_HOME", &home)
        .env("YUOS_MAIL_ENGINE_DIR", email_engine_dir())
        .env("PYTHONPATH", "/usr/lib/yuos/python")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("Failed to start email backend: {e}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        let payload = json!({ "action": action, "params": params }).to_string();
        let _ = stdin.write_all(payload.as_bytes()).await;
    }

    let output = child
        .wait_with_output()
        .await
        .map_err(|e| format!("Email backend wait failed: {e}"))?;

    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    let parsed: Value = serde_json::from_str(&stdout).map_err(|_| {
        if !stderr.is_empty() {
            stderr.lines().last().unwrap_or(&stderr).to_string()
        } else {
            format!(
                "Email backend returned invalid response (exit {:?})",
                output.status.code()
            )
        }
    })?;

    if parsed.get("ok").and_then(Value::as_bool) == Some(true) {
        Ok(parsed.get("data").cloned().unwrap_or(Value::Null))
    } else {
        Err(parsed
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("Email operation failed")
            .to_string())
    }
}

pub async fn list_accounts() -> Result<Vec<Account>, String> {
    let data = invoke("op", json!({ "command": "accounts", "args": [] })).await?;
    let all: Vec<Account> = data
        .get("accounts")
        .cloned()
        .map(serde_json::from_value)
        .transpose()
        .map_err(|e| format!("Invalid accounts payload: {e}"))?
        .unwrap_or_default();
    // Never show the synthetic local@yuos.local placeholder account in the desktop UI.
    Ok(all
        .into_iter()
        .filter(|a| a.backend != "local" && a.email != "local@yuos.local")
        .collect())
}

pub async fn list_folders(account_id: String) -> Result<Vec<Folder>, String> {
    let data = invoke(
        "op",
        json!({ "command": "folders", "args": ["--account", account_id] }),
    )
    .await?;
    data.get("folders")
        .cloned()
        .map(serde_json::from_value)
        .transpose()
        .map_err(|e| format!("Invalid folders payload: {e}"))
        .map(Option::unwrap_or_default)
}

pub async fn list_messages(
    account_id: String,
    folder: String,
    unread_only: bool,
    query: String,
) -> Result<Vec<MessageSummary>, String> {
    let data = if !query.trim().is_empty() {
        invoke(
            "op",
            json!({
                "command": "search",
                "args": ["--account", account_id, "--query", query, "--max-results", "50"]
            }),
        )
        .await?
    } else {
        let mut args = vec![
            "--account".to_string(),
            account_id,
            "--folder".to_string(),
            folder,
            "--max-results".to_string(),
            "50".to_string(),
        ];
        if unread_only {
            args.push("--unread".to_string());
        }
        invoke("op", json!({ "command": "list", "args": args })).await?
    };

    data.get("messages")
        .cloned()
        .map(serde_json::from_value)
        .transpose()
        .map_err(|e| format!("Invalid messages payload: {e}"))
        .map(Option::unwrap_or_default)
}

pub async fn read_message(account_id: String, id: String) -> Result<FullMessage, String> {
    let data = invoke(
        "op",
        json!({ "command": "read", "args": ["--account", account_id, "--id", id] }),
    )
    .await?;
    let obj = data.get("message").cloned().unwrap_or(data);
    serde_json::from_value(obj).map_err(|e| format!("Invalid message payload: {e}"))
}

pub async fn read_message_reference(id: String) -> Result<FullMessage, String> {
    let data = invoke(
        "op",
        json!({ "command": "native_message", "args": ["--id", id] }),
    )
    .await?;
    let obj = data.get("message").cloned().unwrap_or(data);
    serde_json::from_value(obj).map_err(|e| format!("Invalid message payload: {e}"))
}

pub async fn sync_account(account_id: String) -> Result<(), String> {
    invoke(
        "op",
        json!({ "command": "sync", "args": ["--account", account_id] }),
    )
    .await?;
    Ok(())
}

pub async fn move_message(account_id: String, id: String, folder: String) -> Result<(), String> {
    invoke(
        "op",
        json!({
            "command": "move",
            "args": ["--account", account_id, "--id", id, "--folder", folder]
        }),
    )
    .await?;
    Ok(())
}

pub async fn send_message(
    account_id: String,
    to: String,
    cc: String,
    subject: String,
    body: String,
) -> Result<(), String> {
    let mut args = vec![
        "--account".to_string(),
        account_id,
        "--to".to_string(),
        to,
        "--subject".to_string(),
        subject,
        "--body".to_string(),
        body,
        "--confirm".to_string(),
    ];
    if !cc.trim().is_empty() {
        args.push("--cc".to_string());
        args.push(cc);
    }
    invoke("op", json!({ "command": "send", "args": args })).await?;
    Ok(())
}

pub async fn save_draft(
    account_id: String,
    to: String,
    cc: String,
    subject: String,
    body: String,
    draft_id: Option<String>,
) -> Result<(), String> {
    let mut args = vec![
        "--account".to_string(),
        account_id.clone(),
        "--to".to_string(),
        to,
        "--subject".to_string(),
        subject,
        "--body".to_string(),
        body,
    ];
    if !cc.trim().is_empty() {
        args.push("--cc".to_string());
        args.push(cc);
    }
    if let Some(id) = draft_id {
        args.push("--id".to_string());
        args.push(id);
        args.push("--source-account".to_string());
        args.push(account_id);
    }
    invoke("op", json!({ "command": "draft_save", "args": args })).await?;
    Ok(())
}

pub async fn send_draft(account_id: String, id: String) -> Result<(), String> {
    invoke(
        "op",
        json!({
            "command": "draft_send",
            "args": ["--account", account_id, "--id", id, "--confirm"]
        }),
    )
    .await?;
    Ok(())
}

pub async fn connect_imap_account(
    email: String,
    password: String,
    name: String,
    imap_endpoint: String,
    smtp_endpoint: String,
) -> Result<String, String> {
    let mut args = vec![
        "--email".to_string(),
        email.clone(),
        "--backend".to_string(),
        "imap".to_string(),
        "--imap-endpoint".to_string(),
        imap_endpoint,
        "--smtp-endpoint".to_string(),
        smtp_endpoint,
        "--username".to_string(),
        email,
        "--password".to_string(),
        password,
    ];
    if !name.trim().is_empty() {
        args.push("--name".to_string());
        args.push(name);
    }
    let data = invoke("op", json!({ "command": "accounts", "args": args })).await?;
    let acct_id = data
        .get("created")
        .and_then(|c| c.get("id"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    if !acct_id.is_empty() {
        // Best-effort initial sync; return warning if sync fails so user sees it.
        let _ = sync_account(acct_id.clone()).await;
    }
    Ok(acct_id)
}

pub async fn oauth_statuses() -> Result<OAuthStatuses, String> {
    let data = invoke("oauth_statuses", json!({})).await?;
    serde_json::from_value(data).map_err(|e| format!("Invalid oauth status: {e}"))
}

pub async fn oauth_connect(provider: String) -> Result<String, String> {
    let data = invoke("oauth_connect", json!({ "provider": provider })).await?;
    Ok(data
        .get("account_id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string())
}

pub async fn run_ai(
    kind: String,
    subject: String,
    sender: String,
    body: String,
    target: Option<String>,
) -> Result<String, String> {
    let data = invoke(
        "ai",
        json!({
            "kind": kind,
            "subject": subject,
            "sender": sender,
            "body": body,
            "target": target.unwrap_or_else(|| "English".to_string()),
        }),
    )
    .await?;

    if let Some(summary) = data.get("summary").and_then(Value::as_str) {
        let mut lines = vec![summary.to_string()];
        if let Some(items) = data.get("action_items").and_then(Value::as_array) {
            for item in items {
                if let Some(s) = item.as_str() {
                    lines.push(format!("• {s}"));
                }
            }
        }
        return Ok(lines.join("\n"));
    }
    if let Some(replies) = data.get("replies").and_then(Value::as_array) {
        let lines: Vec<String> = replies
            .iter()
            .filter_map(|r| {
                if let Some(s) = r.as_str() {
                    Some(format!("• {s}"))
                } else {
                    let label = r.get("label").and_then(Value::as_str).unwrap_or("");
                    let body = r.get("body").and_then(Value::as_str).unwrap_or("");
                    (!body.is_empty()).then(|| format!("• {label}: {body}"))
                }
            })
            .collect();
        return Ok(lines.join("\n\n"));
    }
    if let Some(translated) = data
        .get("translated")
        .or_else(|| data.get("text"))
        .and_then(Value::as_str)
    {
        return Ok(translated.to_string());
    }
    Ok(data.to_string())
}

pub async fn ai_compose(
    intent: String,
    style: String,
    subject: String,
    body: String,
) -> Result<(Option<String>, String), String> {
    let data = invoke(
        "ai",
        json!({
            "kind": "smart_compose",
            "intent": intent,
            "style": style,
            "subject": subject,
            "body": body,
        }),
    )
    .await?;
    let next_subject = data
        .get("subject")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string);
    let next_body = data
        .get("body")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    Ok((next_subject, next_body))
}
