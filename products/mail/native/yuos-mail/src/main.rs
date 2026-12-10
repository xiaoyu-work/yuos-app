// SPDX-License-Identifier: GPL-3.0-only

mod app;
mod backend;
mod glass;

use cosmic::app::Settings;
use cosmic::iced::{Limits, Size};

fn main() -> cosmic::iced::Result {
    let open_uri = std::env::args()
        .skip(1)
        .find(|arg| arg.starts_with("app://") || arg.starts_with("yuos-app://"));

    let mut settings = Settings::default()
        .antialiasing(true)
        .client_decorations(true)
        .size(Size::new(1080.0, 680.0))
        .size_limits(Limits::NONE.min_width(760.0).min_height(480.0));
    settings = settings.default_text_size(14.0);
    cosmic::app::run::<app::MailApp>(settings, open_uri)
}
