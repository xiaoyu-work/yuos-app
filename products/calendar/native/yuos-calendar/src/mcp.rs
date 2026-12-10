// SPDX-License-Identifier: GPL-3.0-only

//! MCP tools; `app.json` declares their arguments and effects.

use std::sync::Arc;

use async_trait::async_trait;
use serde_json::Value;
use yuos_sdk::mcp::{App, CallContext, Tool, ToolResult};

use crate::service;

struct Operation {
    name: String,
    operation: &'static str,
}

fn result(value: Value) -> ToolResult {
    let failed = value.get("error").is_some() || value.get("ok") == Some(&Value::Bool(false));
    if failed {
        return ToolResult::error(match value.get("error") {
            Some(Value::String(message)) => message.clone(),
            _ => value.to_string(),
        });
    }
    ToolResult::structured(value).unwrap_or_else(|error| ToolResult::error(error.to_string()))
}

struct WidgetAgenda;

#[async_trait]
impl Tool for WidgetAgenda {
    fn name(&self) -> &str {
        "calendar.widget_agenda"
    }

    async fn handle(&self, _input: Value, context: CallContext) -> ToolResult {
        if let Err(error) = context.check_cancelled() {
            return ToolResult::error(error.to_string());
        }
        let options = match service::options_from_json(&serde_json::json!({"provider": "local"})) {
            Ok(options) => options,
            Err(error) => return ToolResult::error(error),
        };
        match tokio::task::spawn_blocking(move || service::run("today", options)).await {
            Ok(value) => widget_snapshot(value),
            Err(error) => ToolResult::error(error.to_string()),
        }
    }
}

fn widget_snapshot(value: Value) -> ToolResult {
    if value.get("error").is_some() || value.get("ok") == Some(&Value::Bool(false)) {
        return result(value);
    }
    let events = value
        .get("events")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let items = events
        .iter()
        .take(12)
        .map(|event| {
            serde_json::json!({
                "title": event["title"].as_str().filter(|title| !title.is_empty()).unwrap_or("Untitled event"),
                "detail": event["start"].as_str().unwrap_or(""),
                "link": event["object"]
            })
        })
        .collect::<Vec<_>>();
    let count = value
        .get("count")
        .and_then(Value::as_u64)
        .unwrap_or(events.len() as u64);
    result(serde_json::json!({
        "title": "Today's agenda",
        "detail": if count == 0 { "No events today".to_string() } else { format!("{count} events today") },
        "items": items,
        "actions": [{"id": "new-event", "arguments": {}}],
        "refresh_seconds": 120
    }))
}

struct WidgetTasks;

#[async_trait]
impl Tool for WidgetTasks {
    fn name(&self) -> &str {
        "calendar.widget_tasks"
    }

    async fn handle(&self, _input: Value, context: CallContext) -> ToolResult {
        if let Err(error) = context.check_cancelled() {
            return ToolResult::error(error.to_string());
        }
        let options = match service::options_from_json(&serde_json::json!({"view": "today"})) {
            Ok(options) => options,
            Err(error) => return ToolResult::error(error),
        };
        let value = match tokio::task::spawn_blocking(move || service::run("tasks", options)).await
        {
            Ok(value) => value,
            Err(error) => return ToolResult::error(error.to_string()),
        };
        if value.get("error").is_some() || value.get("ok") == Some(&Value::Bool(false)) {
            return result(value);
        }
        let tasks = value
            .get("tasks")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let items = tasks
            .iter()
            .take(12)
            .map(|task| {
                serde_json::json!({
                    "title": task["title"].as_str().filter(|title| !title.is_empty()).unwrap_or("Untitled task"),
                    "detail": task["due"].as_str().unwrap_or(""),
                    "link": task["object"]
                })
            })
            .collect::<Vec<_>>();
        result(serde_json::json!({
            "title": "Today's tasks",
            "detail": if tasks.is_empty() { "All done".to_string() } else { format!("{} open", tasks.len()) },
            "items": items,
            "actions": [{"id": "new-task", "arguments": {}}],
            "refresh_seconds": 120
        }))
    }
}

#[async_trait]
impl Tool for Operation {
    fn name(&self) -> &str {
        &self.name
    }

    async fn handle(&self, input: Value, context: CallContext) -> ToolResult {
        if let Err(error) = context.check_cancelled() {
            return ToolResult::error(error.to_string());
        }
        let options = match service::options_from_json(&input) {
            Ok(options) => options,
            Err(error) => return ToolResult::error(error),
        };
        let operation = self.operation;
        match tokio::task::spawn_blocking(move || service::run(operation, options)).await {
            Ok(value) => result(value),
            Err(error) => ToolResult::error(error.to_string()),
        }
    }
}

struct ImportInvite;

#[async_trait]
impl Tool for ImportInvite {
    fn name(&self) -> &str {
        "calendar.import_invite"
    }

    async fn handle(&self, input: Value, context: CallContext) -> ToolResult {
        if let Err(error) = context.check_cancelled() {
            return ToolResult::error(error.to_string());
        }
        let caller = context.caller();
        if caller.kind != "app" || caller.id != "email" {
            return ToolResult::error("invite_not_applicable: only Email may import invitations");
        }
        let (Some(source), Some(organizer)) = (
            context
                .assertion("source_mailbox")
                .filter(|value| !value.is_empty()),
            context
                .assertion("organizer")
                .filter(|value| !value.is_empty()),
        ) else {
            return ToolResult::error(
                "invite_not_applicable: source_mailbox and organizer assertions are required",
            );
        };
        let Some(ics) = input.get("ics").and_then(Value::as_str).map(str::to_owned) else {
            return ToolResult::error("invalid_invitation: ics is required");
        };
        let response = input
            .get("response")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let (source, organizer) = (source.to_owned(), organizer.to_owned());
        let outcome = tokio::task::spawn_blocking(move || {
            service::import_invite(&ics, response.as_deref(), &source, &organizer)
        })
        .await;
        match outcome {
            Ok(Ok(value)) => result(value),
            Ok(Err(error)) => ToolResult::error(error),
            Err(error) => ToolResult::error(error.to_string()),
        }
    }
}

pub fn run() -> Result<(), String> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    runtime
        .block_on(async {
            let mut app = App::from_environment()?;
            for operation in service::OPERATIONS {
                app.bind(Arc::new(Operation {
                    name: format!("calendar.{operation}"),
                    operation,
                }))?;
            }
            app.bind(Arc::new(WidgetAgenda))?;
            app.bind(Arc::new(WidgetTasks))?;
            app.bind(Arc::new(ImportInvite))?;
            app.serve_stdio().await
        })
        .map_err(|error| format!("calendar MCP server exited: {error}"))
}
