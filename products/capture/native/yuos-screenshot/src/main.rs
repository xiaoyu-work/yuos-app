use ashpd::desktop::screenshot::Screenshot;
use clap::{ArgAction, Parser};
use std::{
    collections::HashMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use zbus::{Connection, proxy, zvariant::Value};

mod localize;
mod mcp;

#[derive(Parser, Default, Debug, Clone, PartialEq, Eq)]
#[command(version, about, long_about = None)]
struct Args {
    /// Enable interactive mode in the portal
    #[clap(long,
        default_missing_value("true"),
        default_value("true"),
        num_args(0..=1),
        require_equals(true),
        action = ArgAction::Set)]
    interactive: bool,
    /// Enable modal mode in the portal
    #[clap(long,
        default_missing_value("true"),
        default_value("true"),
        num_args(0..=1),
        require_equals(true),
        action = ArgAction::Set,)]
    modal: bool,
    /// Send a notification with the path to the saved screenshot
    #[clap(long,
        default_missing_value("true"),
        default_value("true"),
        num_args(0..=1),
        require_equals(true),
        action = ArgAction::Set)]
    notify: bool,
    /// The directory to save the screenshot to, if not performing an interactive screenshot
    #[clap(short, long)]
    save_dir: Option<PathBuf>,
}

#[proxy(assume_defaults = true)]
trait Notifications {
    /// Call the org.freedesktop.Notifications.Notify D-Bus method
    #[allow(clippy::too_many_arguments)]
    fn notify(
        &self,
        app_name: &str,
        replaces_id: u32,
        app_icon: &str,
        summary: &str,
        body: &str,
        actions: &[&str],
        hints: HashMap<&str, &Value<'_>>,
        expire_timeout: i32,
    ) -> zbus::Result<u32>;
}

/// Options that drive a single screenshot capture, shared by CLI and
/// MCP entry points so both flows take the same code path.
#[derive(Debug, Clone)]
pub(crate) struct CaptureOptions {
    pub interactive: bool,
    pub modal: bool,
    pub save_dir: Option<PathBuf>,
}

/// Outcome of a successful capture. `path` is empty when the portal
/// chose to put the image on the clipboard instead of writing a file.
#[derive(Debug, Clone)]
pub(crate) struct CaptureOutcome {
    pub path: String,
    pub cancelled: bool,
}

#[derive(Debug)]
pub(crate) enum CaptureError {
    /// The portal returned an error other than "user cancelled".
    Portal(String),
    /// We couldn't move/rename the temp file to `save_dir`.
    Io(String),
    /// Anything else (URI scheme we don't model, etc.).
    Other(String),
}

impl std::fmt::Display for CaptureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CaptureError::Portal(s) | CaptureError::Io(s) | CaptureError::Other(s) => {
                f.write_str(s)
            }
        }
    }
}

fn default_screenshots_dir() -> Option<PathBuf> {
    dirs::picture_dir()
        .or_else(|| {
            std::env::var_os("YUOS_OWNER_HOME")
                .or_else(|| std::env::var_os("HOME"))
                .map(|home| PathBuf::from(home).join("Pictures"))
        })
        .map(|pictures| pictures.join("Screenshots"))
}

fn ensure_wayland_env(cmd: &mut Command) {
    if std::env::var_os("WAYLAND_DISPLAY").is_none()
        && let Some(runtime_dir) = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from)
        && let Ok(entries) = fs::read_dir(&runtime_dir)
    {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let s = name.to_string_lossy();
            if s.starts_with("wayland-") && !s.ends_with(".lock") {
                cmd.env("WAYLAND_DISPLAY", name);
                break;
            }
        }
    }
}

