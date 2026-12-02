// SPDX-License-Identifier: GPL-3.0-only
//! Sign-in through AccountsService and system updates through PackageKit.

use crate::widget::text;
use cosmic::widget::{button, settings};
use cosmic::{Apply, Task};
use futures::StreamExt;
use slotmap::SlotMap;
use yuos_settings_page::{self as page, Section, section};
use zbus::zvariant::OwnedObjectPath;

use crate::pages;

const PACKAGEKIT: &str = "org.freedesktop.PackageKit";
const PACKAGEKIT_PATH: &str = "/org/freedesktop/PackageKit";
/// PackageKit filter `none`.
const FILTER_NONE: u64 = 1 << 1;
/// PackageKit transaction flags `only-trusted | only-download` (prepares an offline update).
const DOWNLOAD_FLAGS: u64 = (1 << 1) | (1 << 3);

#[derive(Clone, Copy, Debug)]
pub enum Action {
    Status,
    EnableAutomaticLogin,
    DisableAutomaticLogin,
    CheckUpdates,
    PrepareUpdates,
    RestartForUpdates,
    EnableAutomaticUpdates,
    DisableAutomaticUpdates,
    EnableAutomaticRestart,
    DisableAutomaticRestart,
}

#[derive(Clone, Debug, Default)]
pub struct State {
    current_user: String,
    automatic_login_user: Option<String>,
    /// PackageKit package IDs with available updates; `None` until checked.
    updates: Option<Vec<String>>,
    prepared: bool,
    automatic_updates: bool,
    automatic_restart: bool,
}

#[derive(Clone, Debug)]
pub enum Message {
    Run(Action),
    Loaded(u64, Result<State, String>),
    ConfirmRestart(bool),
}

#[derive(Clone, Debug, Default)]
pub struct MachinePage<const LOGIN: bool> {
    state: State,
    loaded: bool,
    error: Option<String>,
    busy: bool,
    revision: u64,
    confirm_restart: bool,
}

pub type SignInPage = MachinePage<true>;
pub type UpdatesPage = MachinePage<false>;

async fn current_user(conn: &zbus::Connection) -> zbus::Result<accounts_zbus::UserProxy<'static>> {
    accounts_zbus::UserProxy::from_uid(conn, rustix::process::getuid().as_raw() as u64).await
}

async fn automatic_login_users(
    conn: &zbus::Connection,
) -> zbus::Result<Vec<accounts_zbus::UserProxy<'static>>> {
    let mut users = Vec::new();
    for path in accounts_zbus::AccountsProxy::new(conn)
        .await?
        .automatic_login_users()
        .await?
    {
        users.push(accounts_zbus::UserProxy::new(conn, path).await?);
    }
    Ok(users)
}

/// Runs one PackageKit transaction and returns the package IDs it reported.
async fn packagekit<B>(conn: &zbus::Connection, method: &str, body: &B) -> Result<Vec<String>, String>
where
    B: serde::Serialize + zbus::zvariant::DynamicType,
{
    let root = zbus::Proxy::new(conn, PACKAGEKIT, PACKAGEKIT_PATH, PACKAGEKIT)
        .await
        .map_err(|why| why.to_string())?;
    let path: OwnedObjectPath = root
        .call("CreateTransaction", &())
        .await
        .map_err(|why| why.to_string())?;
    let transaction = zbus::Proxy::new(
        conn,
        PACKAGEKIT,
        path,
        "org.freedesktop.PackageKit.Transaction",
    )
    .await
    .map_err(|why| why.to_string())?;
    transaction
        .call::<_, _, ()>("SetHints", &(vec!["interactive=true"],))
        .await
        .map_err(|why| why.to_string())?;
    let mut signals = transaction
        .receive_all_signals()
        .await
        .map_err(|why| why.to_string())?;
    transaction
        .call_method(method, body)
        .await
        .map_err(|why| why.to_string())?;
    let mut packages = Vec::new();
    let mut error = None;
    while let Some(signal) = signals.next().await {
        let header = signal.header();
        match header.member().map(|member| member.as_str()) {
            Some("Package") => {
                let (_, id, _): (u32, String, String) =
                    signal.body().deserialize().map_err(|why| why.to_string())?;
                packages.push(id);
            }
            Some("ErrorCode") => {
                let (_, details): (u32, String) =
                    signal.body().deserialize().map_err(|why| why.to_string())?;
                error = Some(details);
            }
            Some("Finished") => break,
            _ => {}
        }
    }
    error.map_or(Ok(packages), Err)
}

async fn offline(conn: &zbus::Connection) -> zbus::Result<zbus::Proxy<'static>> {
    zbus::Proxy::new(
        conn,
        PACKAGEKIT,
        PACKAGEKIT_PATH,
        "org.freedesktop.PackageKit.Offline",
    )
    .await
}

/// The automatic update policy is a Yu OS service with no freedesktop equivalent.
async fn update_policy(action: &str) -> Result<serde_json::Value, String> {
    yuos_sdk::yu_call_json_async_with_binary(
        "/usr/local/bin/yu",
        "settings",
        "system",
        ["__system-settings", action],
    )
    .await
    .map_err(|why| why.to_string())
}

