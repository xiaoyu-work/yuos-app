//! MCP notifications check the Yu OS `ui.notify` App permission, then call
//! `org.freedesktop.Notifications` on the session bus.

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{Value, json};
use yuos_sdk::mcp::{App, AppError, CallContext, Tool, ToolResult};
use zbus::zvariant;

#[zbus::proxy(
    interface = "org.freedesktop.Notifications",
    default_service = "org.freedesktop.Notifications",
    default_path = "/org/freedesktop/Notifications"
)]
trait Notifications {
    #[allow(clippy::too_many_arguments)]
    fn notify(
        &self,
        app_name: &str,
        replaces_id: u32,
        app_icon: &str,
        summary: &str,
        body: &str,
        actions: &[&str],
        hints: HashMap<&str, zvariant::Value<'_>>,
        expire_timeout: i32,
    ) -> zbus::Result<u32>;

    fn close_notification(&self, id: u32) -> zbus::Result<()>;
}

fn default_sender() -> String {
    "Yu OS Agent".into()
}
fn default_icon() -> String {
    "com.yuos.Notifications".into()
}
fn default_expiry() -> i32 {
    -1
}

#[derive(Deserialize)]
struct Post {
    summary: String,
    #[serde(default)]
    body: String,
    #[serde(default = "default_sender")]
    app_name: String,
    #[serde(default = "default_icon")]
    icon: String,
    #[serde(default = "default_expiry")]
    expire_ms: i32,
    #[serde(default)]
    transient: bool,
}

#[derive(Deserialize)]
struct Close {
    id: String,
}

async fn request(name: &str, input: Value) -> Result<Value, String> {
    tokio::task::spawn_blocking(|| {
        yuos_sdk::policy::require("ui.notify", yuos_sdk::policy::Scope::Wild)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;
    // Notification ids are bound to the D-Bus connection that posted them.
    static CONNECTION: tokio::sync::OnceCell<zbus::Connection> =
        tokio::sync::OnceCell::const_new();
    let connection = CONNECTION
        .get_or_try_init(zbus::Connection::session)
        .await
        .map_err(|e| e.to_string())?;
    let proxy = NotificationsProxy::new(connection).await.map_err(|e| e.to_string())?;
    if name == "notify.post" {
        let post: Post = serde_json::from_value(input).map_err(|e| e.to_string())?;
        let app_name = if post.app_name.is_empty() { default_sender() } else { post.app_name };
        let hints = HashMap::from([("transient", zvariant::Value::Bool(post.transient))]);
        let id = proxy
            .notify(&app_name, 0, &post.icon, &post.summary, &post.body, &[], hints, post.expire_ms)
            .await
            .map_err(|e| e.to_string())?;
        Ok(json!({"id": id.to_string()}))
    } else {
        let close: Close = serde_json::from_value(input).map_err(|e| e.to_string())?;
        let id = close.id.parse::<u32>().map_err(|e| format!("invalid notification id: {e}"))?;
        proxy.close_notification(id).await.map_err(|e| e.to_string())?;
        Ok(json!({"closed": true}))
    }
}

struct NotificationTool(&'static str);

#[async_trait]
impl Tool for NotificationTool {
    fn name(&self) -> &'static str {
        self.0
    }

    async fn handle(&self, input: Value, context: CallContext) -> ToolResult {
        if let Err(error) = context.check_cancelled() {
            return ToolResult::error(error.to_string());
        }
        tokio::select! {
            biased;
            _ = context.cancelled() => ToolResult::error("notification call cancelled"),
            result = request(self.0, input) => match result {
                Ok(value) => ToolResult::text(value.to_string()),
                Err(error) => ToolResult::error(error),
            },
        }
    }
}

pub(crate) fn run() -> anyhow::Result<()> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(async {
            let mut app = App::from_environment()?;
            if app.id() != "yuos-notifications" {
                return Err(AppError::Manifest(
                    "Notifications requires the yuos-notifications identity".into(),
                ));
            }
            for name in ["notify.post", "notify.close"] {
                app.bind(Arc::new(NotificationTool(name)))?;
            }
            app.serve_stdio().await
        })
        .map_err(|error| anyhow::anyhow!("MCP server exited: {error}"))
}
