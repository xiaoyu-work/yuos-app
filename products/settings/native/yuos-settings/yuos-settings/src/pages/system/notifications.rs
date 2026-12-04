// SPDX-License-Identifier: GPL-3.0-only

use std::borrow::Cow;

use cosmic::Task;
use cosmic::iced::Length;
use cosmic::widget::{self, button, settings};
use serde::{Deserialize, Serialize};
use slotmap::SlotMap;
use yuos_settings_page::{self as page, Section, section};

use crate::pages;
use crate::widget::text;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Preferences {
    web_enabled: bool,
    desktop_enabled: bool,
    ntfy_enabled: bool,
    web_min_severity: String,
    desktop_min_severity: String,
    ntfy_min_severity: String,
    muted_kinds: Vec<String>,
    #[serde(default)]
    dnd_start_minute_utc: Option<u16>,
    #[serde(default)]
    dnd_end_minute_utc: Option<u16>,
    critical_bypasses_dnd: bool,
    retention_days: u16,
    ntfy_server: String,
    #[serde(default)]
    ntfy_topic: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "action", rename_all = "kebab-case")]
enum Request {
    NotificationPreferencesStatus,
    NotificationPreferencesApply {
        notification_preferences: Preferences,
    },
}

#[derive(Clone, Debug)]
pub enum Message {
    Refresh,
    SetWeb(bool),
    SetDesktop(bool),
    SetNtfy(bool),
    SetCriticalBypass(bool),
    EditQuietStart(String),
    EditQuietEnd(String),
    Save,
    Completed(Result<Preferences, String>),
}

#[derive(Default)]
pub struct Page {
    confirmed: Option<Preferences>,
    draft: Option<Preferences>,
    quiet_start: Option<String>,
    quiet_end: Option<String>,
    pending: Option<Request>,
    error: Option<String>,
}

fn format_minute(minute: Option<u16>) -> String {
    minute.map_or_else(String::new, |minute| {
        format!("{:02}:{:02}", minute / 60, minute % 60)
    })
}

fn parse_minute(value: &str) -> Option<Option<u16>> {
    if value.is_empty() {
        return Some(None);
    }
    let (hour, minute) = value.split_once(':')?;
    if hour.len() != 2 || minute.len() != 2 {
        return None;
    }
    let hour = hour.parse::<u16>().ok()?;
    let minute = minute.parse::<u16>().ok()?;
    if hour > 23 || minute > 59 {
        return None;
    }
    Some(Some(hour * 60 + minute))
}

async fn request(request: Request) -> Result<Preferences, String> {
    let bytes = serde_json::to_vec(&request).map_err(|error| error.to_string())?;
    let value = yuos_sdk::yu_call_json_async_with_stdin_binary(
        "/usr/local/bin/yu",
        "notification-settings",
        "control",
        ["__system-settings", "--request-stdin"],
        &bytes,
    )
    .await
    .map_err(|error| error.to_string())?;
    let preferences: Preferences =
        serde_json::from_value(value).map_err(|error| error.to_string())?;
    if let Request::NotificationPreferencesApply {
        notification_preferences,
    } = request
        && preferences != notification_preferences
    {
        return Err("Yu OS did not confirm the requested notification preferences".into());
    }
    Ok(preferences)
}

impl page::AutoBind<pages::Message> for Page {}

impl page::Page<pages::Message> for Page {
    fn set_id(&mut self, _: page::Entity) {}

    fn info(&self) -> page::Info {
        page::Info::new("notifications", "preferences-desktop-notification-symbolic")
            .title(fl!("notifications-settings"))
            .description(fl!("notifications-settings-description"))
    }

    fn content(
        &self,
        sections: &mut SlotMap<section::Entity, Section<pages::Message>>,
    ) -> Option<page::Content> {
        let content = Section::default()
            .view::<Self>(|_, page, _| page.view().map(pages::Message::Notifications));
        Some(vec![sections.insert(content)])
    }

    fn on_enter(&mut self) -> Task<pages::Message> {
        self.update(Message::Refresh)
    }
}

impl Page {
    fn start(&mut self, action: Request) -> Task<pages::Message> {
        self.pending = Some(action.clone());
        self.error = None;
        Task::future(async move {
            pages::Message::Notifications(Message::Completed(request(action).await))
        })
    }

    fn edited_preferences(&self) -> Option<Preferences> {
        let mut preferences = self.draft.clone()?;
        let start = parse_minute(self.quiet_start.as_deref()?)?;
        let end = parse_minute(self.quiet_end.as_deref()?)?;
        if start.is_some() != end.is_some() {
            return None;
        }
        preferences.dnd_start_minute_utc = start;
        preferences.dnd_end_minute_utc = end;
        Some(preferences)
    }

    fn changed(&self) -> Option<Preferences> {
        let edited = self.edited_preferences()?;
        (self.confirmed.as_ref() != Some(&edited)).then_some(edited)
    }

