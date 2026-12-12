// SPDX-License-Identifier: GPL-3.0-only

use std::num::NonZeroU16;

use cosmic::{
    Apply, Element, Task,
    iced::{Alignment, Length},
    widget::{container, row, settings, slider},
};
use serde::{Deserialize, Serialize};
use slotmap::SlotMap;
use tracing::error;
use yuos_settings_page::{self as page, Section, section};

use crate::{
    owner_config::{self as cosmic_config, ConfigGet, ConfigSet},
    widget::text,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct DesktopConfig {
    pub grid_spacing: NonZeroU16,
    pub icon_size: NonZeroU16,
    pub show_content: bool,
    pub show_mounted_drives: bool,
    pub show_trash: bool,
}

impl Default for DesktopConfig {
    fn default() -> Self {
        Self {
            grid_spacing: NonZeroU16::new(100).unwrap(),
            icon_size: NonZeroU16::new(75).unwrap(),
            show_content: true,
            show_mounted_drives: false,
            show_trash: false,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Message {
    ShowContent(bool),
    ShowMountedDrives(bool),
    ShowTrash(bool),
    SetIconSize(u16),
    SetGridSpacing(u16),
}

pub struct Page {
    config: Option<cosmic_config::Config>,
    desktop: DesktopConfig,
}

impl Default for Page {
    fn default() -> Self {
        let config = cosmic_config::Config::new("com.yuos.Files", 1).ok();
        let desktop = config
            .as_ref()
            .and_then(|cfg| cfg.get("desktop").ok())
            .unwrap_or_default();
        Self { config, desktop }
    }
}

impl page::AutoBind<crate::pages::Message> for Page {}

impl page::Page<crate::pages::Message> for Page {
    fn info(&self) -> page::Info {
        page::Info::new("desktop-icons", "preferences-desktop-symbolic")
            .title(fl!("desktop-icons"))
            .description(fl!("desktop-icons-description"))
    }

    fn content(
        &self,
        sections: &mut SlotMap<section::Entity, Section<crate::pages::Message>>,
    ) -> Option<page::Content> {
        Some(vec![
            sections.insert(show_on_desktop()),
            sections.insert(icon_size_and_spacing()),
        ])
    }

    fn on_enter(&mut self) -> Task<crate::pages::Message> {
        if let Some(cfg) = &self.config
            && let Ok(desktop) = cfg.get("desktop")
        {
            self.desktop = desktop;
        }
        Task::none()
    }
}

impl Page {
    fn save(&self) {
        if let Some(cfg) = &self.config
            && let Err(err) = cfg.set("desktop", &self.desktop)
        {
            error!(?err, "Failed to write com.yuos.Files desktop config");
        }
    }

    pub fn update(&mut self, message: Message) -> Task<crate::app::Message> {
        match message {
            Message::ShowContent(v) => self.desktop.show_content = v,
            Message::ShowMountedDrives(v) => self.desktop.show_mounted_drives = v,
            Message::ShowTrash(v) => self.desktop.show_trash = v,
            Message::SetIconSize(v) => {
                if let Some(size) = NonZeroU16::new(v) {
                    self.desktop.icon_size = size;
                }
            }
            Message::SetGridSpacing(v) => {
                if let Some(spacing) = NonZeroU16::new(v) {
                    self.desktop.grid_spacing = spacing;
                }
            }
        }
        self.save();
        Task::none()
    }
}

fn show_on_desktop() -> Section<crate::pages::Message> {
    crate::slab!(descriptions {
        folder_content = fl!("desktop-icons-folder-content");
        mounted_drives = fl!("desktop-icons-mounted-drives");
        trash = fl!("desktop-icons-trash");
    });

    Section::default()
        .title(fl!("desktop-icons-show"))
        .descriptions(descriptions)
        .view::<Page>(move |_binder, page, section| {
            let d = &section.descriptions;
            crate::widget::yuos_section()
                .title(&section.title)
                .add(
                    settings::item::builder(&d[folder_content])
                        .toggler(page.desktop.show_content, Message::ShowContent),
                )
                .add(
                    settings::item::builder(&d[mounted_drives])
                        .toggler(page.desktop.show_mounted_drives, Message::ShowMountedDrives),
                )
                .add(
                    settings::item::builder(&d[trash])
                        .toggler(page.desktop.show_trash, Message::ShowTrash),
                )
                .apply(Element::from)
                .map(crate::pages::Message::DesktopIcons)
        })
}

fn percent_slider(value: u16, on_change: fn(u16) -> Message) -> Element<'static, Message> {
    row::with_capacity(2)
        .align_y(Alignment::Center)
        .spacing(10)
        .width(Length::Fill)
        .push(
            text::body(format!("{value}%"))
                .width(Length::Fixed(46.0))
                .align_x(Alignment::End),
        )
        .push(
            slider(50..=500, value, on_change)
                .step(25u16)
                .width(Length::Fill)
                .apply(container)
                .max_width(240),
        )
        .into()
}

fn icon_size_and_spacing() -> Section<crate::pages::Message> {
    crate::slab!(descriptions {
        icon_size = fl!("desktop-icons-size");
        grid_spacing = fl!("desktop-icons-grid-spacing");
    });

    Section::default()
        .title(fl!("desktop-icons-size-spacing"))
        .descriptions(descriptions)
        .view::<Page>(move |_binder, page, section| {
            let d = &section.descriptions;
            crate::widget::yuos_section()
                .title(&section.title)
                .add(
                    settings::item::builder(&d[icon_size]).flex_control(percent_slider(
                        page.desktop.icon_size.get(),
                        Message::SetIconSize,
                    )),
                )
                .add(
                    settings::item::builder(&d[grid_spacing]).flex_control(percent_slider(
                        page.desktop.grid_spacing.get(),
                        Message::SetGridSpacing,
                    )),
                )
                .apply(Element::from)
                .map(crate::pages::Message::DesktopIcons)
        })
}
