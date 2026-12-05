// SPDX-License-Identifier: GPL-3.0-only

//! Google Calendar REST sync using the OS-managed Google access token.

use std::collections::HashSet;
use std::time::Duration;

use reqwest::{Client, StatusCode, Url};
use serde::{de::DeserializeOwned, Deserialize};
use time::{format_description::well_known::Rfc3339, Date, Duration as TimeDuration, OffsetDateTime};
use uuid::Uuid;

use super::{Account, Calendar, Error, Provider, Snapshot};
use crate::features::{
    calendar_management::model::{CalendarKey, Source},
    event::model::{Event, EventKind, EventTime, ExternalRef, Reminder},
};
use crate::shared::ids::EventId;

const API: &str = "https://www.googleapis.com/calendar/v3/";
const MAX_PAGES: usize = 50;

pub(super) async fn sync(account: &Account) -> Result<Snapshot, Error> {
    let client = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|_| Error::Failed)?;
    let token = super::access_token(Provider::Google).await?;
    let now = OffsetDateTime::now_utc();
    let base = Url::parse(API).expect("valid Google API URL");
    let calendars: Vec<GoogleCalendar> =
        pages(&client, &token, base.join("users/me/calendarList").expect("valid URL")).await?;
    let time_min = (now - TimeDuration::days(365)).format(&Rfc3339).map_err(|_| Error::Failed)?;
    let time_max = (now + TimeDuration::days(366)).format(&Rfc3339).map_err(|_| Error::Failed)?;
    let mut snapshot = Snapshot::default();
    let mut seen_calendars = HashSet::new();
    for calendar in calendars {
        if calendar.id.is_empty() || !seen_calendars.insert(calendar.id.clone()) {
            continue;
        }
        let mut url = base.join("calendars/").expect("valid URL");
        url.path_segments_mut()
            .expect("Google URL supports path segments")
            .pop_if_empty()
            .push(&calendar.id)
            .push("events");
        url.query_pairs_mut()
            .append_pair("singleEvents", "true")
            .append_pair("orderBy", "startTime")
            .append_pair("maxResults", "250")
            .append_pair("timeMin", &time_min)
            .append_pair("timeMax", &time_max);
        let events: Vec<GoogleEvent> = pages(&client, &token, url).await?;
        let mut seen_events = HashSet::new();
        for event in events {
            if event.status.as_deref() != Some("cancelled") && seen_events.insert(event.id.clone()) {
                snapshot
                    .events
                    .push(event.into_event(account, &calendar.id, now)?);
            }
        }
        snapshot.calendars.push(Calendar {
            name: calendar.summary_override.or(calendar.summary).unwrap_or_else(|| calendar.id.clone()),
            id: calendar.id,
            sync_token: None,
        });
    }
    snapshot
        .calendars
        .sort_by(|a, b| (&a.name, &a.id).cmp(&(&b.name, &b.id)));
    Ok(snapshot)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Page<T> {
    #[serde(default = "Vec::new")]
    items: Vec<T>,
    next_page_token: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoogleCalendar {
    id: String,
    summary: Option<String>,
    summary_override: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoogleTime {
    date: Option<String>,
    date_time: Option<String>,
}

#[derive(Deserialize)]
struct GoogleReminder {
    minutes: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoogleReminders {
    #[serde(default)]
    overrides: Vec<GoogleReminder>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoogleEvent {
    id: String,
    status: Option<String>,
    summary: Option<String>,
    description: Option<String>,
    location: Option<String>,
    start: Option<GoogleTime>,
    end: Option<GoogleTime>,
    #[serde(rename = "iCalUID")]
    ical_uid: Option<String>,
    etag: Option<String>,
    reminders: Option<GoogleReminders>,
}

fn date(value: &str) -> Result<Date, Error> {
    Date::parse(value, time::macros::format_description!("[year]-[month]-[day]"))
        .map_err(|_| Error::Failed)
}

fn instant(value: &str) -> Result<OffsetDateTime, Error> {
    OffsetDateTime::parse(value, &Rfc3339).map_err(|_| Error::Failed)
}

impl GoogleEvent {
    fn into_event(
        self,
        account: &Account,
        calendar_id: &str,
        now: OffsetDateTime,
    ) -> Result<Event, Error> {
        let start = self.start.ok_or(Error::Failed)?;
        let end = self.end.ok_or(Error::Failed)?;
        let time = match (start.date, end.date, start.date_time, end.date_time) {
            (Some(start), Some(end), _, _) => {
                let (start, end) = (date(&start)?, date(&end)?);
                if end <= start {
                    return Err(Error::Failed);
                }
                EventTime::AllDay { start, end }
            }
            (_, _, Some(start), Some(end)) => {
                let (start, end) = (instant(&start)?, instant(&end)?);
                if end < start {
                    return Err(Error::Failed);
                }
                EventTime::Timed {
                    start: start.to_offset(time::UtcOffset::UTC),
                    end: end.to_offset(time::UtcOffset::UTC),
                }
            }
            _ => return Err(Error::Failed),
        };
        let id = EventId(Uuid::new_v5(
            &account.id,
            format!("{calendar_id}\n{}", self.id).as_bytes(),
        ));
        Ok(Event {
            id,
            calendar: CalendarKey::Remote {
                account_id: account.id,
                calendar_id: calendar_id.to_owned(),
            },
            kind: EventKind::Event,
            summary: self.summary.unwrap_or_default(),
            description: self.description.filter(|text| !text.is_empty()),
            location: self.location.filter(|text| !text.is_empty()),
            time,
            timezone: None,
            floating: false,
            color: None,
            rrule: None,
            repeat_before: None,
            predecessor: None,
            split_before: None,
            exdates: Vec::new(),
            rdates: Vec::new(),
            recurrence_id: None,
            series_id: None,
            ics_uid: self.ical_uid,
            attendees: Vec::new(),
            reminders: self
                .reminders
                .map(|reminders| reminders.overrides)
                .unwrap_or_default()
                .into_iter()
                .filter(|reminder| reminder.minutes >= 0)
                .map(|reminder| Reminder {
                    minutes_before: reminder.minutes,
                })
                .collect(),
            source: Source::Synced {
                provider: account.provider.clone(),
                account_id: account.id,
            },
            external: Some(ExternalRef {
                account_id: account.id,
                provider: account.provider.clone(),
                calendar_id: calendar_id.to_owned(),
                provider_event_id: self.id,
                etag: self.etag,
                last_synced: Some(now),
            }),
            created_at: now,
            updated_at: now,
            sequence: 0,
        })
    }
}

async fn pages<T: DeserializeOwned>(client: &Client, token: &str, url: Url) -> Result<Vec<T>, Error> {
    let mut entries = Vec::new();
    let mut page_token: Option<String> = None;
    for _ in 0..MAX_PAGES {
        let mut request = url.clone();
        if let Some(token) = &page_token {
            request.query_pairs_mut().append_pair("pageToken", token);
        }
        let response = client
            .get(request)
            .bearer_auth(token)
            .send()
            .await
            .map_err(|_| Error::Failed)?;
        match response.status() {
            StatusCode::OK => {}
            StatusCode::UNAUTHORIZED => return Err(Error::NeedsReauth),
            StatusCode::FORBIDDEN => return Err(Error::GoogleInsufficientScope),
            _ => return Err(Error::Failed),
        }
        let page: Page<T> = response.json().await.map_err(|_| Error::Failed)?;
        entries.extend(page.items);
        match page.next_page_token {
            Some(next) => page_token = Some(next),
            None => return Ok(entries),
        }
    }
    Err(Error::Failed)
}