async fn request<const LOGIN: bool>(action: Action, mut state: State) -> Result<State, String> {
    let conn = zbus::Connection::system()
        .await
        .map_err(|why| why.to_string())?;
    let mut policy = None;
    match action {
        Action::Status => {}
        Action::EnableAutomaticLogin => current_user(&conn)
            .await
            .map_err(|why| why.to_string())?
            .set_automatic_login(true)
            .await
            .map_err(|why| why.to_string())?,
        Action::DisableAutomaticLogin => {
            for user in automatic_login_users(&conn)
                .await
                .map_err(|why| why.to_string())?
            {
                user.set_automatic_login(false)
                    .await
                    .map_err(|why| why.to_string())?;
            }
        }
        Action::CheckUpdates => {
            packagekit(&conn, "RefreshCache", &(false,)).await?;
            state.updates = Some(packagekit(&conn, "GetUpdates", &(FILTER_NONE,)).await?);
        }
        Action::PrepareUpdates => {
            let ids = state.updates.clone().unwrap_or_default();
            packagekit(&conn, "UpdatePackages", &(DOWNLOAD_FLAGS, ids)).await?;
        }
        Action::RestartForUpdates => {
            offline(&conn)
                .await
                .map_err(|why| why.to_string())?
                .call::<_, _, ()>("Trigger", &("reboot",))
                .await
                .map_err(|why| why.to_string())?;
            zbus::Proxy::new(
                &conn,
                "org.freedesktop.login1",
                "/org/freedesktop/login1",
                "org.freedesktop.login1.Manager",
            )
            .await
            .map_err(|why| why.to_string())?
            .call::<_, _, ()>("Reboot", &(true,))
            .await
            .map_err(|why| why.to_string())?;
        }
        Action::EnableAutomaticUpdates => policy = Some(update_policy("enable-automatic-updates").await?),
        Action::DisableAutomaticUpdates => {
            policy = Some(update_policy("disable-automatic-updates").await?)
        }
        Action::EnableAutomaticRestart => policy = Some(update_policy("enable-automatic-restart").await?),
        Action::DisableAutomaticRestart => {
            policy = Some(update_policy("disable-automatic-restart").await?)
        }
    }

    if LOGIN {
        state.current_user = current_user(&conn)
            .await
            .map_err(|why| why.to_string())?
            .user_name()
            .await
            .map_err(|why| why.to_string())?;
        state.automatic_login_user = match automatic_login_users(&conn)
            .await
            .map_err(|why| why.to_string())?
            .first()
        {
            Some(user) => Some(user.user_name().await.map_err(|why| why.to_string())?),
            None => None,
        };
    } else {
        state.prepared = offline(&conn)
            .await
            .map_err(|why| why.to_string())?
            .get_property("UpdatePrepared")
            .await
            .map_err(|why| why.to_string())?;
        let policy = match policy {
            Some(policy) => policy,
            None => update_policy("status").await?,
        };
        state.automatic_updates = policy["updates"]["automatic_updates"] == true;
        state.automatic_restart = policy["updates"]["automatic_restart"] == true;
    }
    Ok(state)
}

fn message<const LOGIN: bool>(message: Message) -> pages::Message {
    pages::Message::MachineSettings(LOGIN, message)
}

impl<const LOGIN: bool> page::AutoBind<pages::Message> for MachinePage<LOGIN> {}

impl<const LOGIN: bool> page::Page<pages::Message> for MachinePage<LOGIN> {
    fn set_id(&mut self, _: page::Entity) {}

    fn content(
        &self,
        sections: &mut SlotMap<section::Entity, Section<pages::Message>>,
    ) -> Option<page::Content> {
        let content =
            Section::default().view::<Self>(|_, page, _| page.view().map(message::<LOGIN>));
        Some(vec![sections.insert(content)])
    }

    fn info(&self) -> page::Info {
        if LOGIN {
            page::Info::new("sign-in", "system-users-symbolic")
                .title(fl!("yuos-sign-in"))
                .description(fl!("yuos-sign-in-description"))
        } else {
            page::Info::new("system-updates", "system-software-update-symbolic")
                .title(fl!("yuos-system-updates"))
                .description(fl!("yuos-update-description"))
        }
    }

    fn on_enter(&mut self) -> Task<pages::Message> {
        if self.busy {
            Task::none()
        } else {
            self.start(Action::Status)
        }
    }

    fn on_leave(&mut self) -> Task<pages::Message> {
        self.confirm_restart = false;
        Task::none()
    }
}

impl<const LOGIN: bool> MachinePage<LOGIN> {
    fn start(&mut self, action: Action) -> Task<pages::Message> {
        self.busy = true;
        self.error = None;
        self.revision += 1;
        let revision = self.revision;
        let state = self.state.clone();
        Task::future(async move {
            message::<LOGIN>(Message::Loaded(
                revision,
                request::<LOGIN>(action, state).await,
            ))
        })
    }

