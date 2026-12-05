//! Command-line and desktop functions for a Yu OS App.
//!
//! ```no_run
//! use yuos_sdk::app::App;
//!
//! fn main() -> Result<(), yuos_sdk::app::AppError> {
//!     App::new()
//!         // yu app <id> summarize "text"
//!         .command("summarize", |args| Ok(serde_json::json!({"summary": args[0]})))
//!         // App launcher or yu app <id> --gui
//!         .desktop(|| Ok(()))
//!         .run()
//! }
//! ```
//!
//! Declare the command under `operations` in `app.json`.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::PathBuf;

/// Return the App's private data directory, creating it if needed.
pub fn data_dir() -> std::io::Result<PathBuf> {
    let path = match std::env::var("YUOS_DATA_DIR") {
        Ok(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => {
            let base = std::env::var("XDG_DATA_HOME")
                .ok()
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| {
                    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
                    PathBuf::from(home).join(".local").join("share")
                });
            let app_id = std::env::var("YUOS_APP_ID")
                .ok()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "dev".into());
            base.join("yuos-dev").join("apps").join(app_id)
        }
    };
    std::fs::create_dir_all(&path)?;
    Ok(path)
}

/// Post a system notification from this App.
pub fn notify(summary: &str, body: &str) -> Result<serde_json::Value, crate::BridgeError> {
    if summary.trim().is_empty() {
        return Err(crate::BridgeError::Decode {
            app: "notifications".into(),
            verb: "notify".into(),
            message: "notify: summary must be non-empty".into(),
        });
    }
    let mut cmd = std::process::Command::new("notify-send");
    if let Ok(app_id) = std::env::var("YUOS_APP_ID") {
        if !app_id.is_empty() {
            cmd.args(["-a", &app_id]);
        }
    }
    cmd.arg(summary);
    if !body.is_empty() {
        cmd.arg(body);
    }
    let output = cmd.output().map_err(crate::BridgeError::BinaryNotFound)?;
    if !output.status.success() {
        return Err(crate::BridgeError::AppError {
            app: "notifications".into(),
            verb: "notify".into(),
            code: "FAILED".into(),
            message: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        });
    }
    Ok(serde_json::json!({ "status": "ok", "summary": summary, "body": body }))
}

/// Read text from the system clipboard.
pub fn clipboard_read() -> Result<String, crate::BridgeError> {
    let output = std::process::Command::new("wl-paste")
        .arg("--no-newline")
        .output()
        .map_err(crate::BridgeError::BinaryNotFound)?;
    if !output.status.success() {
        return Err(crate::BridgeError::AppError {
            app: "clipboard".into(),
            verb: "read".into(),
            code: "FAILED".into(),
            message: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Write text to the system clipboard.
pub fn clipboard_write(text: &str) -> Result<(), crate::BridgeError> {
    let mut child = std::process::Command::new("wl-copy")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(crate::BridgeError::BinaryNotFound)?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(text.as_bytes()).map_err(crate::BridgeError::Io)?;
    }
    let output = child.wait_with_output().map_err(crate::BridgeError::Io)?;
    if !output.status.success() {
        return Err(crate::BridgeError::AppError {
            app: "clipboard".into(),
            verb: "write".into(),
            code: "FAILED".into(),
            message: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        });
    }
    Ok(())
}

/// Load a secret from the Yu OS credential store.
pub fn secret(name: &str, namespace: &str) -> Result<String, crate::BridgeError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(crate::BridgeError::Decode {
            app: "credential".into(),
            verb: "load".into(),
            message: "secret: name must be non-empty".into(),
        });
    }
    let namespace = if namespace.trim().is_empty() {
        "default"
    } else {
        namespace.trim()
    };
    let res = crate::yu_call_json(
        "credential",
        "load",
        ["credential", "load", name, "--namespace", namespace],
    )?;
    res.get("value")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| crate::BridgeError::Decode {
            app: "credential".into(),
            verb: "load".into(),
            message: format!("credential {namespace}/{name} has no value"),
        })
}

fn own_namespace(verb: &str) -> Result<String, crate::BridgeError> {
    std::env::var("YUOS_APP_ID")
        .ok()
        .filter(|id| !id.trim().is_empty())
        .ok_or_else(|| crate::BridgeError::Decode {
            app: "credential".into(),
            verb: verb.into(),
            message: "YUOS_APP_ID is not set".into(),
        })
}

