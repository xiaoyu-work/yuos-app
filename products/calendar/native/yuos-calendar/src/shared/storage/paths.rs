use std::path::{Path, PathBuf};

use crate::shared::ids::{CalendarId, EventId};

pub fn data_dir() -> crate::Result<PathBuf> {
    yuos_sdk::app::data_dir()
        .map(|root| root.join("calendar"))
        .map_err(|error| crate::Error::Storage(error.to_string()))
}

pub fn calendar_path(root: &Path, calendar_id: &CalendarId) -> PathBuf {
    root.join("calendars")
        .join(format!("{}.json", calendar_id.0))
}

pub fn event_path(root: &Path, calendar_id: &CalendarId, event_id: &EventId) -> PathBuf {
    root.join("events")
        .join(calendar_id.0.to_string())
        .join(format!("{}.json", event_id.0))
}
