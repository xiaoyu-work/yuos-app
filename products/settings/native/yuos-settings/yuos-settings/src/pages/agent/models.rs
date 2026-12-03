// SPDX-License-Identifier: GPL-3.0-only
//
// Shared local-model download state, inline row widget, and error dialog used
// inside any Agent modality page when its provider is set to `local`.

use std::time::Duration;

use cosmic::iced::alignment::Horizontal;
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{button, column, container, row, settings, svg};
use cosmic::{Element, Task};
use serde::{Deserialize, Serialize};

use crate::pages;
use crate::widget::text;

const ALERT_ICON_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="10"/><line x1="12" y1="8" x2="12" y2="12"/><line x1="12" y1="16" x2="12.01" y2="16"/></svg>"#;

const POLL_INTERVAL: Duration = Duration::from_millis(500);

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "action", rename_all = "kebab-case")]
enum Request<'a> {
    ModelsStatus,
    ModelDownload { model_id: &'a str },
    ModelCancel,
    ModelRemove { model_id: &'a str },
}

#[derive(Clone, Debug, Deserialize)]
pub struct CatalogModel {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub size_bytes: u64,
    #[serde(default)]
    pub installed: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct DownloadStatus {
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    pub model_id: String,
    #[serde(default)]
    pub phase: String,
    #[serde(default)]
    pub downloaded_bytes: u64,
    #[serde(default)]
    pub total_bytes: u64,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub error_kind: Option<String>,
    #[serde(default)]
    pub error_id: u64,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct ModelsState {
    #[serde(default)]
    pub models: Vec<CatalogModel>,
    #[serde(default)]
    pub download: DownloadStatus,
}

#[derive(Clone, Debug)]
pub enum RetryAction {
    Download(String),
    Remove(String),
    Refresh,
}

#[derive(Clone, Debug)]
pub struct ErrorDialog {
    pub title: String,
    pub body: String,
    pub retry: Option<RetryAction>,
}

#[derive(Clone, Debug)]
pub enum Op {
    Load,
    Poll,
    Download(String),
    Cancel,
    Remove(String),
}

#[derive(Clone, Debug)]
pub enum Message {
    Refresh,
    Download(String),
    Cancel,
    Remove(String),
    PollTick,
    Loaded(Op, Result<ModelsState, String>),
    DismissDialog,
    RetryError,
}

#[derive(Clone, Debug, Default)]
pub struct State {
    pub data: Option<ModelsState>,
    pub busy: bool,
    pub load_error: bool,
    pub dialog: Option<ErrorDialog>,
    was_downloading: bool,
    seen_error_id: u64,
}

impl State {
    pub fn ensure_loaded<F>(&mut self, wrap: F) -> Task<pages::Message>
    where
        F: Fn(Message) -> pages::Message + Send + Sync + 'static,
    {
        if self.busy || self.data.is_some() {
            return Task::none();
        }
        self.busy = true;
        self.load_error = false;
        Task::future(async move { wrap(Message::Loaded(Op::Load, fetch_status().await)) })
    }

    pub fn update<F>(&mut self, message: Message, wrap: F) -> (Task<pages::Message>, bool)
    where
        F: Fn(Message) -> pages::Message + Send + Sync + Clone + 'static,
    {
        match message {
            Message::Refresh => {
                self.busy = true;
                self.load_error = false;
                return (
                    Task::future(
                        async move { wrap(Message::Loaded(Op::Load, fetch_status().await)) },
                    ),
                    false,
                );
            }
            Message::Download(id) => {
                if self.busy || self.is_downloading() {
                    return (Task::none(), false);
                }
                self.busy = true;
                self.dialog = None;
                self.was_downloading = true;
                let op = Op::Download(id.clone());
                return (
                    Task::future(
                        async move { wrap(Message::Loaded(op, start_download(&id).await)) },
                    ),
                    false,
                );
            }
            Message::Cancel => {
                if self.busy || !self.is_downloading() {
                    return (Task::none(), false);
                }
                self.busy = true;
                self.was_downloading = false;
                return (
                    Task::future(async move {
                        wrap(Message::Loaded(Op::Cancel, cancel_download().await))
                    }),
                    false,
                );
            }
            Message::Remove(id) => {
                if self.busy || self.is_downloading() {
                    return (Task::none(), false);
                }
                self.busy = true;
                self.dialog = None;
                let op = Op::Remove(id.clone());
                return (
                    Task::future(async move { wrap(Message::Loaded(op, remove_model(&id).await)) }),
                    false,
                );
            }
            Message::PollTick => {
                if !self.is_downloading() {
                    return (Task::none(), false);
                }
                return (
                    Task::future(
                        async move { wrap(Message::Loaded(Op::Poll, fetch_status().await)) },
                    ),
                    false,
                );
            }
            Message::DismissDialog => {
                self.dialog = None;
            }
            Message::RetryError => {
                let retry = self.dialog.take().and_then(|d| d.retry);
                return match retry {
                    Some(RetryAction::Download(id)) => self.update(Message::Download(id), wrap),
                    Some(RetryAction::Remove(id)) => self.update(Message::Remove(id), wrap),
                    Some(RetryAction::Refresh) => self.update(Message::Refresh, wrap),
                    None => (Task::none(), false),
                };
            }
            Message::Loaded(op, result) => {
                self.busy = false;
                match result {
                    Ok(state) => {
                        self.load_error = false;
                        let still_active = state.download.active;
                        let changed = (self.was_downloading && !still_active)
                            || matches!(op, Op::Remove(_));
                        self.was_downloading = still_active;

                        if matches!(op, Op::Load) {
                            self.seen_error_id = state.download.error_id;
                        } else if !still_active
                            && state.download.error.is_some()
                            && state.download.error_id > self.seen_error_id
                        {
                            self.seen_error_id = state.download.error_id;
                            let model_id = state.download.model_id.clone();
                            self.dialog = Some(ErrorDialog {
                                title: fl!("agent-models-error-title"),
                                body: error_summary(state.download.error_kind.as_deref()),
                                retry: (!model_id.is_empty())
                                    .then_some(RetryAction::Download(model_id)),
                            });
                        }

                        self.data = Some(state);
                        if still_active {
                            return (
                                Task::future(async move {
                                    tokio::time::sleep(POLL_INTERVAL).await;
                                    wrap(Message::PollTick)
                                }),
                                false,
                            );
                        }
                        return (Task::none(), changed);
                    }
                    Err(_) => {
                        self.was_downloading = false;
                        match op {
                            Op::Load => {
                                self.load_error = true;
                            }
                            Op::Download(id) => {
                                self.dialog = Some(ErrorDialog {
                                    title: fl!("agent-models-error-title"),
                                    body: fl!("agent-models-error-unknown"),
                                    retry: Some(RetryAction::Download(id)),
                                });
                            }
                            Op::Remove(id) => {
                                self.dialog = Some(ErrorDialog {
                                    title: fl!("agent-models-remove-error-title"),
                                    body: fl!("agent-models-error-unknown"),
                                    retry: Some(RetryAction::Remove(id)),
                                });
                            }
                            Op::Cancel | Op::Poll => {
                                self.dialog = Some(ErrorDialog {
                                    title: fl!("agent-models-error-title"),
                                    body: fl!("agent-models-error-unknown"),
                                    retry: Some(RetryAction::Refresh),
                                });
                            }
                        }
                    }
                }
            }
        }
        (Task::none(), false)
    }

    pub fn is_downloading(&self) -> bool {
        self.data.as_ref().is_some_and(|d| d.download.active)
    }

    pub fn model(&self, id: &str) -> Option<&CatalogModel> {
        self.data
            .as_ref()?
            .models
            .iter()
            .find(|entry| entry.id == id)
    }

    pub fn is_model_installed(&self, id: &str) -> bool {
        self.model(id).is_some_and(|m| m.installed)
    }

    pub fn dialog<F>(&self, wrap: F) -> Option<Element<'_, pages::Message>>
    where
        F: Fn(Message) -> pages::Message + 'static,
    {
        let err = self.dialog.as_ref()?;

        let badge = container(
            svg(svg::Handle::from_memory(ALERT_ICON_SVG))
                .width(Length::Fixed(22.0))
                .height(Length::Fixed(22.0))
                .class(crate::theme::danger_icon()),
        )
        .width(Length::Fixed(44.0))
        .height(Length::Fixed(44.0))
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .class(crate::theme::dialog_danger_badge());

        let title = text::heading(err.title.as_str())
            .size(16.0)
            .align_x(Horizontal::Center)
            .width(Length::Fill);

        let body = text::body(err.body.as_str())
            .size(13.0)
            .line_height(cosmic::iced::widget::text::LineHeight::Relative(1.45))
            .align_x(Horizontal::Center)
            .width(Length::Fill)
            .class(crate::theme::secondary_text());

        let close_btn = dialog_action_button(
            fl!("close"),
            crate::theme::secondary_button(),
            Some(Message::DismissDialog),
        );

        let actions: Element<'_, Message> = if err.retry.is_some() {
            let retry_btn = dialog_action_button(
                fl!("agent-models-retry"),
                crate::theme::primary_button(),
                Some(Message::RetryError),
            );
            row::with_capacity(2)
                .spacing(10)
                .width(Length::Fill)
                .push(close_btn)
                .push(retry_btn)
                .into()
        } else {
            row::with_capacity(1)
                .width(Length::Fill)
                .push(close_btn)
                .into()
        };

        let card = container(
            column::with_capacity(4)
                .align_x(Alignment::Center)
                .spacing(0)
                .push(badge)
                .push(container(title).padding([14, 0, 6, 0]).width(Length::Fill))
                .push(container(body).padding([0, 4, 22, 4]).width(Length::Fill))
                .push(actions),
        )
        .width(Length::Fixed(340.0))
        .padding([24, 22, 20, 22])
        .class(crate::theme::dialog_card());

        let scrim = container(card)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .class(crate::theme::dialog_scrim());

        Some(Element::from(scrim).map(wrap))
    }

    pub fn inline_row<'a>(&'a self, model_id: &str) -> Option<Element<'a, Message>> {
        if let Some(entry) = self.model(model_id) {
            return Some(self.model_row(entry));
        }
        if self.load_error {
            let retry_btn = compact_button(
                fl!("agent-models-retry"),
                crate::theme::secondary_button(),
                (!self.busy).then_some(Message::Refresh),
            );
            return Some(
                settings::item::builder(fl!("agent-models-load-failed"))
                    .flex_control(retry_btn)
                    .into(),
            );
        }
        if self.busy {
            return Some(
                settings::item::builder(fl!("agent-models-loading"))
                    .flex_control(text::caption(""))
                    .into(),
            );
        }
        None
    }

    fn model_row<'a>(&'a self, entry: &'a CatalogModel) -> Element<'a, Message> {
        let dl = self.data.as_ref().map(|d| &d.download);
        let downloading_this = dl.is_some_and(|d| d.active && d.model_id == entry.id);
        let any_busy = self.busy || self.is_downloading();

        let control: Element<'_, Message> = if downloading_this {
            let d = dl.expect("downloading");
            let (pct, label) = if d.phase == "engine" {
                (0.0_f32, fl!("agent-models-preparing"))
            } else if d.total_bytes > 0 {
                let ratio = (d.downloaded_bytes as f64 / d.total_bytes as f64).clamp(0.0, 1.0);
                let pct = (ratio * 100.0) as f32;
                (
                    pct,
                    format!(
                        "{:.0}% · {} / {}",
                        pct,
                        format_size(d.downloaded_bytes),
                        format_size(d.total_bytes)
                    ),
                )
            } else {
                (0.0_f32, fl!("agent-models-downloading"))
            };
            let progress = column::with_capacity(2)
                .spacing(5)
                .align_x(Alignment::End)
                .push(
                    cosmic::iced::widget::progress_bar(0.0..=100.0, pct)
                        .length(Length::Fixed(140.0))
                        .girth(Length::Fixed(6.0))
                        .class(crate::theme::progress_bar_style()),
                )
                .push(text::caption(label).class(crate::theme::secondary_text()));
            let cancel_btn = compact_button(
                fl!("cancel"),
                crate::theme::secondary_button(),
                (!self.busy).then_some(Message::Cancel),
            );
            row::with_capacity(2)
                .spacing(10)
                .align_y(Alignment::Center)
                .push(progress)
                .push(cancel_btn)
                .into()
        } else if entry.installed {
            let remove_btn = compact_button(
                fl!("agent-models-remove"),
                crate::theme::danger_soft_button(),
                (!any_busy).then(|| Message::Remove(entry.id.clone())),
            );
            row::with_capacity(2)
                .spacing(12)
                .align_y(Alignment::Center)
                .push(text::caption(fl!("agent-models-installed")).class(crate::theme::secondary_text()))
                .push(remove_btn)
                .into()
        } else {
            compact_button(
                fl!("agent-models-download"),
                crate::theme::primary_button(),
                (!any_busy).then(|| Message::Download(entry.id.clone())),
            )
            .into()
        };

        settings::item::builder(entry.name.as_str())
            .description(format_size(entry.size_bytes))
            .flex_control(control)
            .into()
    }
}

