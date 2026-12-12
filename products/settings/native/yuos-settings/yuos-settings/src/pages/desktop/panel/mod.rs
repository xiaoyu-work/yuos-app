use std::collections::HashMap;
use std::time::Duration;

use cosmic::{
    Apply, Element, Task,
    cosmic_config::CosmicConfigEntry,
    iced::{Alignment, Length},
    surface,
    widget::{button, container, dropdown, row, settings, slider, space},
};
use cosmic_panel_config::CosmicPanelConfig;
use yuos_settings_page::{self as page, Section, section};
use slotmap::SlotMap;

use crate::display_settings::PanelSettings;
use crate::widget::text;

use self::inner::{PageInner, PanelPage};

pub mod applets_inner;
pub mod inner;

pub struct Page {
    inner: PageInner,
    bar: PanelSettings,
    opacity_pending: bool,
    styles: Vec<String>,
    positions: Vec<String>,
    alignments: Vec<String>,
    icon_sizes: Vec<String>,
    appearances: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Message(pub inner::Message);

fn sync_bar_task(bar: PanelSettings, close_popup: bool) -> Task<crate::app::Message> {
    Task::future(async move {
        crate::display_settings::sync_panel_settings(bar).await;
        if close_popup {
            crate::app::Message::Surface(surface::Action::DestroyPopup(
                cosmic::iced::window::Id::RESERVED,
            ))
        } else {
            crate::app::Message::None
        }
    })
}

impl Page {
    pub fn update(&mut self, message: Message) -> Task<crate::app::Message> {
        match message.0 {
            inner::Message::Surface(a) => cosmic::task::message(crate::app::Message::Surface(a)),
            inner::Message::PanelAnchor(i) => {
                if let Some(&pos) = ["top", "bottom", "left", "right"].get(i) {
                    self.bar.position = pos.to_string();
                    return sync_bar_task(self.bar.clone(), true);
                }
                Task::none()
            }
            inner::Message::PanelFloating(i) => {
                self.bar.floating = i == 0;
                sync_bar_task(self.bar.clone(), true)
            }
            inner::Message::PanelEdgeGap(px) => {
                let clamped = px.clamp(0, 24);
                if self.bar.edge_gap != clamped {
                    self.bar.edge_gap = clamped;
                    return sync_bar_task(self.bar.clone(), false);
                }
                Task::none()
            }
            inner::Message::PanelMagnify(enabled) => {
                self.bar.magnify = enabled;
                sync_bar_task(self.bar.clone(), false)
            }
            inner::Message::PanelLiveIsland(enabled) => {
                self.bar.live_island = enabled;
                sync_bar_task(self.bar.clone(), false)
            }
            inner::Message::PanelLiquidGlass(enabled) => {
                self.bar.liquid_glass = enabled;
                sync_bar_task(self.bar.clone(), false)
            }
            inner::Message::PanelGenie(enabled) => {
                self.bar.genie = enabled;
                sync_bar_task(self.bar.clone(), false)
            }
            inner::Message::DockWidgets(enabled) => {
                self.bar.dock_widgets = enabled;
                sync_bar_task(self.bar.clone(), false)
            }
            inner::Message::ToggleDockWidget(id, enabled) => {
                if enabled {
                    if !self.bar.dock_widget_items.iter().any(|x| x == id) {
                        self.bar.dock_widget_items.push(id.to_string());
                    }
                } else {
                    self.bar.dock_widget_items.retain(|x| x != id);
                }
                sync_bar_task(self.bar.clone(), false)
            }
            inner::Message::PanelAlignment(i) => {
                self.bar.alignment = if i == 1 { "center" } else { "left" }.to_string();
                sync_bar_task(self.bar.clone(), true)
            }
            inner::Message::AutoHidePanel(enabled) => {
                self.bar.auto_hide = enabled;
                sync_bar_task(self.bar.clone(), false)
            }
            inner::Message::ShowAllDisplays(enabled) => {
                self.bar.show_all_displays = enabled;
                sync_bar_task(self.bar.clone(), false)
            }
            inner::Message::PanelHeight(px) => {
                let clamped = px.clamp(36, 64);
                if self.bar.height != clamped {
                    self.bar.height = clamped;
                    return sync_bar_task(self.bar.clone(), false);
                }
                Task::none()
            }
            inner::Message::PanelIconSize(i) => {
                if let Some(&sz) = ["small", "medium", "large"].get(i) {
                    self.bar.icon_size = sz.to_string();
                    return sync_bar_task(self.bar.clone(), true);
                }
                Task::none()
            }
            inner::Message::Appearance(i) => {
                self.bar.appearance = if i == 1 { "dark" } else { "light" }.to_string();
                sync_bar_task(self.bar.clone(), true)
            }
            inner::Message::OpacityRequest(opacity) => {
                self.bar.opacity = opacity.clamp(0.5, 1.0);
                if self.opacity_pending {
                    return Task::none();
                }
                self.opacity_pending = true;
                Task::future(async move {
                    tokio::time::sleep(Duration::from_millis(80)).await;
                    crate::app::Message::PageMessage(crate::pages::Message::Panel(Message(
                        inner::Message::OpacityApply,
                    )))
                })
            }
            inner::Message::OpacityApply => {
                self.opacity_pending = false;
                sync_bar_task(self.bar.clone(), false)
            }
            inner::Message::ShowAgent(v) => {
                self.bar.show_agent = v;
                sync_bar_task(self.bar.clone(), false)
            }
            inner::Message::ShowMedia(v) => {
                self.bar.show_media = v;
                sync_bar_task(self.bar.clone(), false)
            }
            inner::Message::ShowBadges(v) => {
                self.bar.show_badges = v;
                sync_bar_task(self.bar.clone(), false)
            }
            inner::Message::ShowSeconds(v) => {
                self.bar.show_seconds = v;
                sync_bar_task(self.bar.clone(), false)
            }
            inner::Message::ShowDate(v) => {
                self.bar.show_date = v;
                sync_bar_task(self.bar.clone(), false)
            }
            inner::Message::ShowBatteryPercent(v) => {
                self.bar.show_battery_percent = v;
                sync_bar_task(self.bar.clone(), false)
            }
            inner::Message::ResetPanel | inner::Message::FullReset => {
                self.bar = PanelSettings::default();
                sync_bar_task(self.bar.clone(), true)
            }
            other => self
                .inner
                .update(other)
                .map(Message)
                .map(crate::pages::Message::Panel)
                .map(crate::app::Message::PageMessage),
        }
    }
}

impl page::AutoBind<crate::pages::Message> for Page {
    fn sub_pages(page: page::Insert<crate::pages::Message>) -> page::Insert<crate::pages::Message> {
        page.sub_page::<applets_inner::Page>()
    }
}

impl PanelPage for Page {
    fn inner(&self) -> &PageInner {
        &self.inner
    }

