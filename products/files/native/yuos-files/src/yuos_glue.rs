//! UI mutations share Files business logic and OS policy/snapshot services.

pub mod ai;
pub(crate) mod product;

use std::io;
use std::path::Path;

use yuos_sdk::ask_yu;
use serde::Serialize;

pub(crate) fn desktop_events() -> impl cosmic::iced::futures::Stream<Item = crate::app::Message> {
    use cosmic::iced::futures::SinkExt;
    use crate::app::Message;
    use std::process::Stdio;
    use tokio::io::{AsyncBufReadExt, BufReader};

    cosmic::iced::stream::channel(2, |mut out: cosmic::iced::futures::channel::mpsc::Sender<Message>| async move {
        let mut command = tokio::process::Command::new("/usr/local/bin/yu");
        command.arg("__desktop-events").kill_on_drop(true).stdout(Stdio::piped());
        if let Ok(mut child) = command.spawn()
            && let Some(stdout) = child.stdout.take()
        {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let Ok(value) = serde_json::from_str::<serde_json::Value>(&line) else { break; };
                let message = match value["event"].as_str() {
                    Some("ready") => Message::DesktopConnection(true),
                    Some("reopen") => Message::DesktopReopen,
                    _ => break,
                };
                if out.send(message).await.is_err() {
                    return;
                }
            }
        }
        let _ = out.send(Message::DesktopConnection(false)).await;
        std::future::pending::<()>().await;
    })
}

pub fn write_bytes(path: &Path, content: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, content)
}

pub fn write_text(path: &Path, content: &str) -> io::Result<()> {
    write_bytes(path, content.as_bytes())
}

pub fn mkdir_all(path: &Path) -> io::Result<()> {
    std::fs::create_dir_all(path)
}

pub fn remove(path: &Path) -> io::Result<()> {
    let meta = std::fs::symlink_metadata(path)?;
    if meta.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    }
}

/// Activate only this product's fixed desktop target, never an App operation.
pub fn reveal(path: &Path) -> Result<String, String> {
    let path = std::fs::canonicalize(path).map_err(|error| error.to_string())?;
    let uri = url::Url::from_file_path(&path).map_err(|_| "invalid local path")?;
    let value = yuos_sdk::yu_call_json("desktop", "launch", [
        "__desktop", "launch", "--app-id", "com.yuos.Files", "--uri", uri.as_str(),
    ]).map_err(|error| error.to_string())?;
    if value["launched"] != true || value["app_id"] != "com.yuos.Files"
        || value["launcher"] != "/usr/bin/gtk4-launch"
    {
        return Err("desktop provider did not confirm the Files target".into());
    }
    value["directory"].as_str().map(str::to_string)
        .ok_or_else(|| "desktop provider did not report the revealed directory".into())
}

#[derive(Serialize)]
struct FilesContext<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    cwd: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    selection: Option<&'a str>,
}

impl ask_yu::Context for FilesContext<'_> {
    const APP_ID: &'static str = "yuos-files";
}

pub fn ask_yu(cwd: Option<&str>, selection: Option<&str>) -> Result<(), ask_yu::LaunchError> {
    ask_yu::launch(&FilesContext { cwd, selection })
}