fn dialog_action_button<'a>(
    label: String,
    style: cosmic::theme::Button,
    on_press: Option<Message>,
) -> Element<'a, Message> {
    let mut btn = button::custom(
        container(text::heading(label).size(13.0))
            .width(Length::Fill)
            .height(Length::Fixed(36.0))
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .width(Length::FillPortion(1))
    .padding(0)
    .class(style);
    if let Some(msg) = on_press {
        btn = btn.on_press(msg);
    }
    btn.into()
}

fn compact_button<'a>(
    label: String,
    style: cosmic::theme::Button,
    on_press: Option<Message>,
) -> Element<'a, Message> {
    let mut btn = button::custom(
        container(text::heading(label).size(12.5))
            .padding([6, 14])
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .padding(0)
    .class(style);
    if let Some(msg) = on_press {
        btn = btn.on_press(msg);
    }
    btn.into()
}

fn error_summary(kind: Option<&str>) -> String {
    match kind {
        Some("network") => fl!("agent-models-error-network"),
        Some("http") => fl!("agent-models-error-http"),
        Some("checksum") => fl!("agent-models-error-checksum"),
        Some("disk") => fl!("agent-models-error-disk"),
        _ => fl!("agent-models-error-unknown"),
    }
}

fn format_size(bytes: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = MB * 1024.0;
    if bytes as f64 >= GB {
        format!("{:.1} GB", bytes as f64 / GB)
    } else {
        format!("{:.0} MB", (bytes as f64 / MB).round())
    }
}

async fn call_system_settings(request: Request<'_>) -> Result<ModelsState, String> {
    let bytes = serde_json::to_vec(&request).map_err(|e| e.to_string())?;
    let value = yuos_sdk::yu_call_json_async_with_stdin_binary(
        "/usr/local/bin/yu",
        "model-settings",
        "control",
        ["__system-settings", "--request-stdin"],
        &bytes,
    )
    .await
    .map_err(|e| e.to_string())?;
    serde_json::from_value(value).map_err(|e| format!("invalid models response: {e}"))
}

async fn fetch_status() -> Result<ModelsState, String> {
    call_system_settings(Request::ModelsStatus).await
}

async fn start_download(model_id: &str) -> Result<ModelsState, String> {
    call_system_settings(Request::ModelDownload { model_id }).await
}

async fn cancel_download() -> Result<ModelsState, String> {
    call_system_settings(Request::ModelCancel).await
}

async fn remove_model(model_id: &str) -> Result<ModelsState, String> {
    call_system_settings(Request::ModelRemove { model_id }).await
}