    fn inner_mut(&mut self) -> &mut PageInner {
        &mut self.inner
    }

    fn autohide_label(&self) -> String {
        fl!("panel-behavior-and-position", "autohide")
    }

    fn gap_label(&self) -> String {
        fl!("panel-style", "anchor-gap")
    }

    fn extend_label(&self) -> String {
        fl!("panel-style", "extend")
    }

    fn configure_applets_label(&self) -> String {
        fl!("panel-applets", "desc")
    }

    fn applets_page_id(&self) -> &'static str {
        "panel_applets"
    }
}

impl Default for Page {
    fn default() -> Self {
        let config_helper = crate::owner_config::panel("Panel").ok();
        let panel_config = config_helper
            .as_ref()
            .map(|h| match CosmicPanelConfig::get_entry(h) {
                Ok(c) => c,
                Err((_, c)) => c,
            })
            .unwrap_or_default();
        let bar = crate::display_settings::read_panel_settings_sync();
        Self {
            inner: PageInner {
                config_helper,
                panel_config: Some(panel_config),
                outputs_map: HashMap::new(),
                ..Default::default()
            },
            bar,
            opacity_pending: false,
            styles: vec![
                fl!("panel-layout", "floating-dock"),
                fl!("panel-layout", "full-width"),
            ],
            positions: vec![
                fl!("panel-top"),
                fl!("panel-bottom"),
                fl!("panel-left"),
                fl!("panel-right"),
            ],
            alignments: vec![
                fl!("panel-alignment", "left"),
                fl!("panel-alignment", "center"),
            ],
            icon_sizes: vec![
                fl!("small"),
                fl!("panel-icon-size", "medium"),
                fl!("large"),
            ],
            appearances: vec![
                fl!("panel-appearance", "light"),
                fl!("panel-appearance", "dark"),
            ],
        }
    }
}

