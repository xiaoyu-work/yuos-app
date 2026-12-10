#[derive(Debug, Default)]
pub struct Flags {
    pub keep_running: bool,
    pub open_uri: Option<String>,
}

impl cosmic::app::CosmicFlags for Flags {
    type SubCommand = String;
    type Args = Vec<String>;
}

pub fn flags() -> Flags {
    Flags {
        keep_running: cfg!(target_os = "linux") && std::path::Path::new("/.flatpak-info").is_file(),
        open_uri: std::env::args()
            .skip(1)
            .find(|arg| arg.starts_with("app://") || arg.starts_with("yuos-app://")),
    }
}