fn copy_png_to_clipboard(path: &Path) {
    let Ok(bytes) = fs::read(path) else {
        return;
    };
    if bytes.is_empty() {
        return;
    }
    let wl_copy = if Path::new("/usr/bin/wl-copy").is_file() {
        "/usr/bin/wl-copy"
    } else {
        "wl-copy"
    };
    let mut cmd = Command::new(wl_copy);
    cmd.args(["--type", "image/png"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    ensure_wayland_env(&mut cmd);
    if let Ok(mut child) = cmd.spawn() {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(&bytes);
        }
        let _ = child.wait();
    }
}

fn save_clipboard_png_to_file(path: &Path) {
    let wl_paste = if Path::new("/usr/bin/wl-paste").is_file() {
        "/usr/bin/wl-paste"
    } else {
        "wl-paste"
    };
    let mut cmd = Command::new(wl_paste);
    cmd.args(["--type", "image/png"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    ensure_wayland_env(&mut cmd);
    if let Ok(output) = cmd.output()
        && output.status.success()
        && !output.stdout.is_empty()
    {
        let _ = fs::write(path, &output.stdout);
    }
}

pub(crate) async fn capture(opts: CaptureOptions) -> Result<CaptureOutcome, CaptureError> {
    let dir = opts
        .save_dir
        .or_else(default_screenshots_dir)
        .ok_or_else(|| CaptureError::Io("failed to locate picture directory".into()))?;
    capture_to_dir(dir, opts.interactive, opts.modal).await
}

/// Take a portal screenshot and move it into `dir`, as upstream does for
/// non-interactive captures.
pub(crate) async fn noninteractive(
    dir: PathBuf,
    modal: bool,
) -> Result<CaptureOutcome, CaptureError> {
    capture_to_dir(dir, false, modal).await
}

async fn capture_to_dir(
    dir: PathBuf,
    interactive: bool,
    modal: bool,
) -> Result<CaptureOutcome, CaptureError> {
    let outcome = portal(interactive, modal).await?;
    if outcome.cancelled {
        return Ok(outcome);
    }
    fs::create_dir_all(&dir)
        .map_err(|e| CaptureError::Io(format!("failed to create {}: {e}", dir.display())))?;
    let name = jiff::Zoned::now()
        .strftime("Screenshot_%Y-%m-%d_%H-%M-%S.png")
        .to_string();
    let path = dir.join(name);
    if outcome.path.is_empty() {
        save_clipboard_png_to_file(&path);
        if path.is_file() {
            return Ok(CaptureOutcome {
                path: path.to_string_lossy().into_owned(),
                cancelled: false,
            });
        }
        return Ok(outcome);
    }
    let source = PathBuf::from(&outcome.path);
    if source != path
        && fs::rename(&source, &path).is_err()
    {
        fs::copy(&source, &path)
            .map_err(|e| CaptureError::Io(format!("failed to save {}: {e}", path.display())))?;
        let _ = fs::remove_file(&source);
    }
    copy_png_to_clipboard(&path);
    Ok(CaptureOutcome {
        path: path.to_string_lossy().into_owned(),
        cancelled: false,
    })
}

async fn portal(interactive: bool, modal: bool) -> Result<CaptureOutcome, CaptureError> {
    let response = Screenshot::request()
        .interactive(interactive)
        .modal(modal)
        .send()
        .await
        .map_err(|e| CaptureError::Portal(format!("failed to send screenshot request: {e}")))?
        .response();

    let response = match response {
        Err(ashpd::Error::Response(ashpd::desktop::ResponseError::Cancelled)) => {
            return Ok(CaptureOutcome {
                path: String::new(),
                cancelled: true,
            });
        }
        Err(err) => {
            return Err(CaptureError::Portal(format!(
                "error taking screenshot: {err}"
            )));
        }
        Ok(response) => response,
    };

    let uri = response.uri();
    let path = match uri.scheme() {
        "file" => uri
            .to_file_path()
            .map_err(|_| CaptureError::Other(format!("unsupported response URI '{uri}'")))?
            .to_string_lossy()
            .into_owned(),
        "clipboard" => String::new(),
        scheme => {
            return Err(CaptureError::Other(format!(
                "unsupported scheme '{scheme}'"
            )));
        }
    };

    Ok(CaptureOutcome {
        path,
        cancelled: false,
    })
}

async fn send_notification(path: &str) -> zbus::Result<()> {
    let connection = Connection::session().await?;
    let message = if path.is_empty() {
        fl!("screenshot-saved-to-clipboard")
    } else {
        fl!("screenshot-saved-to")
    };
    NotificationsProxy::new(&connection)
        .await?
        .notify(
            &fl!("yuos-screenshot"),
            0,
            "com.yuos.Screenshot",
            &message,
            path,
            &[],
            HashMap::from([("transient", &Value::Bool(true))]),
            5000,
        )
        .await?;
    Ok(())
}

fn normalize_gui_argv<I>(argv: I, gui_launch: bool) -> Vec<std::ffi::OsString>
where
    I: IntoIterator<Item = std::ffi::OsString>,
{
    argv.into_iter()
        .enumerate()
        .filter_map(|(index, argument)| {
            if gui_launch && index == 1 && argument == std::ffi::OsStr::new("--gui") {
                None
            } else {
                Some(argument)
            }
        })
        .collect()
}

//TODO: better error handling
#[tokio::main(flavor = "current_thread")]
async fn main() {
    if std::env::var("YUOS_MCP_SERVER").as_deref() == Ok("1") {
        crate::localize::localize();
        if let Err(e) = mcp::run().await {
            eprintln!("yuos-screenshot MCP server exited: {e}");
            std::process::exit(1);
        }
        return;
    }

    let args = Args::parse_from(normalize_gui_argv(
        std::env::args_os(),
        yuos_sdk::gui::is_gui_launch(),
    ));

    crate::localize::localize();

    let outcome = match capture(CaptureOptions {
        interactive: args.interactive,
        modal: args.modal,
        save_dir: args.save_dir.clone(),
    })
    .await
    {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };

    if outcome.cancelled {
        println!("Screenshot cancelled by user");
        std::process::exit(0);
    }

    // Stdout stays the saved path (empty for clipboard) for scripts; the
    // clipboard-only result is also stated explicitly for the human.
    println!("{}", outcome.path);
    if outcome.path.is_empty() {
        eprintln!("{}", fl!("screenshot-saved-to-clipboard"));
    }

    if args.notify
        && let Err(error) = send_notification(&outcome.path).await
    {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
#[cfg(test)]
mod tests {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/test/unit/main.rs"));
}
