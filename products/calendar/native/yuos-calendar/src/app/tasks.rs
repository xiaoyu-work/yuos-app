// SPDX-License-Identifier: GPL-3.0-only

//! The Tasks view, ported from cosmic-ext-tasks onto Calendar's VTODO store.
//! Every write goes through `service` so GUI, CLI, and MCP share one path.

use std::collections::BTreeSet;

use cosmic::iced::alignment::{Horizontal, Vertical};
use cosmic::iced::{Alignment, Length};
use cosmic::prelude::*;
use cosmic::theme::{self, spacing};
use cosmic::widget;
use serde_json::Value;
use time::OffsetDateTime;

use super::{AppModel, ContextPage, Message};
use crate::features::event::model::{Event, EventKind, TaskPriority};
use crate::features::event::state::ALERT_PRESETS_MINUTES;
use crate::features::event::view::alert_label;
use crate::shared::ids::EventId;
use crate::{fl, service};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TaskView {
    #[default]
    All,
    Today,
    Favorites,
    Completed,
    Trash,
}

impl TaskView {
    const ALL: [Self; 5] = [
        Self::All,
        Self::Today,
        Self::Favorites,
        Self::Completed,
        Self::Trash,
    ];

    fn id(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Today => "today",
            Self::Favorites => "favorites",
            Self::Completed => "completed",
            Self::Trash => "trash",
        }
    }

    fn label(self) -> String {
        match self {
            Self::All => fl!("tasks-all"),
            Self::Today => fl!("my-day"),
            Self::Favorites => fl!("favorites"),
            Self::Completed => fl!("completed"),
            Self::Trash => fl!("trash"),
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::All => "view-list-symbolic",
            Self::Today => "weather-clear-symbolic",
            Self::Favorites => "starred-symbolic",
            Self::Completed => "object-select-symbolic",
            Self::Trash => "user-trash-symbolic",
        }
    }
}

const PRIORITIES: [TaskPriority; 3] = [TaskPriority::High, TaskPriority::Normal, TaskPriority::Low];

fn priority_label(priority: TaskPriority) -> String {
    match priority {
        TaskPriority::High => fl!("priority-high"),
        TaskPriority::Normal => fl!("priority-normal"),
        TaskPriority::Low => fl!("priority-low"),
    }
}

#[derive(Debug, Default)]
pub struct TasksState {
    pub view: TaskView,
    input: String,
    parent: Option<EventId>,
    expanded: BTreeSet<EventId>,
    pub form: Option<TaskForm>,
    notes: widget::text_editor::Content,
}

#[derive(Debug)]
pub struct TaskForm {
    id: EventId,
    title: String,
    priority: TaskPriority,
    favorite: bool,
    today: bool,
    due: String,
    reminder: Option<usize>,
    reminder_options: Vec<i64>,
    reminder_labels: Vec<String>,
    tags: String,
}

#[derive(Debug, Clone)]
pub enum TaskMessage {
    View(TaskView),
    Input(String),
    Add,
    Focus,
    AddSubtask(EventId),
    CancelSubtask,
    Toggle(EventId, bool),
    Favorite(EventId, bool),
    Expand(EventId),
    Open(EventId),
    Trash(EventId),
    Restore(EventId),
    Purge(EventId),
    Title(String),
    Notes(widget::text_editor::Action),
    Priority(TaskPriority),
    FormFavorite(bool),
    FormToday(bool),
    Due(String),
    Reminder(usize),
    Tags(String),
    Save,
    Written(Result<(), String>),
    Reload,
}

pub fn input_id() -> widget::Id {
    widget::Id::new("new-task-input")
}

fn task_details(event: &Event) -> Option<&crate::features::event::model::TaskDetails> {
    match &event.kind {
        EventKind::Task(details) => Some(details),
        EventKind::Event => None,
    }
}

impl AppModel {
    fn task_write(
        &self,
        operation: &'static str,
        options: Vec<(&str, String)>,
    ) -> Task<cosmic::Action<Message>> {
        let options: service::Options = options
            .into_iter()
            .map(|(key, value)| (key.to_owned(), value))
            .collect();
        Task::perform(
            async move {
                let result =
                    tokio::task::spawn_blocking(move || service::run(operation, options)).await;
                match result {
                    Ok(value) => match value.get("error") {
                        Some(Value::String(error)) => Err(error.clone()),
                        Some(error) => Err(error.to_string()),
                        None => Ok(()),
                    },
                    Err(error) => Err(error.to_string()),
                }
            },
            |result| cosmic::action::app(Message::Tasks(TaskMessage::Written(result))),
        )
    }

