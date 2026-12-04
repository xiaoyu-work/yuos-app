// Copyright 2023 System76 <info@system76.com>
// SPDX-License-Identifier: GPL-3.0-only

#[cfg(feature = "page-about")]
pub mod about;

#[cfg(feature = "page-about")]
pub mod info;
#[cfg(feature = "page-users")]
pub mod users;
pub mod ai_budget;
#[cfg(feature = "page-users")]
pub mod machine;
pub mod lock_screen;
pub mod backup;
pub mod privacy;
pub mod sharing;
pub mod online_accounts;
pub mod firewall;
pub mod security;
pub mod printers;
pub mod storage;
pub mod notifications;

use yuos_settings_page as page;

#[derive(Default)]
pub struct Page {
    entity: page::Entity,
}

impl page::Page<crate::pages::Message> for Page {
    fn set_id(&mut self, entity: page::Entity) {
        self.entity = entity;
    }

    fn info(&self) -> page::Info {
        page::Info::new("system", "system-users-symbolic").title(fl!("system"))
    }
}

impl page::AutoBind<crate::pages::Message> for Page {
    fn sub_pages(
        mut page: page::Insert<crate::pages::Message>,
    ) -> page::Insert<crate::pages::Message> {
        #[cfg(feature = "page-users")]
        {
            page = page
                .sub_page::<machine::UpdatesPage>()
                .sub_page::<machine::SignInPage>();
        }
        page = page.sub_page::<ai_budget::Page>();
        page = page.sub_page::<notifications::Page>();
        page = page.sub_page::<lock_screen::Page>();
        page = page.sub_page::<backup::Page>();
        page = page.sub_page::<privacy::Page>();
        page = page.sub_page::<sharing::Page>();
        page = page.sub_page::<online_accounts::Page>();
        page = page.sub_page::<firewall::Page>();
        page = page.sub_page::<security::Page>();
        page = page.sub_page::<printers::Page>();
        page = page.sub_page::<storage::Page>();
        #[cfg(feature = "page-users")]
        {
            page = page.sub_page::<users::Page>();
        }

        #[cfg(feature = "page-about")]
        {
            page = page.sub_page::<about::Page>();
        }

        page
    }
}
