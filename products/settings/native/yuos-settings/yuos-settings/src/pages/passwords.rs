// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeMap;
use std::process::Stdio;

use cosmic::iced::{Alignment, Length, clipboard};
use cosmic::widget::{self, button, column, container, row, settings, space, text_input};
use cosmic::{Element, Task};
use serde::Deserialize;
use slotmap::SlotMap;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use yuos_settings_page::{self as page, Section, section};

use crate::pages;
use crate::widget::text;

#[derive(Clone, Debug, Default, Deserialize)]
pub struct VaultStatus {
    #[serde(default)]
    pub backend: String,
    #[serde(default)]
    pub keyring_unlocked: bool,
    #[serde(default)]
    pub total_count: usize,
    #[serde(default)]
    pub login_count: usize,
    #[serde(default)]
    pub keyring_protected_count: usize,
    #[serde(default)]
    pub legacy_count: usize,
}

#[derive(Clone, Debug, Deserialize)]
pub struct CredentialItem {
    pub name: String,
    #[serde(default)]
    pub namespace: String,
    #[serde(default)]
    pub min_tier: u8,
    #[serde(default)]
    pub stored_at: String,
    #[serde(default)]
    pub expired: bool,
    #[serde(default)]
    pub key_source: Option<String>,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub origin: Option<String>,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub agent_access: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct VaultSnapshot {
    pub status: VaultStatus,
    pub logins: Vec<CredentialItem>,
    pub others: Vec<CredentialItem>,
}

#[derive(Clone, Debug)]
pub enum Message {
    Refresh,
    Loaded(Result<VaultSnapshot, String>),
    SearchChanged(String),
    ToggleAdd,
    DraftSite(String),
    DraftUsername(String),
    DraftPassword(String),
    DraftTogglePassword,
    DraftCycleAgentAccess,
    SaveNew,
    Saved(Result<(), String>),
    ToggleReveal { namespace: String, name: String },
    Revealed { key: String, result: Result<String, String> },
    CopySecret { namespace: String, name: String },
    Copied { key: String, result: Result<String, String> },
    CycleAccess { namespace: String, name: String, next: String },
    Delete { namespace: String, name: String },
    MigrateKeyring,
    AuthPassword(String),
    AuthSubmit,
    AuthCancel,
    AuthChecked(bool),
    ActionDone(Result<String, String>),
}

struct AuthPrompt {
    pending: Message,
    password: String,
    checking: bool,
    failed: bool,
}

#[derive(Default)]
pub struct Page {
    snapshot: VaultSnapshot,
    loading: bool,
    search: String,
    adding: bool,
    draft_site: String,
    draft_username: String,
    draft_password: String,
    draft_show_password: bool,
    draft_agent_access: String,
    revealed: BTreeMap<String, String>,
    admin_unlocked: bool,
    auth: Option<AuthPrompt>,
    copied_key: Option<String>,
    notice: Option<String>,
    error: Option<String>,
}

static ADMIN_INPUT: std::sync::LazyLock<widget::Id> = std::sync::LazyLock::new(widget::Id::unique);

fn item_key(namespace: &str, name: &str) -> String {
    format!("{namespace}/{name}")
}

fn next_agent_access(current: Option<&str>) -> &'static str {
    match current.unwrap_or("deny") {
        "deny" => "ask",
        "ask" => "allow",
        _ => "deny",
    }
}

fn agent_access_label(access: &str) -> String {
    match access {
        "allow" => fl!("passwords-agent-allow"),
        "ask" => fl!("passwords-agent-ask"),
        _ => fl!("passwords-agent-deny"),
    }
}

