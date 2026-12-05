// SPDX-License-Identifier: GPL-3.0-only

mod app;
mod features;
mod invite_ics;
mod mcp;
mod service;
mod shared;
pub mod config;
pub mod i18n;

pub use shared::error::{Error, Result};

fn main() {
    if std::env::var("YUOS_MCP_SERVER").as_deref() == Ok("1") {
        init_languages();
        if let Err(error) = mcp::run() {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return;
    }
    let first = std::env::args().nth(1);
    if first.as_deref() == Some("--notification-worker") {
        app::init_runtime();
        if let Err(err) = features::event::notifications::run_worker() {
            tracing::error!("could not start event alert worker: {err}");
            std::process::exit(1);
        }
        return;
    }
    let command = std::env::var("YUOS_COMMAND").unwrap_or_default();
    if yuos_sdk::gui::is_gui_launch() || (command.is_empty() && first.is_none_or(|arg| arg == "--gui")) {
        if let Err(error) = run_desktop() {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return;
    }
    init_languages();
    let mut commands = yuos_sdk::app::App::new();
    for operation in service::OPERATIONS {
        commands = commands.command(operation, move |args| {
            Ok(service::run(operation, service::parse_argv(&args)))
        });
    }
    if let Err(error) = commands.desktop(|| run_desktop().map_err(Into::into)).run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

fn init_languages() {
    i18n::init(&i18n_embed::DesktopLanguageRequester::requested_languages());
}

fn run_desktop() -> cosmic::iced::Result {
    app::init_runtime();
    let flags = app::flags();
    let settings = app::settings(flags.keep_running);
    if flags.keep_running {
        cosmic::app::run_single_instance::<app::AppModel>(settings, flags)
    } else {
        cosmic::app::run::<app::AppModel>(settings, flags)
    }
}
