use ashpd::desktop::screenshot::Screenshot;
use clap::{ArgAction, Parser};
use std::{collections::HashMap, fs, path::PathBuf};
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

pub(crate) async fn capture(opts: CaptureOptions) -> Result<CaptureOutcome, CaptureError> {
    if opts.interactive {
        return portal(true, opts.modal).await;
    }
    let dir = opts
        .save_dir
        .or_else(dirs::picture_dir)
        .ok_or_else(|| CaptureError::Io("failed to locate picture directory".into()))?;
    noninteractive(dir, opts.modal).await
}

/// Take a portal screenshot and move it into `dir`, as upstream does for
/// non-interactive captures.
pub(crate) async fn noninteractive(
    dir: PathBuf,
    modal: bool,
) -> Result<CaptureOutcome, CaptureError> {
    let outcome = portal(false, modal).await?;
    if outcome.cancelled || outcome.path.is_empty() {
        return Ok(outcome);
    }
    let name = jiff::Zoned::now()
        .strftime("Screenshot_%Y-%m-%d_%H-%M-%S.png")
        .to_string();
    let path = dir.join(name);
    if fs::rename(&outcome.path, &path).is_err() {
        fs::copy(&outcome.path, &path)
            .map_err(|e| CaptureError::Io(format!("failed to save {}: {e}", path.display())))?;
        fs::remove_file(&outcome.path)
            .map_err(|e| CaptureError::Io(format!("failed to remove {}: {e}", outcome.path)))?;
    }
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

    let args = Args::parse_from(yuos_app_gui_argv::normalize(
        std::env::args_os(),
        yuos_sdk::gui::is_gui_launch(),
        std::ffi::OsStr::new("--gui"),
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