async fn run_yu_credential(
    args: &[String],
    stdin_input: Option<Vec<u8>>,
) -> Result<serde_json::Value, String> {
    let mut cmd = Command::new("/usr/local/bin/yu");
    cmd.env_remove("YUOS_DATA_DIR")
        .env_remove("YUOS_CREDENTIALS_DIR")
        .env("YUOS_APP_ID", "yuos-settings")
        .arg("credential")
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if stdin_input.is_some() {
        cmd.stdin(Stdio::piped());
    } else {
        cmd.stdin(Stdio::null());
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("failed to run yu credential: {e}"))?;

    if let Some(bytes) = stdin_input {
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(&bytes)
                .await
                .map_err(|e| format!("failed to write credential stdin: {e}"))?;
        }
    }

    let output = child
        .wait_with_output()
        .await
        .map_err(|e| format!("yu credential failed: {e}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();

    if !output.status.success() {
        let msg = if !stderr.is_empty() {
            stderr
        } else if !stdout.is_empty() {
            stdout
        } else {
            format!("yu credential exited with {}", output.status)
        };
        return Err(msg);
    }

    if stdout.is_empty() {
        Ok(serde_json::Value::Null)
    } else {
        serde_json::from_str(&stdout).map_err(|e| format!("invalid JSON from yu: {e}"))
    }
}

async fn load_snapshot() -> Result<VaultSnapshot, String> {
    let status_val = run_yu_credential(&["vault-status".into()], None).await?;
    let status: VaultStatus = serde_json::from_value(status_val).unwrap_or_default();

    let ns_val = run_yu_credential(&["list".into()], None).await?;
    let ns_names: Vec<String> = ns_val
        .get("namespaces")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|entry| entry.get("namespace").and_then(|n| n.as_str()).map(String::from))
                .collect()
        })
        .unwrap_or_default();

    let mut logins = Vec::new();
    let mut others = Vec::new();
    for ns in ns_names {
        let list_val = run_yu_credential(&["list".into(), "--namespace".into(), ns.clone()], None).await?;
        let Some(items) = list_val.get("credentials").and_then(|v| v.as_array()) else {
            continue;
        };
        for raw in items {
            if let Ok(mut item) = serde_json::from_value::<CredentialItem>(raw.clone()) {
                if item.namespace.is_empty() {
                    item.namespace = ns.clone();
                }
                if item.namespace == "logins" || item.kind.as_deref() == Some("login") {
                    logins.push(item);
                } else {
                    others.push(item);
                }
            }
        }
    }

    logins.sort_by(|a, b| {
        let a_label = a.title.as_deref().or(a.origin.as_deref()).unwrap_or(&a.name);
        let b_label = b.title.as_deref().or(b.origin.as_deref()).unwrap_or(&b.name);
        a_label
            .to_ascii_lowercase()
            .cmp(&b_label.to_ascii_lowercase())
            .then_with(|| a.username.cmp(&b.username))
    });
    others.sort_by(|a, b| a.namespace.cmp(&b.namespace).then_with(|| a.name.cmp(&b.name)));

    Ok(VaultSnapshot {
        status,
        logins,
        others,
    })
}

async fn verify_admin_password(password: String) -> bool {
    let Ok(mut child) = Command::new("sudo")
        .args(["-S", "-k", "-p", "", "--", "/bin/true"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(format!("{password}\n").as_bytes()).await;
    }
    child.wait().await.is_ok_and(|s| s.success())
}

async fn load_secret_value(namespace: String, name: String) -> Result<String, String> {
    let val = run_yu_credential(
        &["load".into(), name, "--namespace".into(), namespace],
        None,
    )
    .await?;
    val.get("value")
        .and_then(|v| v.as_str())
        .map(String::from)
        .ok_or_else(|| "missing credential value".to_string())
}

fn login_record_name(origin: &str, host: &str, username: &str) -> String {
    let mut slug = String::new();
    let mut prev_sep = false;
    for ch in host.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            prev_sep = false;
        } else if !prev_sep && !slug.is_empty() {
            slug.push('_');
            prev_sep = true;
        }
        if slug.len() >= 32 {
            break;
        }
    }
    let slug = slug.trim_matches('_');
    let slug = if slug.is_empty() { "site" } else { slug };

    // Deterministic FNV-1a 64-bit tag for (origin, username) uniqueness.
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in origin
        .as_bytes()
        .iter()
        .chain(std::iter::once(&0u8))
        .chain(username.to_ascii_lowercase().as_bytes().iter())
    {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("login_{slug}_{hash:010x}")
}