fn require_name(verb: &str, name: &str) -> Result<(), crate::BridgeError> {
    if name.trim().is_empty() {
        return Err(crate::BridgeError::Decode {
            app: "credential".into(),
            verb: verb.into(),
            message: "secret name must be non-empty".into(),
        });
    }
    Ok(())
}

/// Store a secret in this App's own credential namespace (`secret.write`).
pub fn store_secret(name: &str, value: &str) -> Result<(), crate::BridgeError> {
    require_name("store", name)?;
    let namespace = own_namespace("store")?;
    crate::yu_call_json_with_stdin(
        "credential",
        "store",
        [
            "credential",
            "store",
            name.trim(),
            "--value-stdin",
            "--namespace",
            namespace.as_str(),
        ],
        value.as_bytes(),
    )
    .map(|_| ())
}

/// List secret metadata (never values) in this App's own namespace.
pub fn list_secrets() -> Result<Vec<serde_json::Value>, crate::BridgeError> {
    let namespace = own_namespace("list")?;
    let res = crate::yu_call_json(
        "credential",
        "list",
        ["credential", "list", "--namespace", namespace.as_str()],
    )?;
    Ok(res
        .get("credentials")
        .and_then(serde_json::Value::as_array)
        .cloned()
        .unwrap_or_default())
}

/// Delete a secret from this App's own credential namespace.
pub fn revoke_secret(name: &str) -> Result<(), crate::BridgeError> {
    require_name("revoke", name)?;
    let namespace = own_namespace("revoke")?;
    crate::yu_call_json(
        "credential",
        "revoke",
        [
            "credential",
            "revoke",
            name.trim(),
            "--namespace",
            namespace.as_str(),
        ],
    )
    .map(|_| ())
}

/// Launch a desktop application by freedesktop AppID.
pub fn launch_app(app_id: &str, uri: Option<&str>) -> Result<serde_json::Value, crate::BridgeError> {
    let app_id = app_id.trim();
    if app_id.is_empty() {
        return Err(crate::BridgeError::Decode {
            app: "desktop".into(),
            verb: "launch".into(),
            message: "launch_app: app_id must be non-empty".into(),
        });
    }
    let mut cmd = std::process::Command::new("gtk-launch");
    cmd.arg(app_id);
    if let Some(u) = uri {
        let u = u.trim();
        if u.is_empty() || u.contains('\0') {
            return Err(crate::BridgeError::Decode {
                app: "desktop".into(),
                verb: "launch".into(),
                message: "launch_app: uri must be non-empty".into(),
            });
        }
        cmd.arg(u);
    }
    let output = cmd.output().map_err(crate::BridgeError::BinaryNotFound)?;
    if !output.status.success() {
        return Err(crate::BridgeError::AppError {
            app: "desktop".into(),
            verb: "launch".into(),
            code: "FAILED".into(),
            message: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        });
    }
    Ok(serde_json::json!({
        "launched": true,
        "app_id": app_id,
        "uri": uri,
    }))
}

/// Open an http(s) or mailto URL in the desktop browser.
pub fn open_url(url: &str) -> Result<serde_json::Value, crate::BridgeError> {
    let u = url.trim();
    if !u.starts_with("http://") && !u.starts_with("https://") && !u.starts_with("mailto:") {
        return Err(crate::BridgeError::Decode {
            app: "desktop".into(),
            verb: "launch".into(),
            message: "open_url: url must start with http://, https://, or mailto:".into(),
        });
    }
    let output = std::process::Command::new("xdg-open")
        .arg(u)
        .output()
        .map_err(crate::BridgeError::BinaryNotFound)?;
    if !output.status.success() {
        return Err(crate::BridgeError::AppError {
            app: "desktop".into(),
            verb: "launch".into(),
            code: "FAILED".into(),
            message: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        });
    }
    Ok(serde_json::json!({ "launched": true, "url": u }))
}

/// Record a structured App log entry to `data_dir()/logs/app.jsonl` and stderr.
pub fn log(level: &str, message: &str) -> Result<serde_json::Value, crate::BridgeError> {
    if message.trim().is_empty() {
        return Err(crate::BridgeError::Decode {
            app: "log".into(),
            verb: "write".into(),
            message: "log: message must be non-empty".into(),
        });
    }
    if !matches!(level, "debug" | "info" | "warn" | "error") {
        return Err(crate::BridgeError::Decode {
            app: "log".into(),
            verb: "write".into(),
            message: "log: level must be debug, info, warn, or error".into(),
        });
    }
    let dir = data_dir()
        .map_err(crate::BridgeError::BinaryNotFound)?
        .join("logs");
    std::fs::create_dir_all(&dir).map_err(crate::BridgeError::BinaryNotFound)?;
    let app_id = std::env::var("YUOS_APP_ID")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "dev".into());
    let entry = serde_json::json!({
        "app": app_id,
        "level": level,
        "message": message,
    });
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("app.jsonl"))
        .map_err(crate::BridgeError::BinaryNotFound)?;
    let _ = writeln!(file, "{entry}");
    eprintln!("[{}] {message}", level.to_ascii_uppercase());
    Ok(entry)
}

