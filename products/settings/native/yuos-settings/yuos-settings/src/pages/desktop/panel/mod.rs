use std::collections::HashMap;

use cosmic::{Task, cosmic_config::CosmicConfigEntry};
use cosmic_panel_config::CosmicPanelConfig;
use yuos_settings_page::{self as page, Section, section};
use slotmap::SlotMap;

use crate::pages::desktop::panel::inner::{
    add_panel, behavior_and_position, configuration, reset_button, style,
};

use self::inner::{PageInner, PanelPage};

pub mod applets_inner;
pub mod inner;

pub struct Page {
    inner: PageInner,
}

#[derive(Clone, Debug)]
pub struct Message(pub inner::Message);

impl Page {
    pub fn update(&mut self, message: Message) -> Task<crate::app::Message> {
        if let inner::Message::Surface(a) = message.0 {
            cosmic::task::message(crate::app::Message::Surface(a))
        } else {
            self.inner
                .update(message.0)
                .map(Message)
                .map(crate::pages::Message::Panel)
                .map(crate::app::Message::PageMessage)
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
        let mut panel_config = config_helper
            .as_ref()
            .map(|config_helper| match CosmicPanelConfig::get_entry(config_helper) {
                Ok(c) => c,
                Err((errs, c)) => {
                    for err in errs.into_iter().filter(cosmic_config::Error::is_err) {
                        tracing::error!(?err, "Failed to load Panel config field.");
                    }
                    c
                }
            })
            .unwrap_or_default();
        if panel_config.name != "Panel" {
            panel_config.name = "Panel".to_string();
            panel_config.anchor = cosmic_panel_config::PanelAnchor::Top;
        }
        if let Some(pos) = crate::display_settings::read_bar_position_sync() {
            panel_config.anchor = match pos.as_str() {
                "bottom" => cosmic_panel_config::PanelAnchor::Bottom,
                "left" => cosmic_panel_config::PanelAnchor::Left,
                "right" => cosmic_panel_config::PanelAnchor::Right,
                _ => cosmic_panel_config::PanelAnchor::Top,
            };
        }
        let panel_config = Some(panel_config);

        let mut system_default = cosmic::cosmic_config::Config::system(
            &format!("{}.Panel", cosmic_panel_config::NAME),
            CosmicPanelConfig::VERSION,
        )
        .map(|c| match CosmicPanelConfig::get_entry(&c) {
            Ok(c) => c,
            Err((errs, c)) => {
                for err in errs.into_iter().filter(cosmic_config::Error::is_err) {
                    tracing::error!(?err, "Failed to load Panel system config.");
                }
                c
            }
        })
        .unwrap_or_default();
        if system_default.name != "Panel" {
            system_default.name = "Panel".to_string();
            system_default.anchor = cosmic_panel_config::PanelAnchor::Top;
        }
        let system_default = Some(system_default);
        let container_config = crate::owner_config::panels().ok();
        Self {
            inner: PageInner {
                config_helper,
                panel_config,
                container_config,
                outputs_map: HashMap::new(),
                system_default,
                ..Default::default()
            },
        }
    }
}

// TODO cleanup
impl page::Page<crate::pages::Message> for Page {
    #[allow(clippy::too_many_lines)]
    fn content(
        &self,
        sections: &mut SlotMap<section::Entity, Section<crate::pages::Message>>,
    ) -> Option<page::Content> {
        Some(if self.inner.panel_config.is_some() {
            vec![
                sections.insert(behavior_and_position::<Page, _>(self, |m| {
                    crate::pages::Message::Panel(Message(m))
                })),
                sections.insert(style::<Page, _>(self, |m| {
                    crate::pages::Message::Panel(Message(m))
                })),
                sections.insert(configuration::<Page>(self)),
                sections.insert(reset_button::<Page, _>(|m| {
                    crate::pages::Message::Panel(Message(m))
                })),
            ]
        } else {
            vec![sections.insert(add_panel::<Page, _>(|m| {
                crate::pages::Message::Panel(Message(m))
            }))]
        })
    }

    fn info(&self) -> page::Info {
        page::Info::new("panel", "preferences-panel-symbolic")
            .title(fl!("panel"))
            .description(fl!("xdg-entry-panel-comment"))
    }

    fn on_enter(&mut self) -> Task<crate::pages::Message> {
        self.inner.update_defaults();

        Task::none()
    }
}