fn normalize_site_input(raw: &str) -> Result<(String, String), String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(fl!("passwords-site-required"));
    }
    let with_scheme = if trimmed.contains("://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    };
    let parsed = url::Url::parse(&with_scheme).map_err(|_| fl!("passwords-site-invalid"))?;
    let scheme = parsed.scheme();
    if scheme != "http" && scheme != "https" {
        return Err(fl!("passwords-site-invalid"));
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| fl!("passwords-site-invalid"))?
        .to_ascii_lowercase();
    let default_port = if scheme == "https" { 443 } else { 80 };
    let origin = match parsed.port() {
        Some(port) if port != default_port => format!("{scheme}://{host}:{port}"),
        _ => format!("{scheme}://{host}"),
    };
    Ok((origin, host))
}

impl page::AutoBind<pages::Message> for Page {}

impl page::Page<pages::Message> for Page {
    fn set_id(&mut self, _: page::Entity) {}

    fn info(&self) -> page::Info {
        page::Info::new("passwords", "dialog-password-symbolic").title(fl!("passwords"))
    }

    fn content(
        &self,
        sections: &mut SlotMap<section::Entity, Section<pages::Message>>,
    ) -> Option<page::Content> {
        let content = Section::default()
            .view::<Self>(|_, page, _| page.view().map(pages::Message::Passwords));
        Some(vec![sections.insert(content)])
    }

    fn on_enter(&mut self) -> Task<pages::Message> {
        self.revealed.clear();
        self.copied_key = None;
        self.update(Message::Refresh)
    }

    fn dialog(&self) -> Option<Element<'_, pages::Message>> {
        self.auth_dialog().map(|e| e.map(pages::Message::Passwords))
    }

    fn on_leave(&mut self) -> Task<pages::Message> {
        self.revealed.clear();
        self.draft_password.clear();
        self.admin_unlocked = false;
        self.auth = None;
        Task::none()
    }
}

impl Page {
    fn ask_admin(&mut self, pending: Message) -> Task<pages::Message> {
        self.auth = Some(AuthPrompt {
            pending,
            password: String::new(),
            checking: false,
            failed: false,
        });
        widget::text_input::focus(ADMIN_INPUT.clone())
    }

