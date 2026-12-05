// SPDX-License-Identifier: GPL-3.0-only

use cosmic::{
    iced::{Alignment, Length},
    widget, Element,
};

use crate::{
    app::{AppModel, Message},
    fl,
};

use super::{AccountsAction, FormField, Provider, SyncStatus};

/// Accounts page rendered inside Calendar's dedicated context drawer.
pub fn accounts_view(app: &AppModel) -> Element<'_, Message> {
    let spacing = cosmic::theme::spacing();
    if let Some(form) = app.account_form() {
        return widget::column::with_children(vec![
            widget::text::title4(fl!("accounts-custom-caldav")).into(),
            widget::text_input(fl!("accounts-url"), &form.url)
                .label(fl!("accounts-url"))
                .on_input(|value| field(FormField::Url, value))
                .into(),
            widget::text_input(fl!("accounts-username"), &form.username)
                .label(fl!("accounts-username"))
                .on_input(|value| field(FormField::Username, value))
                .into(),
            widget::secure_input(fl!("accounts-password"), &form.password, None, true)
                .label(fl!("accounts-password"))
                .on_input(|value| field(FormField::Password, value))
                .on_submit(|_| Message::Accounts(AccountsAction::SubmitCalDav))
                .into(),
            widget::row::with_children(vec![
                widget::Space::new().width(Length::Fill).into(),
                widget::button::standard(fl!("accounts-cancel"))
                    .on_press(Message::Accounts(AccountsAction::CancelForm))
                    .into(),
                widget::button::suggested(fl!("accounts-connect"))
                    .on_press(Message::Accounts(AccountsAction::SubmitCalDav))
                    .into(),
            ])
            .spacing(spacing.space_xs)
            .into(),
        ])
        .spacing(spacing.space_s)
        .into();
    }

    let mut content = widget::column::with_capacity(4).spacing(spacing.space_m);
    if !app.accounts_checked() {
        content = content.push(widget::text::body(fl!("accounts-checking")));
    } else if app.accounts().is_empty() {
        content = content.push(widget::text::body(fl!("no-accounts-connected")));
    } else {
        let mut section = widget::settings::section();
        for account in app.accounts() {
            let id = account.id;
            let enabled = app.account_locally_enabled(id);
            let mut description = account.provider_label().to_owned();
            if let Some(status) = enabled.then(|| account_status(app, id)).flatten() {
                description = format!("{description} · {status}");
            }
            let mut controls = widget::row::with_capacity(4).spacing(spacing.space_xs).align_y(Alignment::Center);
            if account.provider == "caldav" {
                controls = controls.push(
                    widget::button::icon(widget::icon::from_name("user-trash-symbolic"))
                        .tooltip(fl!("accounts-remove"))
                        .on_press(Message::Accounts(AccountsAction::Remove(id))),
                );
            }
            controls = controls.push(
                widget::toggler(enabled)
                    .on_toggle(move |enabled| {
                        Message::Accounts(AccountsAction::SetLocallyEnabled(id, enabled))
                    }),
            );
            section = section.add(
                widget::settings::item::builder(
                    account
                        .address()
                        .map_or_else(|| fl!("sidebar-online-account"), str::to_owned),
                )
                .description(description)
                .control(controls),
            );
        }
        content = content.push(section);
    }

    let mut providers = widget::column::with_capacity(4).spacing(spacing.space_xs);
    for provider in Provider::ALL {
        if app.accounts().iter().any(|account| account.id == provider.account_id()) {
            continue;
        }
        providers = providers.push(
            widget::button::standard(fl!("accounts-sign-in", provider = provider.label()))
                .width(Length::Fill)
                .on_press(Message::Accounts(AccountsAction::SignIn(provider))),
        );
    }
    providers = providers.push(
        widget::button::standard(fl!("accounts-custom-caldav"))
            .width(Length::Fill)
            .on_press(Message::Accounts(AccountsAction::AddCalDav)),
    );
    content
        .push(widget::text::heading(fl!("accounts-add")))
        .push(providers)
        .into()
}

fn field(field: FormField, value: String) -> Message {
    Message::Accounts(AccountsAction::FormFieldChanged(field, value))
}

fn account_status(app: &AppModel, id: uuid::Uuid) -> Option<String> {
    match app.account_sync_status(id) {
        Some(SyncStatus::Running {
            previous_error: Some(error),
            ..
        }) => Some(fl!("accounts-retrying", error = error.text())),
        Some(SyncStatus::Finished(_, Some(error))) => Some(error.text()),
        Some(SyncStatus::Running { .. }) => Some(fl!("accounts-syncing")),
        Some(SyncStatus::Finished(_, None)) if !app.account_has_calendars(id) => {
            Some(fl!("accounts-no-calendars"))
        }
        _ => None,
    }
}