    fn open_task(&mut self, id: EventId) {
        let storage = self.storage.lock().unwrap();
        let Some(event) = storage
            .get_event(id)
            .filter(|event| task_details(event).is_some())
        else {
            return;
        };
        let task = service::task_json(&storage, event);
        let text = |key: &str| task[key].as_str().unwrap_or_default().to_owned();
        let reminder = event
            .reminders
            .first()
            .map(|reminder| reminder.minutes_before);
        let mut presets: Vec<i64> = ALERT_PRESETS_MINUTES.to_vec();
        if let Some(minutes) = reminder.filter(|minutes| !presets.contains(minutes)) {
            presets.push(minutes);
        }
        let mut reminder_labels = vec![fl!("none")];
        reminder_labels.extend(presets.iter().copied().map(alert_label));
        self.tasks.notes = widget::text_editor::Content::with_text(&text("notes"));
        self.tasks.form = Some(TaskForm {
            id,
            title: event.summary.clone(),
            priority: TaskPriority::parse(&text("priority")).unwrap_or(TaskPriority::Low),
            favorite: task["favorite"] == Value::Bool(true),
            today: task["today"] == Value::Bool(true),
            due: text("due"),
            reminder: Some(
                reminder
                    .and_then(|minutes| presets.iter().position(|preset| *preset == minutes))
                    .map_or(0, |index| index + 1),
            ),
            reminder_options: presets,
            reminder_labels,
            tags: task["tags"]
                .as_array()
                .map(|tags| {
                    tags.iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .unwrap_or_default(),
        });
        drop(storage);
        self.show_context_page(ContextPage::Task);
    }

    pub(super) fn update_tasks(&mut self, message: TaskMessage) -> Task<cosmic::Action<Message>> {
        match message {
            TaskMessage::View(view) => {
                self.tasks.view = view;
                self.tasks.parent = None;
            }
            TaskMessage::Input(input) => self.tasks.input = input,
            TaskMessage::Add => {
                let title = self.tasks.input.trim().to_owned();
                if title.is_empty() {
                    return Task::none();
                }
                let mut options = vec![("title", title)];
                if let Some(parent) = self.tasks.parent.take() {
                    self.tasks.expanded.insert(parent);
                    options.push(("parent", parent.0.to_string()));
                }
                match self.tasks.view {
                    TaskView::Today => options.push(("today", "true".into())),
                    TaskView::Favorites => options.push(("favorite", "true".into())),
                    _ => {}
                }
                self.tasks.input.clear();
                return self.task_write("task_create", options);
            }
            TaskMessage::AddSubtask(id) => {
                self.tasks.parent = Some(id);
                return widget::text_input::focus(input_id());
            }
            TaskMessage::Focus => {
                return widget::text_input::focus(input_id());
            }
            TaskMessage::CancelSubtask => self.tasks.parent = None,
            TaskMessage::Toggle(id, completed) => {
                return self.task_write(
                    "task_complete",
                    vec![
                        ("id", id.0.to_string()),
                        ("completed", completed.to_string()),
                    ],
                );
            }
            TaskMessage::Favorite(id, favorite) => {
                return self.task_write(
                    "task_update",
                    vec![("id", id.0.to_string()), ("favorite", favorite.to_string())],
                );
            }
            TaskMessage::Expand(id) => {
                if !self.tasks.expanded.remove(&id) {
                    self.tasks.expanded.insert(id);
                }
            }
            TaskMessage::Open(id) => self.open_task(id),
            TaskMessage::Trash(id) => {
                if self.tasks.form.as_ref().is_some_and(|form| form.id == id) {
                    self.tasks.form = None;
                    self.core.set_show_context(false);
                }
                return self.task_write("task_delete", vec![("id", id.0.to_string())]);
            }
            TaskMessage::Restore(id) => {
                return self.task_write("task_restore", vec![("id", id.0.to_string())]);
            }
            TaskMessage::Purge(id) => {
                return self.task_write(
                    "task_delete",
                    vec![("id", id.0.to_string()), ("permanent", "true".into())],
                );
            }
            TaskMessage::Notes(action) => self.tasks.notes.perform(action),
            TaskMessage::Save => {
                let Some(form) = &self.tasks.form else {
                    return Task::none();
                };
                let mut options = vec![
                    ("id", form.id.0.to_string()),
                    ("title", form.title.clone()),
                    ("notes", self.tasks.notes.text().trim_end().to_owned()),
                    ("priority", form.priority.id().to_owned()),
                    ("favorite", form.favorite.to_string()),
                    ("today", form.today.to_string()),
                    ("tags", form.tags.clone()),
                ];
                if form.due.trim().is_empty() {
                    options.push(("clear_due", "true".into()));
                } else {
                    options.push(("due", form.due.trim().to_owned()));
                }
                let reminder = form
                    .reminder
                    .and_then(|index| index.checked_sub(1))
                    .and_then(|index| form.reminder_options.get(index));
                options.push((
                    "reminders",
                    reminder.map(i64::to_string).unwrap_or_default(),
                ));
                return self.task_write("task_update", options);
            }
            TaskMessage::Written(Ok(())) | TaskMessage::Reload => {
                let reloaded = self.storage.lock().unwrap().reload();
                if let Err(error) = reloaded {
                    return self.toast(fl!(
                        "calendar-storage-write-error",
                        error = error.to_string()
                    ));
                }
                if let Some(id) = self.tasks.form.as_ref().map(|form| form.id) {
                    let exists = self.storage.lock().unwrap().get_event(id).is_some();
                    if !exists {
                        self.tasks.form = None;
                    }
                }
            }
            TaskMessage::Written(Err(error)) => return self.toast(error),
            message => {
                let Some(form) = self.tasks.form.as_mut() else {
                    return Task::none();
                };
                match message {
                    TaskMessage::Title(title) => form.title = title,
                    TaskMessage::Priority(priority) => form.priority = priority,
                    TaskMessage::FormFavorite(favorite) => form.favorite = favorite,
                    TaskMessage::FormToday(today) => form.today = today,
                    TaskMessage::Due(due) => form.due = due,
                    TaskMessage::Reminder(index) => form.reminder = Some(index),
                    TaskMessage::Tags(tags) => form.tags = tags,
                    _ => {}
                }
            }
        }
        Task::none()
    }

    pub(super) fn tasks_view(&self) -> Element<'_, Message> {
        let space = spacing();
        let storage = self.storage.lock().unwrap();
        let view = self.tasks.view;
        let query = self.search_query.to_lowercase();
        let today = OffsetDateTime::now_local()
            .unwrap_or_else(|_| OffsetDateTime::now_utc())
            .date();
        let all: Vec<&Event> = storage
            .all_events()
            .into_iter()
            .filter(|event| task_details(event).is_some())
            .filter(|event| self.calendar_is_visible(&storage, event))
            .collect();
        let mut tasks: Vec<&Event> = all
            .iter()
            .copied()
            .filter(|event| service::in_view(event, view.id(), today))
            .filter(|event| query.is_empty() || service::matches_query(event, &query))
            .collect();
        let nested = view == TaskView::All && query.is_empty();
        if nested {
            tasks.retain(|event| {
                task_details(event)
                    .and_then(|details| details.parent)
                    .is_none_or(|parent| !all.iter().any(|task| task.id == parent))
            });
        }
        tasks.sort_by_key(|event| service::task_order(event));

        let views = widget::row::with_children(
            TaskView::ALL
                .into_iter()
                .map(|item| {
                    widget::button::icon(widget::icon::from_name(item.icon()).size(16))
                        .label(item.label())
                        .class(if item == view {
                            theme::Button::Suggested
                        } else {
                            theme::Button::Text
                        })
                        .on_press(Message::Tasks(TaskMessage::View(item)))
                        .into()
                })
                .collect::<Vec<_>>(),
        )
        .spacing(space.space_xxs)
        .apply(widget::scrollable::horizontal);

        let header = widget::row::with_capacity(2)
            .align_y(Alignment::Center)
            .spacing(space.space_s)
            .push(widget::icon::from_name(view.icon()).size(space.space_m))
            .push(widget::text::title4(view.label()).width(Length::Fill));

        let body: Element<'_, Message> = if tasks.is_empty() {
            widget::column::with_children(vec![
                widget::icon::from_name("task-past-due-symbolic")
                    .size(56)
                    .into(),
                widget::text::title3(fl!("no-tasks")).into(),
            ])
            .spacing(space.space_s)
            .align_x(Alignment::Center)
            .apply(widget::container)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Horizontal::Center)
            .align_y(Vertical::Center)
            .into()
        } else {
            let rows: Vec<Element<'_, Message>> = tasks
                .iter()
                .map(|event| self.task_tree(event, &all, view, nested, 0))
                .collect();
            widget::scrollable(widget::column::with_children(rows).spacing(space.space_xxxs))
                .height(Length::Fill)
                .into()
        };