/// Error returned by an App function.
pub type FunctionError = Box<dyn std::error::Error + Send + Sync>;

type CommandFn = Box<dyn FnOnce(Vec<String>) -> Result<serde_json::Value, FunctionError>>;
type DesktopFn = Box<dyn FnOnce() -> Result<(), FunctionError>>;

/// The App's command-line and desktop functions.
#[derive(Default)]
pub struct App {
    commands: BTreeMap<String, CommandFn>,
    desktop: Option<DesktopFn>,
}

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("the App has no function for command `{0}`")]
    NoCommand(String),
    #[error("the App has no desktop function")]
    NoDesktop,
    #[error("YUOS_ARGS_JSON must be an array of strings: {0}")]
    Args(String),
    #[error(transparent)]
    Function(FunctionError),
    #[error("write the command result: {0}")]
    Output(std::io::Error),
}

impl App {
    pub fn new() -> Self {
        Self::default()
    }

    /// Run `function` for `yu app <id> <name>`. Its value is printed as JSON.
    pub fn command<F>(mut self, name: &str, function: F) -> Self
    where
        F: FnOnce(Vec<String>) -> Result<serde_json::Value, FunctionError> + 'static,
    {
        assert!(!name.is_empty(), "command name must be nonempty");
        let previous = self.commands.insert(name.to_owned(), Box::new(function));
        assert!(previous.is_none(), "command `{name}` already has a function");
        self
    }

    /// Run `function` to open the App's desktop window.
    pub fn desktop<F>(mut self, function: F) -> Self
    where
        F: FnOnce() -> Result<(), FunctionError> + 'static,
    {
        let previous = self.desktop.replace(Box::new(function));
        assert!(previous.is_none(), "the desktop window already has a function");
        self
    }

    /// Call the function Yu OS started this process for.
    pub fn run(mut self) -> Result<(), AppError> {
        let (mut args, has_env_args) = match std::env::var("YUOS_ARGS_JSON") {
            Ok(raw) if !raw.is_empty() => (
                serde_json::from_str(&raw).map_err(|error| AppError::Args(error.to_string()))?,
                true,
            ),
            Ok(_) | Err(std::env::VarError::NotPresent) => (Vec::new(), false),
            Err(error) => return Err(AppError::Args(error.to_string())),
        };
        if crate::gui::is_gui_launch() {
            return self.run_desktop();
        }
        let mut name = std::env::var("YUOS_COMMAND").unwrap_or_default();
        if name.is_empty() {
            let cli_args: Vec<String> = std::env::args().skip(1).collect();
            if cli_args.first().map(String::as_str) == Some("--gui") {
                return self.run_desktop();
            }
            if let Some((first, rest)) = cli_args.split_first() {
                name = first.clone();
                if !has_env_args {
                    args = rest.to_vec();
                }
            }
        }
        let has_desktop = self.desktop.is_some();
        let Some(function) = self.commands.remove(&name) else {
            if has_desktop {
                let unavailable = serde_json::json!({
                    "available": false,
                    "surface": "cli",
                    "command": name,
                    "message": "This feature is only available in the desktop app.",
                });
                return writeln!(std::io::stdout(), "{unavailable}").map_err(AppError::Output);
            }
            return Err(AppError::NoCommand(name));
        };
        let result = function(args).map_err(AppError::Function)?;
        if result.is_null() {
            return Ok(());
        }
        writeln!(std::io::stdout(), "{result}").map_err(AppError::Output)
    }

    fn run_desktop(self) -> Result<(), AppError> {
        if let Some(function) = self.desktop {
            return function().map_err(AppError::Function);
        }
        if !self.commands.is_empty() {
            let unavailable = serde_json::json!({
                "available": false,
                "surface": "desktop",
                "message": "This feature is only available on the command line.",
            });
            return writeln!(std::io::stdout(), "{unavailable}").map_err(AppError::Output);
        }
        Err(AppError::NoDesktop)
    }
}
