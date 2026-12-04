// SPDX-License-Identifier: GPL-3.0-only

//! Declarative settings pages backed by live system state.
//!
//! Each page implements [`Spec`] and lists its rows. Toggles and choices apply
//! immediately; buttons run off the UI thread and then reload the page.

use std::marker::PhantomData;
use std::sync::Arc;

use cosmic::Task;
use cosmic::widget::{button, dropdown, settings};
use serde_json::Value;
use slotmap::SlotMap;
use yuos_settings_page::{self as page, Section, section};

use crate::pages;
use crate::shell_config;
use crate::widget::text;

type Run = Arc<dyn Fn() -> Result<String, String> + Send + Sync>;

pub enum Row {
    Heading(String),
    Info(String, String),
    Note(String),
    Toggle {
        label: String,
        value: bool,
        set: Box<dyn Fn(bool) -> Result<(), String> + Send + Sync>,
    },
    Choice {
        label: String,
        options: Vec<String>,
        selected: Option<usize>,
        set: Box<dyn Fn(usize) -> Result<(), String> + Send + Sync>,
    },
    Button {
        label: String,
        run: Run,
    },
}

impl Row {
    pub fn info(label: String, value: impl Into<String>) -> Self {
        Self::Info(label, value.into())
    }

    pub fn toggle(
        label: String,
        value: bool,
        set: impl Fn(bool) -> Result<(), String> + Send + Sync + 'static,
    ) -> Self {
        Self::Toggle {
            label,
            value,
            set: Box::new(set),
        }
    }

    pub fn choice(
        label: String,
        options: Vec<String>,
        selected: Option<usize>,
        set: impl Fn(usize) -> Result<(), String> + Send + Sync + 'static,
    ) -> Self {
        Self::Choice {
            label,
            options,
            selected,
            set: Box::new(set),
        }
    }

    pub fn button(
        label: String,
        run: impl Fn() -> Result<String, String> + Send + Sync + 'static,
    ) -> Self {
        Self::Button {
            label,
            run: Arc::new(run),
        }
    }

    /// Boolean stored in the live shell configuration.
    pub fn shell_toggle(label: String, key: &'static str, default: bool) -> Self {
        Self::toggle(label, shell_config::get_bool(key, default), move |value| {
            shell_config::set(key, Value::Bool(value))
        })
    }

    /// Choice among fixed JSON values stored in the live shell configuration.
    pub fn shell_choice(
        label: String,
        key: &'static str,
        values: Vec<Value>,
        labels: Vec<String>,
        default: Value,
    ) -> Self {
        let current = shell_config::get(key).unwrap_or(default);
        let selected = values.iter().position(|v| {
            v == &current || (v.as_f64().is_some() && v.as_f64() == current.as_f64())
        });
        Self::choice(label, labels, selected, move |index| {
            shell_config::set(key, values[index].clone())
        })
    }
}

pub trait Spec: 'static {
    const ID: &'static str;
    const ICON: &'static str;
    fn title() -> String;
    fn description() -> String;
    fn rows() -> Vec<Row>;
}

#[derive(Clone, Debug)]
pub enum Message {
    Toggle(usize, bool),
    Choose(usize, usize),
    Press(usize),
    Done(Result<String, String>),
}

pub struct Page<S: Spec> {
    rows: Vec<Row>,
    busy: bool,
    status: Option<String>,
    spec: PhantomData<S>,
}

impl<S: Spec> Default for Page<S> {
    fn default() -> Self {
        Self {
            rows: Vec::new(),
            busy: false,
            status: None,
            spec: PhantomData,
        }
    }
}

impl<S: Spec> page::AutoBind<pages::Message> for Page<S> {}

impl<S: Spec> page::Page<pages::Message> for Page<S> {
    fn info(&self) -> page::Info {
        page::Info::new(S::ID, S::ICON)
            .title(S::title())
            .description(S::description())
    }

    fn content(
        &self,
        sections: &mut SlotMap<section::Entity, Section<pages::Message>>,
    ) -> Option<page::Content> {
        let content = Section::default().view::<Self>(|_, page, _| {
            page.view()
                .map(|message| pages::Message::Extra(S::ID, message))
        });
        Some(vec![sections.insert(content)])
    }

    fn on_enter(&mut self) -> Task<pages::Message> {
        self.rows = S::rows();
        self.status = None;
        Task::none()
    }
}

impl<S: Spec> Page<S> {
    pub fn update(&mut self, message: Message) -> Task<pages::Message> {
        let result = match message {
            Message::Toggle(index, value) => match self.rows.get(index) {
                Some(Row::Toggle { set, .. }) => set(value),
                _ => return Task::none(),
            },
            Message::Choose(index, choice) => match self.rows.get(index) {
                Some(Row::Choice { set, .. }) => set(choice),
                _ => return Task::none(),
            },
            Message::Press(index) => {
                let Some(Row::Button { run, .. }) = self.rows.get(index) else {
                    return Task::none();
                };
                if self.busy {
                    return Task::none();
                }
                let run = run.clone();
                self.busy = true;
                self.status = None;
                return Task::future(async move {
                    let result = tokio::task::spawn_blocking(move || run())
                        .await
                        .unwrap_or_else(|e| Err(e.to_string()));
                    pages::Message::Extra(S::ID, Message::Done(result))
                });
            }
            Message::Done(result) => {
                self.busy = false;
                result.map(|text| {
                    if !text.is_empty() {
                        self.status = Some(text);
                    }
                })
            }
        };
        if let Err(error) = result {
            self.status = Some(error);
        }
        self.rows = S::rows();
        Task::none()
    }

    fn view(&self) -> cosmic::Element<'_, Message> {
        let mut column = crate::widget::yuos_list_column();
        for (index, row) in self.rows.iter().enumerate() {
            column = match row {
                Row::Heading(title) => column.add(text::heading(title)),
                Row::Info(label, value) => {
                    column.add(settings::item(label, text::body(value)))
                }
                Row::Note(note) => column.add(text::caption(note)),
                Row::Toggle { label, value, .. } => column.add(
                    settings::item::builder(label)
                        .toggler(*value, move |value| Message::Toggle(index, value)),
                ),
                Row::Choice {
                    label,
                    options,
                    selected,
                    ..
                } => column.add(settings::item(
                    label,
                    dropdown(options, *selected, move |choice| {
                        Message::Choose(index, choice)
                    }),
                )),
                Row::Button { label, .. } => column.add(
                    button::standard(label)
                        .on_press_maybe((!self.busy).then_some(Message::Press(index))),
                ),
            };
        }
        if let Some(status) = &self.status {
            column = column.add(text::body(status));
        }
        column.into()
    }
}
