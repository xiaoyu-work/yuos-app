//! ATerm's standalone agent, driven by native PTY input and the Yu OS AI SDK.

pub mod config;
pub mod context;
pub mod middleware;
pub mod runner;
pub mod shell_integration;

pub use config::AiConfig;
pub use context::capture_context;
pub use middleware::{AiAction, AiMiddleware};
pub use shell_integration::{IntegrationDirs, ensure_integration_dirs};

use alacritty_terminal::tty;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// Convert a `yuos_sdk::BridgeError` to an `io::Error` so the AI module
/// can keep a simple `io::Result` signature on its public surface.
///
/// We deliberately swallow `BridgeError::BinaryNotFound` here without a
/// special variant — the upstream caller (`build_runtime`) logs a warning
/// and disables AI, which is the right behaviour for dev / pre-install
/// environments where `yu` isn't on `$PATH` yet.
pub(crate) fn bridge_to_io(e: yuos_sdk::BridgeError) -> io::Error {
    io::Error::new(io::ErrorKind::Other, e.to_string())
}

/// Path → owned `String` suitable for `crate::product::files::*` (which take
/// `impl AsRef<str>`). Falls back to the lossy form for non-UTF-8 paths.
pub(crate) fn path_str(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// Build the per-process AI runtime: write shell integration scripts to a cache
/// directory and create a tmp directory for `aq-*`/`ac-*` files.
///
/// Returns `None` if `config.enabled == false` or if the integration scripts
/// couldn't be written (the AI features simply stay disabled).
pub fn build_runtime(config: &AiConfig) -> Option<crate::terminal::AiRuntime> {
    if !config.enabled {
        return None;
    }
    let cache_dir = cache_dir();
    let dirs = match ensure_integration_dirs(&cache_dir) {
        Ok(d) => d,
        Err(err) => {
            log::warn!("ai: failed to write integration dirs: {err}");
            return None;
        }
    };
    let tmp_dir = tmp_dir();
    if let Err(err) = crate::product::files::mkdir(path_str(&tmp_dir)) {
        log::warn!("ai: failed to create tmp dir {}: {err}", tmp_dir.display());
        return None;
    }
    Some(crate::terminal::AiRuntime {
        config: config.clone(),
        tmp_dir,
        integration_dirs: Arc::new(dirs),
    })
}

pub fn for_terminal(runtime: &crate::terminal::AiRuntime) -> crate::terminal::AiRuntime {
    static NEXT_TERMINAL: AtomicU64 = AtomicU64::new(1);
    let mut terminal = runtime.clone();
    terminal.tmp_dir = runtime.tmp_dir.join(format!(
        "t{}", NEXT_TERMINAL.fetch_add(1, Ordering::Relaxed)
    ));
    terminal
}

fn cache_dir() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_CACHE_HOME") {
        if !xdg.is_empty() {
            return PathBuf::from(xdg).join("yuos-term");
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        if !home.is_empty() {
            return PathBuf::from(home).join(".cache").join("yuos-term");
        }
    }
    std::env::temp_dir().join("yuos-term-cache")
}

fn tmp_dir() -> PathBuf {
    if let Ok(runtime) = std::env::var("XDG_RUNTIME_DIR") {
        if !runtime.is_empty() {
            return PathBuf::from(runtime)
                .join("yuos-term-ai")
                .join(format!("p{}", std::process::id()));
        }
    }
    std::env::temp_dir()
        .join("yuos-term-ai")
        .join(format!("p{}", std::process::id()))
}

/// Inject AI env vars into [`tty::Options::env`] and, when the shell is
/// known and AI is enabled, prepend shell-startup arguments that auto-source
/// the integration script.
///
/// `existing_shell` is `Some` if the caller already determined a shell
/// (e.g., from `profile.command` or CLI `--shell`). When `None`, we read
/// `$SHELL` and synthesize a wrapping `tty::Shell`.
pub fn apply_options(
    options: &mut tty::Options,
    runtime: &crate::terminal::AiRuntime,
    existing_shell: Option<(String, Vec<String>)>,
) -> bool {
    if existing_shell.is_none() && options.shell.is_some() {
        return false;
    }
    options
        .env
        .insert("YUOS_AI_TMP".into(), runtime.tmp_dir.display().to_string());
    options.env.insert(
        "YUOS_AI_INTEGRATION_DIR".into(),
        runtime.integration_dirs.root.display().to_string(),
    );
    options.env.insert(
        "YUOS_AI_SESSION_FILE".into(),
        runtime.tmp_dir.join("session.json").display().to_string(),
    );
    match std::env::current_exe() {
        Ok(binary) => {
            options.env.insert("YUOS_TERMINAL_BIN".into(), binary.display().to_string());
        }
        Err(error) => {
            log::error!("ai: cannot resolve Terminal executable: {error}");
            return false;
        }
    }

    let (program, user_args) = match existing_shell {
        Some(s) => s,
        None => match std::env::var("SHELL") {
            Ok(s) if !s.is_empty() => (s, Vec::new()),
            _ => return false,
        },
    };

    let shell_name = Path::new(&program)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let dirs = &runtime.integration_dirs;

    // Command-mode shells are not interactive AI sessions.
    if user_args.iter().any(|arg| matches!(arg.as_str(), "-c" | "--command" | "-Command")) {
        return false;
    }

    let mut wrapped_args: Vec<String> = match shell_name.as_str() {
        "bash" => vec![
            "--rcfile".into(),
            dirs.bash_init.display().to_string(),
        ],
        "zsh" => {
            if let Ok(prev) = std::env::var("ZDOTDIR") {
                if !prev.is_empty() {
                    options.env.insert("YUOS_TERM_PREV_ZDOTDIR".into(), prev);
                }
            }
            options
                .env
                .insert("ZDOTDIR".into(), dirs.zsh_dotdir.display().to_string());
            Vec::new()
        }
        "fish" => vec![
            "--init-command".into(),
            format!("source {:?}", dirs.fish_integration),
        ],
        "pwsh" | "powershell" => vec![
            "-NoExit".into(),
            "-Command".into(),
            format!(". '{}'", dirs.pwsh_integration.display()),
        ],
        _ => return false,
    };

    // If we modified shell args, build a wrapping Shell. Otherwise leave
    // options.shell alone (env-only injection).
    if !wrapped_args.is_empty() {
        wrapped_args.extend(user_args);
        options.shell = Some(crate::terminal::user_shell(program, wrapped_args));
    }
    true
}
