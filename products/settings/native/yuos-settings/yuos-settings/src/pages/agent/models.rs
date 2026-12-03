// SPDX-License-Identifier: GPL-3.0-only
//
// Local GGUF models sub-page under Agent settings. Queries and manages the
// curated local model catalog through `yuosd`'s authenticated system-settings
// channel so downloaded models land in the shared `/var/lib/yuos/` store.

use std::time::Duration;

use cosmic::iced::{Alignment, Length};
use cosmic::widget::{button, column, row, settings};
use cosmic::{Element, Task};
use serde::{Deserialize, Serialize};
use slotmap::SlotMap;
use yuos_settings_page::{self as page, Section, section};

use crate::pages;
use crate::widget::text;

const POLL_INTERVAL: Duration = Duration::from_millis(500);

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "action", rename_all = "kebab-case")]
enum Request<'a> {
    ModelsStatus,
    ModelDownload { model_id: &'a str },
    ModelRemove { model_id: &'a str },
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct EngineInfo {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub installed: bool,
    #[serde(default)]
    pub version: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct CatalogModel {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub task: String,
    #[serde(default)]
    pub quant: String,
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
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct ModelsState {
    #[serde(default)]
    pub engine: EngineInfo,
    #[serde(default)]
    pub models: Vec<CatalogModel>,
    #[serde(default)]
    pub download: DownloadStatus,
}

#[derive(Clone, Debug)]
pub enum Message {
    Refresh,
    Download(String),
    Remove(String),
    PollTick,
    Loaded(Result<ModelsState, String>),
}

#[derive(Clone, Debug, Default)]
pub struct State {
    pub data: Option<ModelsState>,
    pub busy: bool,
    pub error: Option<String>,
    was_downloading: bool,
}

impl State {
    pub fn on_enter<F>(&mut self, wrap: F) -> Task<pages::Message>
    where
        F: Fn(Message) -> pages::Message + Send + Sync + 'static,
    {
        self.busy = true;
        Task::future(async move { wrap(Message::Loaded(fetch_status().await)) })
    }

    /// Update state; returns `(task, download_just_finished)` so callers such
    /// as the Embeddings page can reload their status once a download completes.
    pub fn update<F>(&mut self, message: Message, wrap: F) -> (Task<pages::Message>, bool)
    where
        F: Fn(Message) -> pages::Message + Send + Sync + Clone + 'static,
    {
        match message {
            Message::Refresh => {
                self.busy = true;
                self.error = None;
                return (
                    Task::future(async move { wrap(Message::Loaded(fetch_status().await)) }),
                    false,
                );
            }
            Message::Download(id) => {
                if self.busy || self.is_downloading() {
                    return (Task::none(), false);
                }
                self.busy = true;
                self.error = None;
                self.was_downloading = true;
                return (
                    Task::future(async move { wrap(Message::Loaded(start_download(&id).await)) }),
                    false,
                );
            }
            Message::Remove(id) => {
                if self.busy || self.is_downloading() {
                    return (Task::none(), false);
                }
                self.busy = true;
                self.error = None;
                return (
                    Task::future(async move { wrap(Message::Loaded(remove_model(&id).await)) }),
                    false,
                );
            }
            Message::PollTick => {
                if !self.is_downloading() {
                    return (Task::none(), false);
                }
                return (
                    Task::future(async move { wrap(Message::Loaded(fetch_status().await)) }),
                    false,
                );
            }
            Message::Loaded(result) => {
                self.busy = false;
                match result {
                    Ok(state) => {
                        let still_active = state.download.active;
                        let finished = self.was_downloading && !still_active;
                        self.was_downloading = still_active;
                        self.error = state.download.error.clone();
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
                        return (Task::none(), finished);
                    }
                    Err(err) => {
                        self.was_downloading = false;
                        self.error = Some(err);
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

    pub fn model_row<'a>(&'a self, entry: &'a CatalogModel) -> Element<'a, Message> {
        let dl = self.data.as_ref().map(|d| &d.download);
        let downloading_this = dl.is_some_and(|d| d.active && d.model_id == entry.id);
        let any_busy = self.busy || self.is_downloading();

        let meta = format!("{} · {}", entry.quant, format_size(entry.size_bytes));
        let control: Element<'_, Message> = if downloading_this {
            let d = dl.expect("downloading");
            let (pct, label) = if d.phase == "engine" {
                (0.0_f32, fl!("agent-models-downloading-engine"))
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
            column::with_capacity(2)
                .spacing(4)
                .align_x(Alignment::End)
                .push(
                    cosmic::iced::widget::progress_bar(0.0..=100.0, pct)
                        .length(Length::Fixed(160.0))
                        .girth(Length::Fixed(6.0)),
                )
                .push(text::caption(label))
                .into()
        } else if entry.installed {
            let remove_btn = button::destructive(fl!("agent-models-remove"))
                .on_press_maybe((!any_busy).then(|| Message::Remove(entry.id.clone())));
            row::with_capacity(2)
                .spacing(12)
                .align_y(Alignment::Center)
                .push(text::caption(fl!("agent-models-installed")))
                .push(remove_btn)
                .into()
        } else {
            button::suggested(fl!("agent-models-download"))
                .on_press_maybe((!any_busy).then(|| Message::Download(entry.id.clone())))
                .into()
        };

        settings::item::builder(entry.name.as_str())
            .description(meta)
            .flex_control(control)
            .into()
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

pub async fn fetch_status() -> Result<ModelsState, String> {
    call_system_settings(Request::ModelsStatus).await
}

pub async fn start_download(model_id: &str) -> Result<ModelsState, String> {
    call_system_settings(Request::ModelDownload { model_id }).await
}

pub async fn remove_model(model_id: &str) -> Result<ModelsState, String> {
    call_system_settings(Request::ModelRemove { model_id }).await
}

#[derive(Clone, Debug, Default)]
pub struct Page {
    entity: page::Entity,
    state: State,
}

impl page::AutoBind<pages::Message> for Page {}

impl page::Page<pages::Message> for Page {
    fn set_id(&mut self, entity: page::Entity) {
        self.entity = entity;
    }

    fn info(&self) -> page::Info {
        page::Info::new("agent-models", "folder-download-symbolic")
            .title(fl!("agent-models"))
    }

    fn content(
        &self,
        sections: &mut SlotMap<section::Entity, Section<pages::Message>>,
    ) -> Option<page::Content> {
        let content = Section::default().view::<Self>(|_, page, _| {
            page.view().map(pages::Message::AgentModels)
        });
        Some(vec![sections.insert(content)])
    }

    fn on_enter(&mut self) -> Task<pages::Message> {
        self.state.on_enter(pages::Message::AgentModels)
    }
}

impl Page {
    pub fn update(&mut self, message: Message) -> Task<crate::Message> {
        let (task, _) = self.state.update(message, pages::Message::AgentModels);
        task.map(Into::into)
    }

    fn view(&self) -> Element<'_, Message> {
        let mut col = column::with_capacity(3).spacing(12);

        let mut section = crate::widget::yuos_section();
        if let Some(data) = &self.state.data {
            for entry in &data.models {
                section = section.add(self.state.model_row(entry));
            }
            if data.engine.installed && !data.engine.version.is_empty() {
                section = section.add(
                    settings::item::builder("llama.cpp")
                        .flex_control(text::caption(data.engine.version.as_str())),
                );
            }
        } else {
            section = section.add(text::body(fl!("agent-models-loading")));
        }
        col = col.push(section);

        if let Some(err) = &self.state.error {
            col = col.push(text::caption(err.as_str()));
        }

        col.width(Length::Fill).into()
    }
}