fn behavior_section() -> Section<crate::pages::Message> {
    crate::slab!(descriptions {
        layout = fl!("panel-behavior-and-position", "layout");
        position = fl!("panel-behavior-and-position", "position");
        alignment = fl!("panel-behavior-and-position", "alignment");
        autohide = fl!("panel-behavior-and-position", "autohide");
        all_displays = fl!("panel-behavior-and-position", "all-displays");
    });

    Section::default()
        .title(fl!("panel-behavior-and-position"))
        .descriptions(descriptions)
        .view::<Page>(move |_binder, page, section| {
            let d = &section.descriptions;
            let style_idx = usize::from(!page.bar.floating);
            let pos_idx = match page.bar.position.as_str() {
                "bottom" => 1,
                "left" => 2,
                "right" => 3,
                _ => 0,
            };
            let align_idx = usize::from(page.bar.alignment == "center");
            let mut sec = crate::widget::yuos_section()
                .title(&section.title)
                .add(settings::item(
                    &d[layout],
                    dropdown::popup_dropdown(
                        page.styles.as_slice(),
                        Some(style_idx),
                        inner::Message::PanelFloating,
                        cosmic::iced::window::Id::RESERVED,
                        inner::Message::Surface,
                        |a| {
                            crate::app::Message::PageMessage(crate::pages::Message::Panel(
                                Message(a),
                            ))
                        },
                    ),
                ))
                .add(settings::item(
                    &d[position],
                    dropdown::popup_dropdown(
                        page.positions.as_slice(),
                        Some(pos_idx),
                        inner::Message::PanelAnchor,
                        cosmic::iced::window::Id::RESERVED,
                        inner::Message::Surface,
                        |a| {
                            crate::app::Message::PageMessage(crate::pages::Message::Panel(
                                Message(a),
                            ))
                        },
                    ),
                ));
            if !page.bar.floating {
                sec = sec.add(settings::item(
                    &d[alignment],
                    dropdown::popup_dropdown(
                        page.alignments.as_slice(),
                        Some(align_idx),
                        inner::Message::PanelAlignment,
                        cosmic::iced::window::Id::RESERVED,
                        inner::Message::Surface,
                        |a| {
                            crate::app::Message::PageMessage(crate::pages::Message::Panel(
                                Message(a),
                            ))
                        },
                    ),
                ));
            }
            sec.add(
                settings::item::builder(&d[autohide])
                    .toggler(page.bar.auto_hide, inner::Message::AutoHidePanel),
            )
            .add(
                settings::item::builder(&d[all_displays])
                    .toggler(page.bar.show_all_displays, inner::Message::ShowAllDisplays),
            )
            .apply(Element::from)
            .map(|m| crate::pages::Message::Panel(Message(m)))
        })
}