    pub fn update(&mut self, input: Message) -> Task<pages::Message> {
        match input {
            Message::Run(action) if !self.busy => {
                self.confirm_restart = false;
                return self.start(action);
            }
            Message::Loaded(revision, result) if revision == self.revision => {
                self.busy = false;
                match result {
                    Ok(state) => {
                        self.state = state;
                        self.loaded = true;
                    }
                    Err(error) => self.error = Some(error),
                }
            }
            Message::ConfirmRestart(confirm) => self.confirm_restart = confirm,
            _ => {}
        }
        Task::none()
    }

    fn view(&self) -> cosmic::Element<'_, Message> {
        let mut content = crate::widget::yuos_list_column();
        if let Some(error) = &self.error {
            content = content.add(text::body(error));
        }
        if self.busy {
            content = content.add(text::caption(fl!("yuos-settings-working")));
        }
        if !self.loaded {
            if !self.busy {
                content =
                    content.add(self.button(fl!("yuos-settings-refresh"), Action::Status, true));
            }
            return content.apply(cosmic::Element::from);
        }
        let state = &self.state;
        if LOGIN {
            let description = match state.automatic_login_user.as_deref() {
                Some(user) => fl!("yuos-login-on", user = user),
                None => fl!("yuos-login-off"),
            };
            let (label, action) =
                if state.automatic_login_user.as_deref() == Some(state.current_user.as_str()) {
                    (fl!("yuos-login-disable"), Action::DisableAutomaticLogin)
                } else {
                    (fl!("yuos-login-enable"), Action::EnableAutomaticLogin)
                };
            content = content
                .add(text::body(fl!("yuos-sign-in-description")))
                .add(
                    settings::item::builder(fl!("yuos-auto-login"))
                        .description(description)
                        .flex_control(self.button(label, action, !self.busy)),
                );
            if state
                .automatic_login_user
                .as_deref()
                .is_some_and(|user| user != state.current_user)
            {
                content = content.add(self.button(
                    fl!("yuos-login-disable"),
                    Action::DisableAutomaticLogin,
                    !self.busy,
                ));
            }
        } else {
            let enabled = !self.busy;
            let status = if state.prepared {
                fl!("yuos-update-ready")
            } else {
                match &state.updates {
                    None => fl!("yuos-update-unchecked"),
                    Some(updates) if updates.is_empty() => fl!("yuos-update-current"),
                    Some(_) => fl!("yuos-update-available"),
                }
            };
            content = content.add(text::body(status));
            for id in state.updates.iter().flatten() {
                let mut fields = id.split(';');
                let name = fields.next().unwrap_or_default();
                let version = fields.next().unwrap_or_default();
                content = content.add(settings::flex_item(name, text::body(version)));
            }
            if state.prepared {
                content = content.add(text::body(fl!("yuos-update-save-work")));
                if self.confirm_restart {
                    content = content
                        .add(self.button(
                            fl!("yuos-update-restart"),
                            Action::RestartForUpdates,
                            enabled,
                        ))
                        .add(
                            button::standard(fl!("cancel"))
                                .on_press(Message::ConfirmRestart(false)),
                        );
                } else {
                    content = content.add(
                        button::suggested(fl!("yuos-update-restart"))
                            .on_press_maybe(enabled.then_some(Message::ConfirmRestart(true))),
                    );
                }
            } else {
                content = content.add(self.button(
                    fl!("yuos-update-check"),
                    Action::CheckUpdates,
                    enabled,
                ));
                if state.updates.as_ref().is_some_and(|updates| !updates.is_empty()) {
                    content = content.add(self.button(
                        fl!("yuos-update-download"),
                        Action::PrepareUpdates,
                        enabled,
                    ));
                }
            }
            for (title, help, is_on, on, off, available) in [
                (
                    fl!("yuos-update-automatic"),
                    fl!("yuos-update-automatic-help"),
                    state.automatic_updates,
                    Action::EnableAutomaticUpdates,
                    Action::DisableAutomaticUpdates,
                    true,
                ),
                (
                    fl!("yuos-update-auto-restart"),
                    fl!("yuos-update-auto-restart-help"),
                    state.automatic_restart,
                    Action::EnableAutomaticRestart,
                    Action::DisableAutomaticRestart,
                    state.automatic_updates,
                ),
            ] {
                let label = if is_on {
                    fl!("yuos-setting-turn-off")
                } else {
                    fl!("yuos-setting-turn-on")
                };
                let action = if is_on { off } else { on };
                content = content.add(
                    settings::item::builder(title)
                        .description(help)
                        .flex_control(self.button(label, action, enabled && available)),
                );
            }
        }
        content.apply(cosmic::Element::from)
    }

    fn button(&self, label: String, action: Action, enabled: bool) -> cosmic::Element<'_, Message> {
        button::standard(label)
            .on_press_maybe(enabled.then_some(Message::Run(action)))
            .into()
    }
}