    pub fn update(&mut self, message: Message) -> Task<pages::Message> {
        match message {
            Message::Refresh if self.pending.is_none() => {
                return self.start(Request::NotificationPreferencesStatus);
            }
            Message::SetWeb(value) if self.pending.is_none() => {
                if let Some(preferences) = self.draft.as_mut() {
                    preferences.web_enabled = value;
                }
            }
            Message::SetDesktop(value) if self.pending.is_none() => {
                if let Some(preferences) = self.draft.as_mut() {
                    preferences.desktop_enabled = value;
                }
            }
            Message::SetNtfy(value) if self.pending.is_none() => {
                if let Some(preferences) = self.draft.as_mut() {
                    preferences.ntfy_enabled = value;
                }
            }
            Message::SetCriticalBypass(value) if self.pending.is_none() => {
                if let Some(preferences) = self.draft.as_mut() {
                    preferences.critical_bypasses_dnd = value;
                }
            }
            Message::EditQuietStart(value) if self.pending.is_none() => {
                self.quiet_start = Some(value);
            }
            Message::EditQuietEnd(value) if self.pending.is_none() => {
                self.quiet_end = Some(value);
            }
            Message::Save if self.pending.is_none() => {
                if let Some(notification_preferences) = self.changed() {
                    return self.start(Request::NotificationPreferencesApply {
                        notification_preferences,
                    });
                }
            }
            Message::Completed(result) => {
                if let Some(action) = self.pending.take() {
                    let saving = matches!(action, Request::NotificationPreferencesApply { .. });
                    match result {
                        Ok(preferences) => {
                            self.quiet_start =
                                Some(format_minute(preferences.dnd_start_minute_utc));
                            self.quiet_end = Some(format_minute(preferences.dnd_end_minute_utc));
                            self.draft = Some(preferences.clone());
                            self.confirmed = Some(preferences);
                        }
                        Err(error) => {
                            self.error = Some(if saving {
                                fl!("notifications-save-failed", detail = error.as_str())
                            } else {
                                fl!("notifications-load-failed", detail = error.as_str())
                            });
                        }
                    }
                }
            }
            _ => {}
        }
        Task::none()
    }

    fn view(&self) -> cosmic::Element<'_, Message> {
        let ready = self.pending.is_none();
        let mut content =
            crate::widget::yuos_list_column().add(text::body(fl!("notifications-settings-help")));
        if let Some(preferences) = &self.draft {
            let start = self.quiet_start.as_deref().unwrap_or_default();
            let end = self.quiet_end.as_deref().unwrap_or_default();
            let mut start_input =
                widget::text_input("HH:MM", Cow::Borrowed(start)).width(Length::Fixed(160.0));
            let mut end_input =
                widget::text_input("HH:MM", Cow::Borrowed(end)).width(Length::Fixed(160.0));
            if ready {
                start_input = start_input.on_input(Message::EditQuietStart);
                end_input = end_input.on_input(Message::EditQuietEnd);
            }
            content = content
                .add(
                    settings::item::builder(fl!("notifications-web")).toggler_maybe(
                        preferences.web_enabled,
                        ready.then_some(|value| Message::SetWeb(value)),
                    ),
                )
                .add(
                    settings::item::builder(fl!("notifications-desktop")).toggler_maybe(
                        preferences.desktop_enabled,
                        ready.then_some(|value| Message::SetDesktop(value)),
                    ),
                )
                .add(
                    settings::item::builder(fl!("notifications-ntfy")).toggler_maybe(
                        preferences.ntfy_enabled,
                        (ready && preferences.ntfy_topic.is_some())
                            .then_some(|value| Message::SetNtfy(value)),
                    ),
                )
                .add(settings::flex_item(
                    fl!("notifications-quiet-start"),
                    start_input,
                ))
                .add(settings::flex_item(
                    fl!("notifications-quiet-end"),
                    end_input,
                ))
                .add(text::caption(fl!("notifications-quiet-time-help")))
                .add(
                    settings::item::builder(fl!("notifications-critical-bypass")).toggler_maybe(
                        preferences.critical_bypasses_dnd,
                        ready.then_some(|value| Message::SetCriticalBypass(value)),
                    ),
                );
            if preferences.ntfy_topic.is_none() {
                content = content.add(text::caption(fl!("notifications-ntfy-requires-topic")));
            }
            if self.edited_preferences().is_none() {
                content = content.add(text::caption(fl!("notifications-invalid-time")));
            }
            content = content.add(
                button::suggested(fl!("save"))
                    .on_press_maybe((ready && self.changed().is_some()).then_some(Message::Save)),
            );
        }
        if let Some(error) = &self.error {
            content = content.add(text::body(error));
        }
        if let Some(action) = &self.pending {
            content = content.add(text::caption(match action {
                Request::NotificationPreferencesStatus => fl!("notifications-loading"),
                Request::NotificationPreferencesApply { .. } => fl!("notifications-saving"),
            }));
        }
        content = content.add(
            button::standard(fl!("notifications-refresh"))
                .on_press_maybe(ready.then_some(Message::Refresh)),
        );
        content.into()
    }
}
