//! MCP checks the Yu OS App permission, then controls the running Media Player
//! through its own MPRIS interface (`org.mpris.MediaPlayer2.Player`) on the
//! session bus.

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use serde_json::{Value, json};
use yuos_sdk::mcp::{App, AppError, CallContext, Tool, ToolResult};
use zbus::zvariant::OwnedValue;

const BUS_PREFIX: &str = "org.mpris.MediaPlayer2.com.yuos.Player.";

async fn player(connection: &zbus::Connection) -> zbus::Result<zbus::Proxy<'static>> {
    let names = zbus::fdo::DBusProxy::new(connection).await?.list_names().await?;
    let name = names
        .into_iter()
        .find(|name| name.as_str().starts_with(BUS_PREFIX))
        .ok_or_else(|| zbus::Error::Failure("no Media Player is running".into()))?;
    zbus::Proxy::new(
        connection,
        name.to_string(),
        "/org/mpris/MediaPlayer2",
        "org.mpris.MediaPlayer2.Player",
    )
    .await
}

async fn control(action: &str) -> zbus::Result<Value> {
    let connection = zbus::Connection::session().await?;
    let player = player(&connection).await?;
    if action == "status" {
        let status: String = player.get_property("PlaybackStatus").await?;
        let mut metadata: HashMap<String, OwnedValue> = player.get_property("Metadata").await?;
        let text = |value: OwnedValue| String::try_from(value).ok();
        let title = metadata.remove("xesam:title").and_then(text);
        let url = metadata.remove("xesam:url").and_then(text);
        let album = metadata.remove("xesam:album").and_then(text);
        let artist = metadata
            .remove("xesam:artist")
            .and_then(|value| Vec::<String>::try_from(value).ok())
            .unwrap_or_default();
        let length = metadata.remove("mpris:length").and_then(|value| i64::try_from(value).ok());
        return Ok(json!({"status":status,"title":title,"url":url,
            "album":album,"artist":artist,"length_micros":length}));
    }
    let method = match action {
        "play" => "Play",
        "pause" => "Pause",
        "stop" => "Stop",
        "next" => "Next",
        "previous" => "Previous",
        _ => "PlayPause",
    };
    player.call::<_, _, ()>(method, &()).await?;
    Ok(json!({"ok":true}))
}

struct PlayerTool(&'static str);

#[async_trait]
impl Tool for PlayerTool {
    fn name(&self) -> &'static str { self.0 }

    async fn handle(&self, input: Value, context: CallContext) -> ToolResult {
        if let Err(error) = context.check_cancelled() {
            return ToolResult::error(error.to_string());
        }
        if !input.as_object().is_some_and(|value| value.is_empty()) {
            return ToolResult::error("Media Player tools take no arguments");
        }
        let action = self.0.strip_prefix("player.").expect("fixed tool name");
        let verb = if action == "status" { "desktop.media.observe" } else { "desktop.media.control" };
        let permitted = tokio::task::spawn_blocking(move || {
            yuos_sdk::policy::require(verb, yuos_sdk::policy::Scope::name("yuos-player"))
        })
        .await;
        match permitted {
            Ok(Ok(())) => {}
            Ok(Err(error)) => return ToolResult::error(error.to_string()),
            Err(error) => return ToolResult::error(error.to_string()),
        }
        tokio::select! {
            biased;
            _ = context.cancelled() => ToolResult::error("Media Player call cancelled"),
            result = control(action) => match result {
                Ok(value) => ToolResult::text(value.to_string()),
                Err(error) => ToolResult::error(error.to_string()),
            },
        }
    }
}

pub(crate) fn run() -> Result<(), Box<dyn std::error::Error>> {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    runtime.block_on(async {
        let mut app = App::from_environment()?;
        if app.id() != "yuos-player" {
            return Err(AppError::Manifest("Media Player requires the yuos-player identity".into()));
        }
        for name in ["player.play", "player.pause", "player.stop", "player.next",
            "player.previous", "player.toggle", "player.status"] {
            app.bind(Arc::new(PlayerTool(name)))?;
        }
        app.serve_stdio().await
    })?;
    Ok(())
}