    fn auth_dialog(&self) -> Option<Element<'_, Message>> {
        let auth = self.auth.as_ref()?;
        let mut input = widget::text_input::secure_input(
            fl!("passwords-admin-password"),
            &auth.password,
            None,
            true,
        )
        .id(ADMIN_INPUT.clone())
        .style(crate::theme::text_input())
        .size(13.0);
        if !auth.checking {
            input = input
                .on_input(Message::AuthPassword)
                .on_submit(|_| Message::AuthSubmit);
        }
        let mut controls = column::with_capacity(2).spacing(8).push(input);
        if auth.failed {
            controls = controls.push(
                text::caption(fl!("passwords-admin-wrong"))
                    .size(12.0)
                    .class(crate::theme::danger_text()),
            );
        }
        let unlock = button::custom(
            container(text::body(fl!("passwords-admin-unlock")).size(13.0)).padding([4, 14]),
        )
        .padding(0)
        .class(crate::theme::primary_button())
        .on_press_maybe((!auth.checking && !auth.password.is_empty()).then_some(Message::AuthSubmit));
        let cancel = button::custom(
            container(text::body(fl!("cancel")).size(13.0)).padding([4, 14]),
        )
        .padding(0)
        .class(crate::theme::secondary_button())
        .on_press(Message::AuthCancel);
        Some(
            widget::dialog()
                .title(fl!("passwords-admin-title"))
                .body(fl!("passwords-admin-body"))
                .control(controls)
                .primary_action(unlock)
                .secondary_action(cancel)
                .into(),
        )
    }

    pub fn update(&mut self, message: Message) -> Task<pages::Message> {
        match message {
            Message::Refresh => {
                self.loading = true;
                self.error = None;
                return Task::future(async move {
                    pages::Message::Passwords(Message::Loaded(load_snapshot().await))
                });
            }
            Message::Loaded(result) => {
                self.loading = false;
                match result {
                    Ok(snapshot) => {
                        self.snapshot = snapshot;
                        self.error = None;
                    }
                    Err(err) => {
                        self.error = Some(err);
                    }
                }
            }
            Message::SearchChanged(q) => {
                self.search = q;
            }
            Message::ToggleAdd => {
                self.adding = !self.adding;
                self.error = None;
                if self.adding && self.draft_agent_access.is_empty() {
                    self.draft_agent_access = "deny".into();
                }
                if !self.adding {
                    self.draft_site.clear();
                    self.draft_username.clear();
                    self.draft_password.clear();
                    self.draft_show_password = false;
                }
            }
            Message::DraftSite(v) => self.draft_site = v,
            Message::DraftUsername(v) => self.draft_username = v,
            Message::DraftPassword(v) => self.draft_password = v,
            Message::DraftTogglePassword => self.draft_show_password = !self.draft_show_password,
            Message::DraftCycleAgentAccess => {
                self.draft_agent_access =
                    next_agent_access(Some(self.draft_agent_access.as_str())).into();
            }
            Message::SaveNew => {
                let (origin, host) = match normalize_site_input(&self.draft_site) {
                    Ok(pair) => pair,
                    Err(err) => {
                        self.error = Some(err);
                        return Task::none();
                    }
                };
                let password = self.draft_password.clone();
                if password.is_empty() {
                    self.error = Some(fl!("passwords-password-required"));
                    return Task::none();
                }
                let username = self.draft_username.trim().to_string();
                let access = if self.draft_agent_access.is_empty() {
                    "deny".to_string()
                } else {
                    self.draft_agent_access.clone()
                };
                let name = login_record_name(&origin, &host, &username);
                self.error = None;
                self.notice = None;
                return Task::future(async move {
                    let mut args = vec![
                        "store".into(),
                        name,
                        "--value-stdin".into(),
                        "--namespace".into(),
                        "logins".into(),
                        "--tier".into(),
                        "0".into(),
                        "--kind".into(),
                        "login".into(),
                        "--origin".into(),
                        origin,
                        "--title".into(),
                        host,
                        "--agent-access".into(),
                        access,
                    ];
                    if !username.is_empty() {
                        args.push("--username".into());
                        args.push(username);
                    }
                    let res = run_yu_credential(&args, Some(password.into_bytes()))
                        .await
                        .map(|_| ());
                    pages::Message::Passwords(Message::Saved(res))
                });
            }
            Message::Saved(result) => match result {
                Ok(()) => {
                    self.adding = false;
                    self.draft_site.clear();
                    self.draft_username.clear();
                    self.draft_password.clear();
                    self.draft_show_password = false;
                    self.notice = Some(fl!("passwords-saved"));
                    return self.update(Message::Refresh);
                }
                Err(err) => self.error = Some(err),
            },
            Message::ToggleReveal { namespace, name } => {
                let key = item_key(&namespace, &name);
                if self.revealed.remove(&key).is_some() {
                    return Task::none();
                }
                if !self.admin_unlocked {
                    return self.ask_admin(Message::ToggleReveal { namespace, name });
                }
                return Task::future(async move {
                    let result = load_secret_value(namespace, name).await;
                    pages::Message::Passwords(Message::Revealed { key, result })
                });
            }
            Message::Revealed { key, result } => match result {
                Ok(value) => {
                    self.revealed.insert(key, value);
                    self.error = None;
                }
                Err(err) => self.error = Some(err),
            },
            Message::CopySecret { namespace, name } => {
                if !self.admin_unlocked {
                    return self.ask_admin(Message::CopySecret { namespace, name });
                }
                let key = item_key(&namespace, &name);
                if let Some(value) = self.revealed.get(&key).cloned() {
                    self.copied_key = Some(key);
                    return clipboard::write(value);
                }
                return Task::future(async move {
                    let result = load_secret_value(namespace, name).await;
                    pages::Message::Passwords(Message::Copied { key, result })
                });
            }
            Message::Copied { key, result } => match result {
                Ok(value) => {
                    self.copied_key = Some(key);
                    self.error = None;
                    return clipboard::write(value);
                }
                Err(err) => self.error = Some(err),
            },
            Message::CycleAccess {
                namespace,
                name,
                next,
            } => {
                self.error = None;
                return Task::future(async move {
                    let res = run_yu_credential(
                        &[
                            "set-access".into(),
                            name,
                            next,
                            "--namespace".into(),
                            namespace,
                        ],
                        None,
                    )
                    .await
                    .map(|_| String::new());
                    pages::Message::Passwords(Message::ActionDone(res))
                });
            }
            Message::Delete { namespace, name } => {
                let key = item_key(&namespace, &name);
                self.revealed.remove(&key);
                self.error = None;
                return Task::future(async move {
                    let res = run_yu_credential(
                        &["revoke".into(), name, "--namespace".into(), namespace],
                        None,
                    )
                    .await
                    .map(|_| String::new());
                    pages::Message::Passwords(Message::ActionDone(res))
                });
            }
            Message::MigrateKeyring => {
                self.error = None;
                return Task::future(async move {
                    let res = run_yu_credential(&["migrate-keyring".into()], None)
                        .await
                        .map(|val| {
                            let migrated = val
                                .get("migrated")
                                .and_then(|v| v.as_u64())
                                .unwrap_or(0);
                            fl!("passwords-migrated", count = migrated)
                        });
                    pages::Message::Passwords(Message::ActionDone(res))
                });
            }
            Message::AuthPassword(password) => {
                if let Some(auth) = &mut self.auth {
                    auth.password = password;
                    auth.failed = false;
                }
            }
            Message::AuthSubmit => {
                if let Some(auth) = &mut self.auth {
                    if auth.checking || auth.password.is_empty() {
                        return Task::none();
                    }
                    auth.checking = true;
                    let password = auth.password.clone();
                    return Task::future(async move {
                        pages::Message::Passwords(Message::AuthChecked(
                            verify_admin_password(password).await,
                        ))
                    });
                }
            }
            Message::AuthCancel => self.auth = None,
            Message::AuthChecked(ok) => {
                if ok {
                    if let Some(auth) = self.auth.take() {
                        self.admin_unlocked = true;
                        return self.update(auth.pending);
                    }
                } else if let Some(auth) = &mut self.auth {
                    auth.checking = false;
                    auth.failed = true;
                    auth.password.clear();
                }
            }
            Message::ActionDone(result) => match result {
                Ok(msg) => {
                    if !msg.is_empty() {
                        self.notice = Some(msg);
                    }
                    return self.update(Message::Refresh);
                }
                Err(err) => self.error = Some(err),
            },
        }
        Task::none()
    }

    fn matches_search(&self, item: &CredentialItem) -> bool {
        let q = self.search.trim().to_ascii_lowercase();
        if q.is_empty() {
            return true;
        }
        [
            Some(item.name.as_str()),
            Some(item.namespace.as_str()),
            item.title.as_deref(),
            item.origin.as_deref(),
            item.username.as_deref(),
        ]
        .into_iter()
        .flatten()
        .any(|field| field.to_ascii_lowercase().contains(&q))
    }

    fn view(&self) -> Element<'_, Message> {
        let mut root = column::with_capacity(6).spacing(16).width(Length::Fill);

        // Top toolbar: search + vault status + migrate (if needed) + add button
        let mut search = text_input::search_input(fl!("passwords-search"), &self.search)
            .on_input(Message::SearchChanged)
            .width(Length::Fill);
        if !self.search.is_empty() {
            search = search.on_clear(Message::SearchChanged(String::new()));
        }

        let status_label = if self.snapshot.status.keyring_unlocked {
            fl!("passwords-keyring-unlocked")
        } else {
            fl!("passwords-keyring-fallback")
        };

        let mut toolbar = row::with_capacity(4)
            .spacing(8)
            .align_y(Alignment::Center)
            .push(search)
            .push(
                container(text::caption(status_label).class(crate::theme::secondary_text()))
                    .padding([0, 6]),
            );

        if self.snapshot.status.legacy_count > 0 && self.snapshot.status.keyring_unlocked {
            toolbar = toolbar.push(
                button::standard(fl!("passwords-migrate")).on_press(Message::MigrateKeyring),
            );
        }

        toolbar = toolbar.push(
            button::suggested(if self.adding {
                fl!("cancel")
            } else {
                fl!("passwords-add")
            })
            .on_press(Message::ToggleAdd),
        );

        root = root.push(toolbar);

        if let Some(error) = &self.error {
            root = root.push(text::body(error));
        } else if let Some(notice) = &self.notice {
            root = root.push(text::caption(notice).class(crate::theme::secondary_text()));
        }

        if self.adding {
            let access = if self.draft_agent_access.is_empty() {
                "deny"
            } else {
                self.draft_agent_access.as_str()
            };
            let form = crate::widget::yuos_list_column()
                .add(settings::flex_item(
                    fl!("passwords-site"),
                    widget::text_input("https://example.com", &self.draft_site)
                        .on_input(Message::DraftSite)
                        .width(Length::Fixed(280.0)),
                ))
                .add(settings::flex_item(
                    fl!("passwords-username"),
                    widget::text_input("user@example.com", &self.draft_username)
                        .on_input(Message::DraftUsername)
                        .width(Length::Fixed(280.0)),
                ))
                .add(settings::flex_item(
                    fl!("passwords-password"),
                    widget::text_input::secure_input(
                        "",
                        &self.draft_password,
                        Some(Message::DraftTogglePassword),
                        !self.draft_show_password,
                    )
                    .on_input(Message::DraftPassword)
                    .width(Length::Fixed(280.0)),
                ))
                .add(settings::flex_item(
                    fl!("passwords-agent-access"),
                    button::standard(agent_access_label(access))
                        .on_press(Message::DraftCycleAgentAccess),
                ))
                .add(
                    row::with_capacity(2)
                        .push(space().width(Length::Fill))
                        .push(button::suggested(fl!("save")).on_press(Message::SaveNew))
                        .align_y(Alignment::Center),
                );
            root = root.push(form);
        }

        // Website Logins
        let filtered_logins: Vec<&CredentialItem> = self
            .snapshot
            .logins
            .iter()
            .filter(|item| self.matches_search(item))
            .collect();

        let mut logins_block = column::with_capacity(2).spacing(8);
        logins_block = logins_block.push(
            container(
                text::caption_heading(fl!("passwords-logins"))
                    .class(crate::theme::secondary_text()),
            )
            .padding([0, 4]),
        );
        if filtered_logins.is_empty() {
            logins_block = logins_block.push(crate::widget::yuos_list_column().add(
                text::caption(if self.loading {
                    fl!("passwords-loading")
                } else {
                    fl!("passwords-empty")
                })
                .class(crate::theme::secondary_text()),
            ));
        } else {
            let mut list = crate::widget::yuos_list_column();
            for item in filtered_logins {
                list = list.add(self.render_login_row(item));
            }
            logins_block = logins_block.push(list);
        }
        root = root.push(logins_block);

        // System & Agent Credentials
        let filtered_others: Vec<&CredentialItem> = self
            .snapshot
            .others
            .iter()
            .filter(|item| self.matches_search(item))
            .collect();

        if !filtered_others.is_empty() {
            let mut others_block = column::with_capacity(2).spacing(8);
            others_block = others_block.push(
                container(
                    text::caption_heading(fl!("passwords-credentials"))
                        .class(crate::theme::secondary_text()),
                )
                .padding([0, 4]),
            );
            let mut list = crate::widget::yuos_list_column();
            for item in filtered_others {
                list = list.add(self.render_generic_row(item));
            }
            others_block = others_block.push(list);
            root = root.push(others_block);
        }

        root.into()
    }

    fn render_login_row<'a>(&'a self, item: &'a CredentialItem) -> Element<'a, Message> {
        let key = item_key(&item.namespace, &item.name);
        let revealed = self.revealed.get(&key);
        let copied = self.copied_key.as_deref() == Some(key.as_str());
        let title = item
            .title
            .as_deref()
            .or(item.origin.as_deref())
            .unwrap_or(&item.name);
        let subtitle = match (item.username.as_deref(), item.origin.as_deref()) {
            (Some(u), Some(o)) if !u.is_empty() => format!("{u} · {o}"),
            (Some(u), _) if !u.is_empty() => u.to_string(),
            (_, Some(o)) => o.to_string(),
            _ => item.name.clone(),
        };
        let access = item.agent_access.as_deref().unwrap_or("deny");
        let next = next_agent_access(Some(access)).to_string();

        let mut left = column::with_capacity(3)
            .spacing(2)
            .width(Length::Fill)
            .push(text::body(title))
            .push(text::caption(subtitle).class(crate::theme::secondary_text()));
        if let Some(secret) = revealed {
            left = left.push(text::monotext(secret));
        }

        let actions = row::with_capacity(4)
            .spacing(6)
            .align_y(Alignment::Center)
            .push(button::standard(agent_access_label(access)).on_press(Message::CycleAccess {
                namespace: item.namespace.clone(),
                name: item.name.clone(),
                next,
            }))
            .push(
                button::standard(if copied {
                    fl!("passwords-copied")
                } else {
                    fl!("passwords-copy")
                })
                .on_press(Message::CopySecret {
                    namespace: item.namespace.clone(),
                    name: item.name.clone(),
                }),
            )
            .push(
                button::standard(if revealed.is_some() {
                    fl!("passwords-hide")
                } else {
                    fl!("passwords-show")
                })
                .on_press(Message::ToggleReveal {
                    namespace: item.namespace.clone(),
                    name: item.name.clone(),
                }),
            )
            .push(button::destructive(fl!("passwords-delete")).on_press(Message::Delete {
                namespace: item.namespace.clone(),
                name: item.name.clone(),
            }));

        row::with_capacity(2)
            .spacing(12)
            .align_y(Alignment::Center)
            .push(left)
            .push(actions)
            .into()
    }

    fn render_generic_row<'a>(&'a self, item: &'a CredentialItem) -> Element<'a, Message> {
        let key = item_key(&item.namespace, &item.name);
        let revealed = self.revealed.get(&key);
        let copied = self.copied_key.as_deref() == Some(key.as_str());
        let protection = if item.key_source.as_deref() == Some("secret-service") {
            "Keyring"
        } else {
            "Legacy"
        };
        let subtitle = format!("{} · Tier {} · {}", item.namespace, item.min_tier, protection);

        let mut left = column::with_capacity(3)
            .spacing(2)
            .width(Length::Fill)
            .push(text::body(&item.name))
            .push(text::caption(subtitle).class(crate::theme::secondary_text()));
        if let Some(secret) = revealed {
            left = left.push(text::monotext(secret));
        }

        let actions = row::with_capacity(3)
            .spacing(6)
            .align_y(Alignment::Center)
            .push(
                button::standard(if copied {
                    fl!("passwords-copied")
                } else {
                    fl!("passwords-copy")
                })
                .on_press(Message::CopySecret {
                    namespace: item.namespace.clone(),
                    name: item.name.clone(),
                }),
            )
            .push(
                button::standard(if revealed.is_some() {
                    fl!("passwords-hide")
                } else {
                    fl!("passwords-show")
                })
                .on_press(Message::ToggleReveal {
                    namespace: item.namespace.clone(),
                    name: item.name.clone(),
                }),
            )
            .push(button::destructive(fl!("passwords-delete")).on_press(Message::Delete {
                namespace: item.namespace.clone(),
                name: item.name.clone(),
            }));

        row::with_capacity(2)
            .spacing(12)
            .align_y(Alignment::Center)
            .push(left)
            .push(actions)
            .into()
    }
}
