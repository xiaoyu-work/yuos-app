// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeMap;
use std::path::PathBuf;

use cosmic::iced::{Alignment, Length};
use cosmic::widget::{button, icon};
use cosmic::{Apply, Element, Task, widget};
use slotmap::{Key, SlotMap};
use yuos_settings_page::section::Entity;
use yuos_settings_page::{self as page, Content, Info, Section};

use crate::widget::text;

#[derive(Clone, Debug)]
pub struct App {
    name: String,
    icon: String,
    package: String,
    also: Vec<String>,
    removable: bool,
}

#[derive(Clone, Debug)]
pub enum Message {
    Loaded(Vec<App>),
    Uninstall(usize),
    Confirm,
    Cancel,
    Removed(String, Result<(), String>),
}

impl From<Message> for crate::app::Message {
    fn from(message: Message) -> Self {
        crate::pages::Message::InstalledApps(message).into()
    }
}

impl From<Message> for crate::pages::Message {
    fn from(message: Message) -> Self {
        crate::pages::Message::InstalledApps(message)
    }
}

pub struct Page {
    entity: page::Entity,
    apps: Option<Vec<App>>,
    confirm: Option<usize>,
    busy: Option<String>,
    error: Option<String>,
}

impl Default for Page {
    fn default() -> Self {
        Self { entity: page::Entity::null(), apps: None, confirm: None, busy: None, error: None }
    }
}

impl page::AutoBind<crate::pages::Message> for Page {}

impl page::Page<crate::pages::Message> for Page {
    fn info(&self) -> Info {
        page::Info::new("installed-apps", "preferences-applications-symbolic")
            .title(fl!("installed-apps"))
            .description(fl!("installed-apps", "description"))
    }

    fn content(&self, sections: &mut SlotMap<Entity, Section<crate::pages::Message>>) -> Option<Content> {
        Some(vec![sections.insert(list())])
    }

    fn on_enter(&mut self) -> Task<crate::pages::Message> {
        reload()
    }

    fn dialog(&self) -> Option<crate::pages::Element<'_>> {
        let app = self.apps.as_ref()?.get(self.confirm?)?;
        let mut body = fl!("installed-apps-confirm-body", name = app.name.as_str());
        if !app.also.is_empty() {
            body.push_str("\n\n");
            body.push_str(&fl!("installed-apps-also", names = app.also.join(", ")));
        }
        Some(
            widget::dialog()
                .title(fl!("installed-apps-confirm", name = app.name.as_str()))
                .icon(app_icon(&app.icon, 64))
                .body(body)
                .primary_action(button::destructive(fl!("installed-apps-uninstall")).on_press(Message::Confirm.into()))
                .secondary_action(button::standard(fl!("cancel")).on_press(Message::Cancel.into()))
                .apply(Element::from),
        )
    }

    fn set_id(&mut self, entity: page::Entity) {
        self.entity = entity;
    }
}

impl Page {
    pub fn update(&mut self, message: Message) -> Task<crate::Message> {
        match message {
            Message::Loaded(apps) => self.apps = Some(apps),
            Message::Uninstall(index) => {
                self.confirm = Some(index);
                self.error = None;
                return cosmic::task::message(crate::app::Message::Page(self.entity));
            }
            Message::Cancel => self.confirm = None,
            Message::Confirm => {
                let Some(app) = self.confirm.take().and_then(|index| self.apps.as_ref()?.get(index).cloned()) else {
                    return Task::none();
                };
                self.busy = Some(app.package.clone());
                return Task::future(async move {
                    let package = app.package.clone();
                    let result = tokio::task::spawn_blocking(move || yuos_sdk::packages::remove(&[package]))
                        .await
                        .unwrap_or_else(|error| Err(error.to_string()));
                    crate::app::Message::from(Message::Removed(app.name, result))
                });
            }
            Message::Removed(name, result) => {
                self.busy = None;
                if let Err(reason) = result {
                    self.error = Some(fl!("installed-apps-failed", name = name.as_str(), reason = reason.as_str()));
                }
                return reload().map(Into::into);
            }
        }
        Task::none()
    }
}

fn reload() -> Task<crate::pages::Message> {
    Task::future(async {
        let apps = tokio::task::spawn_blocking(load).await.unwrap_or_default();
        Message::Loaded(apps).into()
    })
}

