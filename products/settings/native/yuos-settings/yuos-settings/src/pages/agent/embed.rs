// SPDX-License-Identifier: GPL-3.0-only
//
// Embeddings modality sub-page. Reuses `super::common` for provider/status
// configuration and embeds an inline download control for the bundled local
// Qwen3 GGUF model via `super::models`.

use cosmic::Task;
use slotmap::SlotMap;
use yuos_settings_page::{self as page, Section, section};

use super::common::{self, Modality, State};
use super::models;
use crate::widget::text;

const LOCAL_EMBED_MODEL_ID: &str = "qwen3-embedding-0.6b";

#[derive(Clone, Debug)]
pub struct Page {
    entity: page::Entity,
    state: State,
    models: models::State,
}

impl Default for Page {
    fn default() -> Self {
        Self {
            entity: page::Entity::default(),
            state: State::new(Modality::Embed),
            models: models::State::default(),
        }
    }
}

impl page::AutoBind<crate::pages::Message> for Page {}

impl page::Page<crate::pages::Message> for Page {
    fn set_id(&mut self, entity: page::Entity) {
        self.entity = entity;
    }

    fn info(&self) -> page::Info {
        page::Info::new(Modality::Embed.page_id(), Modality::Embed.icon_name())
            .title(Modality::Embed.title())
    }

    fn content(
        &self,
        sections: &mut SlotMap<section::Entity, Section<crate::pages::Message>>,
    ) -> Option<page::Content> {
        let local_model = Section::default()
            .title(crate::fl!("agent-models"))
            .view::<Page>(|_, page, section| {
                let mut card = crate::widget::yuos_section().title(&section.title);
                if let Some(entry) = page.models.model(LOCAL_EMBED_MODEL_ID) {
                    card = card.add(page.models.model_row(entry));
                } else {
                    card = card.add(text::body(crate::fl!("agent-models-loading")));
                }
                if let Some(err) = &page.models.error {
                    card = card.add(text::caption(err.as_str()));
                }
                cosmic::Element::from(card).map(wrap_model)
            });
        Some(vec![
            sections.insert(common::status_section::<Page, _>(|p| &p.state, wrap)),
            sections.insert(local_model),
            sections.insert(common::provider_section::<Page, _>(|p| &p.state, wrap)),
            sections.insert(common::actions_section::<Page, _>(|p| &p.state, wrap)),
        ])
    }

    fn on_enter(&mut self) -> Task<crate::pages::Message> {
        Task::batch([
            self.state.on_enter(wrap),
            self.models.on_enter(wrap_model),
        ])
    }
}

impl Page {
    pub fn update(&mut self, message: common::Message) -> Task<crate::Message> {
        self.state.update(message, wrap).map(Into::into)
    }

    pub fn update_models(&mut self, message: models::Message) -> Task<crate::Message> {
        let (task, finished) = self.models.update(message, wrap_model);
        if finished {
            let reload = self.state.update(common::Message::Refresh, wrap);
            Task::batch([task.map(Into::into), reload.map(Into::into)])
        } else {
            task.map(Into::into)
        }
    }
}

fn wrap(message: common::Message) -> crate::pages::Message {
    crate::pages::Message::Agent(Modality::Embed, message)
}

fn wrap_model(message: models::Message) -> crate::pages::Message {
    crate::pages::Message::AgentEmbedModels(message)
}
