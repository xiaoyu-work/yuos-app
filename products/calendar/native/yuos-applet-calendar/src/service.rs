// SPDX-License-Identifier: GPL-3.0-only

use std::{path::PathBuf, time::Duration};

use jiff::civil::Date;
use serde_json::{Value, json};

use crate::{AgendaFuture, CalendarEvent};

pub fn agenda(day: Date) -> AgendaFuture {
    Box::pin(async move { Client::installed().calendar_day(day).await })
}

#[derive(Clone)]
pub(crate) struct Client {
    binary: PathBuf,
}

impl Client {
    pub(crate) fn installed() -> Self {
        Self { binary: "/usr/local/bin/yu".into() }
    }

    #[cfg(test)]
    pub(crate) fn with_binary(binary: PathBuf) -> Self {
        assert!(binary.is_absolute());
        Self { binary }
    }

    pub(crate) async fn calendar_day(&self, day: Date) -> Result<Vec<CalendarEvent>, String> {
        let args = ["__policy", "check", "data.db.read", "--name", "calendar"];
        let value = tokio::time::timeout(
            Duration::from_secs(12),
            yuos_sdk::yu_call_json_async_with_binary(&self.binary, "policy", "check", args),
        )
        .await
        .map_err(|_| "The OS Calendar policy check timed out.".to_string())?
        .map_err(|error| error.to_string())?;

        match value.get("decision").and_then(Value::as_str) {
            Some("allow") => {}
            Some("deny") => {
                let summary = value
                    .get("summary")
                    .and_then(Value::as_str)
                    .unwrap_or("Calendar access denied.");
                return Err(summary.to_string());
            }
            Some(other) => {
                return Err(format!("The OS policy check returned an invalid decision: {other}"));
            }
            None if value.get("events").is_some() => {}
            None => {
                return Err("The OS policy check omitted `decision`.".to_string());
            }
        }

        if let Some(events) = value.get("events") {
            return parse_events(events);
        }
        load_local_day_events(day)
    }
}

pub(crate) fn parse_events(value: &Value) -> Result<Vec<CalendarEvent>, String> {
    let items = value
        .as_array()
        .ok_or_else(|| "The Calendar service returned invalid events.".to_string())?;
    items.iter().map(parse_event).collect()
}

pub(crate) fn parse_event(value: &Value) -> Result<CalendarEvent, String> {
    let obj = value
        .as_object()
        .ok_or_else(|| "The Calendar service returned a non-object event.".to_string())?;
    for key in obj.keys() {
        if !matches!(key.as_str(), "id" | "title" | "start" | "end" | "location") {
            return Err(format!("The Calendar service returned an unknown field: {key}"));
        }
    }
    let id = obj
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| "The Calendar service returned an event without id.".to_string())?
        .to_string();
    let title = obj
        .get("title")
        .and_then(Value::as_str)
        .ok_or_else(|| "The Calendar service returned an event without title.".to_string())?
        .to_string();
    let start = obj
        .get("start")
        .and_then(Value::as_str)
        .ok_or_else(|| "The Calendar service returned an event without start.".to_string())?
        .to_string();
    let end = match obj.get("end") {
        Some(Value::Null) | None => None,
        Some(Value::String(text)) => Some(text.clone()),
        Some(_) => return Err("The Calendar service returned an invalid end field.".to_string()),
    };
    let location = obj
        .get("location")
        .and_then(Value::as_str)
        .ok_or_else(|| "The Calendar service returned an event without location.".to_string())?
        .to_string();
    Ok(CalendarEvent {
        id,
        title,
        start,
        end,
        location,
    })
}

pub(crate) fn event_to_value(event: &CalendarEvent) -> Value {
    json!({
        "id": event.id,
        "title": event.title,
        "start": event.start,
        "end": event.end,
        "location": event.location,
    })
}

fn load_local_day_events(day: Date) -> Result<Vec<CalendarEvent>, String> {
    let Some(data_dir) = std::env::var_os("YUOS_DATA_DIR").filter(|v| !v.is_empty()) else {
        return Ok(Vec::new());
    };
    let db_path = PathBuf::from(data_dir).join("calendar").join("events.db");
    if !db_path.is_file() {
        return Ok(Vec::new());
    }
    let day_prefix = day.to_string();
    let script = concat!(
        "import json, sqlite3, sys, urllib.parse\n",
        "uri = 'file:' + urllib.parse.quote(sys.argv[1], safe='/') + '?mode=ro'\n",
        "conn = sqlite3.connect(uri, uri=True)\n",
        "try:\n",
        "    rows = conn.execute(\n",
        "        'SELECT id, title, start_time, end_time, location FROM events '\n",
        "        'WHERE substr(start_time, 1, 10) = ? ORDER BY start_time',\n",
        "        (sys.argv[2],),\n",
        "    ).fetchall()\n",
        "finally:\n",
        "    conn.close()\n",
        "print(json.dumps([\n",
        "    {'id': r[0], 'title': r[1], 'start': r[2], 'end': r[3], 'location': r[4] or ''}\n",
        "    for r in rows\n",
        "]))\n",
    );
    let output = std::process::Command::new("/usr/bin/python3")
        .arg("-I")
        .arg("-c")
        .arg(script)
        .arg(&db_path)
        .arg(&day_prefix)
        .output()
        .map_err(|error| format!("Failed to read local Calendar database: {error}"))?;
    if !output.status.success() {
        return Err("Failed to query local Calendar database.".to_string());
    }
    let raw: Value = serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("Invalid local Calendar database output: {error}"))?;
    parse_events(&raw)
}

#[cfg(test)]
mod tests {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/test/unit/service.rs"));
}
