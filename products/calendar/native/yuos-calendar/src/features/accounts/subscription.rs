// SPDX-License-Identifier: GPL-3.0-only

use std::time::Duration;

use cosmic::iced::Subscription;

use crate::app::Message;

use super::AccountsAction;

/// Rediscovers OS credentials so sign-ins finished in the terminal appear.
pub fn subscription() -> Subscription<Message> {
    cosmic::iced::time::every(Duration::from_secs(15))
        .map(|_| Message::Accounts(AccountsAction::Discover))
}