        let mut content = widget::column::with_capacity(4)
            .push(views)
            .push(header)
            .push(body)
            .spacing(space.space_s);
        if view != TaskView::Trash && view != TaskView::Completed {
            let placeholder = match self.tasks.parent.and_then(|id| storage.get_event(id)) {
                Some(parent) => format!("{} · {}", fl!("add-sub-task"), parent.summary),
                None => fl!("add-new-task"),
            };
            let mut input = widget::row::with_capacity(3)
                .spacing(space.space_xxs)
                .align_y(Alignment::Center)
                .push(
                    widget::text_input(placeholder, &self.tasks.input)
                        .id(input_id())
                        .on_input(|value| Message::Tasks(TaskMessage::Input(value)))
                        .on_submit(|_| Message::Tasks(TaskMessage::Add))
                        .width(Length::Fill),
                );
            if self.tasks.parent.is_some() {
                input = input.push(
                    widget::button::icon(widget::icon::from_name("edit-clear-symbolic").size(16))
                        .on_press(Message::Tasks(TaskMessage::CancelSubtask)),
                );
            }
            content = content.push(
                input.push(
                    widget::button::icon(widget::icon::from_name("mail-send-symbolic").size(18))
                        .padding(space.space_xxs)
                        .class(theme::Button::Suggested)
                        .on_press(Message::Tasks(TaskMessage::Add)),
                ),
            );
        }
        content
            .max_width(800.)
            .padding([
                space.space_none,
                space.space_l,
                space.space_m,
                space.space_l,
            ])
            .apply(widget::container)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Horizontal::Center)
            .into()
    }

    fn task_tree<'a>(
        &'a self,
        event: &Event,
        all: &[&Event],
        view: TaskView,
        nested: bool,
        depth: u16,
    ) -> Element<'a, Message> {
        let space = spacing();
        let Some(details) = task_details(event) else {
            return widget::Space::new().into();
        };
        let id = event.id;
        let mut subtasks: Vec<&Event> = if nested {
            all.iter()
                .copied()
                .filter(|task| {
                    task_details(task)
                        .is_some_and(|sub| sub.parent == Some(id) && sub.deleted_at.is_none())
                })
                .collect()
        } else {
            Vec::new()
        };
        subtasks.sort_by_key(|task| service::task_order(task));
        let expanded = self.tasks.expanded.contains(&id);
        let trashed = details.deleted_at.is_some();

        let title = widget::column::with_capacity(2)
            .push(widget::text::body(event.summary.clone()))
            .push_maybe(self.task_subtitle(event, details))
            .width(Length::Fill);

        let mut row = widget::row::with_capacity(8)
            .align_y(Alignment::Center)
            .spacing(space.space_xxs)
            .padding([space.space_xxxs, space.space_s]);
        if !trashed {
            row = row.push(
                widget::checkbox(details.completed_at.is_some())
                    .on_toggle(move |value| Message::Tasks(TaskMessage::Toggle(id, value))),
            );
        }
        row = row.push(
            widget::button::custom(title)
                .class(theme::Button::Text)
                .width(Length::Fill)
                .on_press_maybe((!trashed).then_some(Message::Tasks(TaskMessage::Open(id)))),
        );
        if !subtasks.is_empty() {
            let done = subtasks
                .iter()
                .filter(|task| task_details(task).is_some_and(|sub| sub.completed_at.is_some()))
                .count();
            row = row
                .push(widget::text::caption(format!("{done}/{}", subtasks.len())))
                .push(
                    widget::button::icon(
                        widget::icon::from_name(if expanded {
                            "go-up-symbolic"
                        } else {
                            "go-down-symbolic"
                        })
                        .size(16),
                    )
                    .on_press(Message::Tasks(TaskMessage::Expand(id))),
                );
        }
        if trashed {
            row = row
                .push(
                    widget::button::icon(widget::icon::from_name("edit-undo-symbolic").size(16))
                        .tooltip(fl!("restore"))
                        .on_press(Message::Tasks(TaskMessage::Restore(id))),
                )
                .push(
                    widget::button::icon(widget::icon::from_name("edit-delete-symbolic").size(16))
                        .tooltip(fl!("delete-permanently"))
                        .on_press(Message::Tasks(TaskMessage::Purge(id))),
                );
        } else {
            let favorite = details.favorite;
            row = row
                .push(
                    widget::button::icon(
                        widget::icon::from_name(if favorite {
                            "starred-symbolic"
                        } else {
                            "non-starred-symbolic"
                        })
                        .size(16),
                    )
                    .on_press(Message::Tasks(TaskMessage::Favorite(id, !favorite))),
                )
                .push(
                    widget::button::icon(widget::icon::from_name("list-add-symbolic").size(16))
                        .tooltip(fl!("add-sub-task"))
                        .on_press(Message::Tasks(TaskMessage::AddSubtask(id))),
                )
                .push(
                    widget::button::icon(widget::icon::from_name("user-trash-symbolic").size(16))
                        .tooltip(fl!("move-to-trash"))
                        .on_press(Message::Tasks(TaskMessage::Trash(id))),
                );
        }

        let card = widget::container(row).class(theme::Container::Card);
        let mut column = widget::column::with_capacity(2)
            .push(card)
            .spacing(space.space_xxxs)
            .padding([0, 0, 0, depth * space.space_m]);
        if expanded {
            for task in subtasks {
                column = column.push(self.task_tree(task, all, view, nested, depth + 1));
            }
        }
        column.into()
    }

    fn task_subtitle<'a>(
        &'a self,
        event: &Event,
        details: &crate::features::event::model::TaskDetails,
    ) -> Option<Element<'a, Message>> {
        let mut parts = Vec::new();
        if details.today {
            parts.push(fl!("my-day"));
        }
        if let Some(due) = details.due {
            parts.push(due.date().to_string());
        }
        let priority = TaskPriority::from_ics(details.priority);
        if priority != TaskPriority::Low {
            parts.push(priority_label(priority));
        }
        parts.extend(details.tags.iter().map(|tag| format!("#{tag}")));
        if let Some(notes) = event
            .description
            .as_deref()
            .and_then(|notes| notes.lines().next())
        {
            parts.push(notes.to_owned());
        }
        (!parts.is_empty()).then(|| widget::text::caption(parts.join(" · ")).into())
    }

    pub(super) fn task_details_view(&self) -> Element<'_, Message> {
        let space = spacing();
        let Some(form) = &self.tasks.form else {
            return widget::Space::new().into();
        };
        let priority = widget::row::with_children(
            PRIORITIES
                .into_iter()
                .map(|priority| {
                    widget::button::standard(priority_label(priority))
                        .class(if priority == form.priority {
                            theme::Button::Suggested
                        } else {
                            theme::Button::Standard
                        })
                        .on_press(Message::Tasks(TaskMessage::Priority(priority)))
                        .into()
                })
                .collect::<Vec<_>>(),
        )
        .spacing(space.space_xxs);

        let section = widget::settings::section()
            .add(
                widget::text_input(fl!("title"), &form.title)
                    .on_input(|value| Message::Tasks(TaskMessage::Title(value))),
            )
            .add(
                widget::settings::item::builder(fl!("favorite")).toggler(form.favorite, |value| {
                    Message::Tasks(TaskMessage::FormFavorite(value))
                }),
            )
            .add(
                widget::settings::item::builder(fl!("my-day")).toggler(form.today, |value| {
                    Message::Tasks(TaskMessage::FormToday(value))
                }),
            )
            .add(widget::settings::item::builder(fl!("priority")).control(priority))
            .add(
                widget::settings::item::builder(fl!("due-date")).control(
                    widget::text_input("YYYY-MM-DD", &form.due)
                        .on_input(|value| Message::Tasks(TaskMessage::Due(value)))
                        .width(Length::Fixed(200.0)),
                ),
            )
            .add(
                widget::settings::item::builder(fl!("reminder")).control(widget::dropdown(
                    &form.reminder_labels,
                    form.reminder,
                    |index| Message::Tasks(TaskMessage::Reminder(index)),
                )),
            )
            .add(
                widget::settings::item::builder(fl!("tags")).control(
                    widget::text_input("", &form.tags)
                        .on_input(|value| Message::Tasks(TaskMessage::Tags(value)))
                        .width(Length::Fixed(200.0)),
                ),
            )
            .add(
                widget::text_editor::text_editor(&self.tasks.notes)
                    .placeholder(fl!("add-notes"))
                    .on_action(|action| Message::Tasks(TaskMessage::Notes(action)))
                    .height(120)
                    .padding(space.space_xxs)
                    .style(crate::features::event::view::text_input_editor_style),
            );

        let id = form.id;
        let actions = widget::row::with_capacity(3)
            .spacing(space.space_xs)
            .push(
                widget::button::standard(fl!("add-sub-task"))
                    .on_press(Message::Tasks(TaskMessage::AddSubtask(id))),
            )
            .push(
                widget::button::destructive(fl!("move-to-trash"))
                    .on_press(Message::Tasks(TaskMessage::Trash(id))),
            )
            .push(widget::Space::new().width(Length::Fill))
            .push(widget::button::suggested(fl!("save")).on_press_maybe(
                (!form.title.trim().is_empty()).then_some(Message::Tasks(TaskMessage::Save)),
            ));

        widget::column::with_capacity(2)
            .push(section)
            .push(actions)
            .spacing(space.space_m)
            .into()
    }
}