fn app_icon(name: &str, size: u16) -> icon::Icon {
    if name.starts_with('/') {
        icon::icon(icon::from_path(PathBuf::from(name))).size(size)
    } else {
        icon::from_name(name).size(size).icon()
    }
}

fn list() -> Section<crate::pages::Message> {
    let cosmic::cosmic_theme::Spacing { space_xxs, space_xs, .. } = cosmic::theme::spacing();

    Section::default()
        .title(fl!("installed-apps"))
        .view::<Page>(move |_binder, page, _section| {
            let mut view = widget::column::with_capacity(2).spacing(space_xxs);
            if let Some(error) = &page.error {
                view = view.push(text::body(error.as_str()));
            }
            let Some(apps) = &page.apps else {
                return view.push(text::body(fl!("installed-apps-loading"))).into();
            };
            let mut section = crate::widget::yuos_section();
            for (index, app) in apps.iter().enumerate() {
                let mut row = widget::row::with_capacity(3)
                    .spacing(space_xs)
                    .align_y(Alignment::Center)
                    .push(app_icon(&app.icon, 32))
                    .push(text::body(app.name.as_str()).width(Length::Fill));
                if page.busy.as_deref() == Some(app.package.as_str()) {
                    row = row.push(text::body(fl!("installed-apps-uninstalling")));
                } else if app.removable {
                    row = row.push(
                        button::standard(fl!("installed-apps-uninstall"))
                            .on_press_maybe(page.busy.is_none().then(|| Message::Uninstall(index).into())),
                    );
                }
                section = section.add(row);
            }
            view.push(section).into()
        })
}

/// Every installed app, with or without a window, grouped by the package that
/// installed it.
fn load() -> Vec<App> {
    let locales = freedesktop_desktop_entry::get_languages_from_env();
    let mut found: Vec<(PathBuf, String, String, String)> = Vec::new();
    for entry in freedesktop_desktop_entry::Iter::new(freedesktop_desktop_entry::default_paths())
        .entries(Some(&locales))
    {
        if entry.no_display() || entry.hidden() || entry.exec().is_none() {
            continue;
        }
        let Some(name) = entry.name(&locales) else { continue };
        let icon = entry.icon().unwrap_or("application-x-executable").to_string();
        found.push((entry.path.clone(), entry.appid.clone(), name.into_owned(), icon));
    }
    let desktop = found.len();
    if let Ok(dirs) = std::fs::read_dir("/usr/lib/yuos/apps") {
        for dir in dirs.flatten() {
            let Ok(bytes) = std::fs::read(dir.path().join("app.json")) else { continue };
            let Ok(manifest) = serde_json::from_slice::<serde_json::Value>(&bytes) else { continue };
            let id = dir.file_name().to_string_lossy().into_owned();
            let name = &manifest["name"];
            let name = name.as_str()
                .or_else(|| locales.iter().find_map(|locale| name[locale.as_str()].as_str()))
                .or_else(|| name["en"].as_str())
                .map_or_else(|| id.clone(), str::to_owned);
            found.push((dir.path(), id, name, "application-x-executable".into()));
        }
    }

    let owners = yuos_sdk::packages::owners(&found.iter().map(|app| app.0.clone()).collect::<Vec<_>>());
    let mut by_package: BTreeMap<String, Vec<(String, String, String)>> = BTreeMap::new();
    for (index, (path, id, name, icon)) in found.into_iter().enumerate() {
        let Some(package) = owners.get(&path) else { continue };
        let group = by_package.entry(package.clone()).or_default();
        // Yu Apps without a window only stand in for packages with no launcher.
        if index >= desktop && !group.is_empty() {
            continue;
        }
        if !group.iter().any(|(_, existing, _)| *existing == name) {
            group.push((id, name, icon));
        }
    }
    let removable = yuos_sdk::packages::removable(&by_package.keys().cloned().collect::<Vec<_>>());
    let mut apps: Vec<App> = by_package.into_iter().map(|(package, mut group)| {
        group.sort_by_key(|(id, ..)| id.len());
        let (_, name, icon) = group.remove(0);
        App {
            name, icon,
            removable: removable.contains(&package),
            also: group.into_iter().map(|(_, name, _)| name).collect(),
            package,
        }
    }).collect();
    apps.sort_by_key(|app| app.name.to_lowercase());
    apps
}