fn size_and_appearance_section() -> Section<crate::pages::Message> {
    crate::slab!(descriptions {
        height = fl!("panel-style", "height");
        edge_gap = fl!("panel-style", "edge-gap");
        icon_size = fl!("panel-style", "icon-size");
        liquid_glass = fl!("panel-style", "liquid-glass");
        magnify = fl!("panel-style", "magnify");
        genie = fl!("panel-style", "genie");
        live_island = fl!("panel-style", "live-island");
        appearance = fl!("panel-style", "appearance");
        opacity = fl!("panel-style", "background-opacity");
    });

    Section::default()
        .title(fl!("panel-style"))
        .descriptions(descriptions)
        .view::<Page>(move |_binder, page, section| {
            let d = &section.descriptions;
            let icon_idx = match page.bar.icon_size.as_str() {
                "small" => 0,
                "large" => 2,
                _ => 1,
            };
            let appearance_idx = usize::from(page.bar.appearance == "dark");
            let height_px = page.bar.height;
            let edge_gap_px = page.bar.edge_gap;
            let opacity_pct = (page.bar.opacity * 100.0).round() as i32;

            let mut sec = crate::widget::yuos_section()
                .title(&section.title)
                .add(settings::item::builder(&d[height]).flex_control({
                    row::with_capacity(2)
                        .align_y(Alignment::Center)
                        .spacing(10)
                        .width(Length::Fill)
                        .push(
                            text::body(format!("{height_px} px"))
                                .width(Length::Fixed(46.0))
                                .align_x(Alignment::End),
                        )
                        .push(
                            slider(36..=64, height_px, inner::Message::PanelHeight)
                                .step(2u32)
                                .width(Length::Fill)
                                .apply(container)
                                .max_width(240),
                        )
                }));
            if page.bar.floating {
                sec = sec.add(settings::item::builder(&d[edge_gap]).flex_control({
                    row::with_capacity(2)
                        .align_y(Alignment::Center)
                        .spacing(10)
                        .width(Length::Fill)
                        .push(
                            text::body(format!("{edge_gap_px} px"))
                                .width(Length::Fixed(46.0))
                                .align_x(Alignment::End),
                        )
                        .push(
                            slider(0..=24, edge_gap_px, inner::Message::PanelEdgeGap)
                                .step(2u32)
                                .width(Length::Fill)
                                .apply(container)
                                .max_width(240),
                        )
                }));
            }
            let mut sec = sec.add(settings::item(
                &d[icon_size],
                dropdown::popup_dropdown(
                    page.icon_sizes.as_slice(),
                    Some(icon_idx),
                    inner::Message::PanelIconSize,
                    cosmic::iced::window::Id::RESERVED,
                    inner::Message::Surface,
                    |a| {
                        crate::app::Message::PageMessage(crate::pages::Message::Panel(Message(a)))
                    },
                ),
            ));
            if page.bar.floating {
                sec = sec.add(
                    settings::item::builder(&d[liquid_glass])
                        .toggler(page.bar.liquid_glass, inner::Message::PanelLiquidGlass),
                );
            }
            sec.add(
                settings::item::builder(&d[magnify])
                    .toggler(page.bar.magnify, inner::Message::PanelMagnify),
            )
            .add(
                settings::item::builder(&d[genie])
                    .toggler(page.bar.genie, inner::Message::PanelGenie),
            )
            .add(
                settings::item::builder(&d[live_island])
                    .toggler(page.bar.live_island, inner::Message::PanelLiveIsland),
            )
            .add(settings::item(
                &d[appearance],
                dropdown::popup_dropdown(
                    page.appearances.as_slice(),
                    Some(appearance_idx),
                    inner::Message::Appearance,
                    cosmic::iced::window::Id::RESERVED,
                    inner::Message::Surface,
                    |a| {
                        crate::app::Message::PageMessage(crate::pages::Message::Panel(Message(a)))
                    },
                ),
            ))
            .add(settings::item::builder(&d[opacity]).flex_control({
                row::with_capacity(2)
                    .align_y(Alignment::Center)
                    .spacing(10)
                    .width(Length::Fill)
                    .push(
                        text::body(format!("{opacity_pct}%"))
                            .width(Length::Fixed(46.0))
                            .align_x(Alignment::End),
                    )
                    .push(
                        slider(50..=100, opacity_pct, |v| {
                            inner::Message::OpacityRequest(v as f32 / 100.0)
                        })
                        .width(Length::Fill)
                        .apply(container)
                        .max_width(240),
                    )
            }))
            .apply(Element::from)
            .map(|m| crate::pages::Message::Panel(Message(m)))
        })
}

fn dock_widgets_section() -> Section<crate::pages::Message> {
    crate::slab!(descriptions {
        enable = fl!("panel-dock-widgets", "enable");
        weather = fl!("panel-dock-widgets", "weather");
        cpu = fl!("panel-dock-widgets", "cpu");
        network = fl!("panel-dock-widgets", "network");
        progress = fl!("panel-dock-widgets", "progress");
        now_playing = fl!("panel-dock-widgets", "now-playing");
        pomodoro = fl!("panel-dock-widgets", "pomodoro");
        quick_actions = fl!("panel-dock-widgets", "quick-actions");
    });

    Section::default()
        .title(fl!("panel-dock-widgets"))
        .descriptions(descriptions)
        .view::<Page>(move |_binder, page, section| {
            let d = &section.descriptions;
            let mut sec = crate::widget::yuos_section()
                .title(&section.title)
                .add(
                    settings::item::builder(&d[enable])
                        .toggler(page.bar.dock_widgets, inner::Message::DockWidgets),
                );
            if page.bar.dock_widgets {
                let has = |id: &str| page.bar.dock_widget_items.iter().any(|x| x == id);
                sec = sec
                    .add(
                        settings::item::builder(&d[weather])
                            .toggler(has("weather"), |v| inner::Message::ToggleDockWidget("weather", v)),
                    )
                    .add(
                        settings::item::builder(&d[cpu]).toggler(has("cpu_sparkline"), |v| {
                            inner::Message::ToggleDockWidget("cpu_sparkline", v)
                        }),
                    )
                    .add(
                        settings::item::builder(&d[network]).toggler(has("net_sparkline"), |v| {
                            inner::Message::ToggleDockWidget("net_sparkline", v)
                        }),
                    )
                    .add(
                        settings::item::builder(&d[progress]).toggler(has("dot_progress"), |v| {
                            inner::Message::ToggleDockWidget("dot_progress", v)
                        }),
                    )
                    .add(
                        settings::item::builder(&d[now_playing]).toggler(has("now_playing"), |v| {
                            inner::Message::ToggleDockWidget("now_playing", v)
                        }),
                    )
                    .add(
                        settings::item::builder(&d[pomodoro])
                            .toggler(has("pomodoro"), |v| inner::Message::ToggleDockWidget("pomodoro", v)),
                    )
                    .add(
                        settings::item::builder(&d[quick_actions]).toggler(
                            has("quick_actions"),
                            |v| inner::Message::ToggleDockWidget("quick_actions", v),
                        ),
                    );
            }
            sec.apply(Element::from)
                .map(|m| crate::pages::Message::Panel(Message(m)))
        })
}

fn items_section() -> Section<crate::pages::Message> {
    crate::slab!(descriptions {
        show_agent = fl!("panel-items", "agent");
        show_media = fl!("panel-items", "media");
        show_badges = fl!("panel-items", "badges");
        show_seconds = fl!("panel-items", "seconds");
        show_date = fl!("panel-items", "date");
        show_battery_pct = fl!("panel-items", "battery-percent");
    });

    Section::default()
        .title(fl!("panel-items"))
        .descriptions(descriptions)
        .view::<Page>(move |_binder, page, section| {
            let d = &section.descriptions;
            crate::widget::yuos_section()
                .title(&section.title)
                .add(
                    settings::item::builder(&d[show_agent])
                        .toggler(page.bar.show_agent, inner::Message::ShowAgent),
                )
                .add(
                    settings::item::builder(&d[show_media])
                        .toggler(page.bar.show_media, inner::Message::ShowMedia),
                )
                .add(
                    settings::item::builder(&d[show_badges])
                        .toggler(page.bar.show_badges, inner::Message::ShowBadges),
                )
                .add(
                    settings::item::builder(&d[show_seconds])
                        .toggler(page.bar.show_seconds, inner::Message::ShowSeconds),
                )
                .add(
                    settings::item::builder(&d[show_date])
                        .toggler(page.bar.show_date, inner::Message::ShowDate),
                )
                .add(
                    settings::item::builder(&d[show_battery_pct])
                        .toggler(page.bar.show_battery_percent, inner::Message::ShowBatteryPercent),
                )
                .apply(Element::from)
                .map(|m| crate::pages::Message::Panel(Message(m)))
        })
}

fn reset_section() -> Section<crate::pages::Message> {
    crate::slab!(descriptions {
        reset = fl!("reset-to-default");
    });

    Section::default()
        .descriptions(descriptions)
        .view::<Page>(move |_binder, page, section| {
            let d = &section.descriptions;
            if page.bar == PanelSettings::default() {
                Element::from(space())
            } else {
                button::standard(&d[reset])
                    .on_press(inner::Message::ResetPanel)
                    .into()
            }
            .map(|m| crate::pages::Message::Panel(Message(m)))
        })
}

impl page::Page<crate::pages::Message> for Page {
    fn content(
        &self,
        sections: &mut SlotMap<section::Entity, Section<crate::pages::Message>>,
    ) -> Option<page::Content> {
        Some(vec![
            sections.insert(behavior_section()),
            sections.insert(size_and_appearance_section()),
            sections.insert(dock_widgets_section()),
            sections.insert(items_section()),
            sections.insert(reset_section()),
        ])
    }

    fn info(&self) -> page::Info {
        page::Info::new("panel", "preferences-panel-symbolic")
            .title(fl!("panel"))
            .description(fl!("xdg-entry-panel-comment"))
    }

    fn on_enter(&mut self) -> Task<crate::pages::Message> {
        self.bar = crate::display_settings::read_panel_settings_sync();
        Task::none()
    }
}
