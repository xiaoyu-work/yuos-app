// SPDX-License-Identifier: GPL-3.0-only

//! Calendar accounts backed by Yu OS credentials. Google and Microsoft use the
//! OS OAuth tokens; CalDAV passwords live in Calendar's own credential namespace.

mod dav;
mod google;
mod graph;
mod subscription;
pub mod view;

pub use subscription::subscription;

use std::io::Write;
use std::os::unix::net::UnixStream;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{features::event::model::Event, fl};

pub const GOOGLE_TOKEN: &str = "GOOGLE_ACCESS_TOKEN";
pub const MICROSOFT_TOKEN: &str = "MICROSOFT_ACCESS_TOKEN";
const CREDENTIAL_NAMESPACE: &str = "default";
const ACCOUNTS_FILE: &str = "caldav-accounts.json";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Provider {
    Google,
    Microsoft,
}

impl Provider {
    pub const ALL: [Self; 2] = [Self::Google, Self::Microsoft];

    pub fn id(self) -> &'static str {
        match self {
            Self::Google => "google",
            Self::Microsoft => "microsoft",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Google => "Google",
            Self::Microsoft => "Microsoft",
        }
    }

    pub fn account_id(self) -> Uuid {
        Uuid::new_v5(&Uuid::NAMESPACE_URL, format!("yuos-calendar:{}", self.id()).as_bytes())
    }

    fn token(self) -> &'static str {
        match self {
            Self::Google => GOOGLE_TOKEN,
            Self::Microsoft => MICROSOFT_TOKEN,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FormField {
    Url,
    Username,
    Password,
}

/// Calendar's local view of a connected account.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Account {
    pub id: Uuid,
    pub email: Option<String>,
    pub provider: String,
    pub server: Option<String>,
}

impl Account {
    pub fn address(&self) -> Option<&str> {
        self.email
            .as_deref()
            .filter(|email| !email.is_empty())
            .or(self.server.as_deref())
    }

    pub fn provider_label(&self) -> &str {
        match self.provider.as_str() {
            "google" => "Google",
            "microsoft" => "Microsoft",
            "caldav" | "custom-caldav" => "CalDAV",
            provider => provider,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Error {
    StorageUnavailable,
    Configuration(String),
    Authentication(String),
    NeedsReauth,
    ServerAccessDenied,
    GoogleAccessDenied,
    GoogleApiDisabled,
    GoogleInsufficientScope,
    Cancelled,
    Failed,
    Unsupported,
    MicrosoftAccessDenied,
    Storage(String),
}

impl Error {
    pub fn text(&self) -> String {
        match self {
            Self::StorageUnavailable => fl!("accounts-error-unavailable"),
            Self::NeedsReauth => fl!("accounts-error-needs-reauth"),
            Self::ServerAccessDenied => fl!("accounts-error-server-denied"),
            Self::GoogleAccessDenied => fl!("accounts-error-google-denied"),
            Self::GoogleApiDisabled => fl!("accounts-error-google-api-disabled"),
            Self::GoogleInsufficientScope => fl!("accounts-error-google-scope"),
            Self::Failed => fl!("accounts-error-failed"),
            Self::Unsupported => fl!("accounts-error-unsupported"),
            Self::MicrosoftAccessDenied => fl!("accounts-error-microsoft-denied"),
            Self::Configuration(message)
            | Self::Authentication(message)
            | Self::Storage(message) => message.clone(),
            Self::Cancelled => "Sign-in was cancelled.".into(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Calendar {
    pub id: String,
    pub name: String,
    pub sync_token: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub calendars: Vec<Calendar>,
    pub events: Vec<Event>,
}

pub async fn sync(account: &Account, previous: Snapshot) -> Result<Snapshot, Error> {
    match account.provider.as_str() {
        "microsoft" => graph::sync(account).await,
        "google" => google::sync(account).await,
        _ => dav::sync(account, previous).await,
    }
}

#[derive(Clone, Debug)]
pub enum AccountsAction {
    Discover,
    Discovered(Result<Discovery, Error>),
    OpenAccounts,
    CloseAccounts,
    SetLocallyEnabled(Uuid, bool),
    Sync(Uuid),
    Synced(Uuid, u64, Result<Snapshot, Error>),
    SignIn(Provider),
    Remove(Uuid),
    Removed(Result<Uuid, String>),
    AddCalDav,
    FormFieldChanged(FormField, String),
    SubmitCalDav,
    CalDavAdded(Result<(), String>),
    CancelForm,
}

#[derive(Clone, Debug, Default)]
pub struct AccountForm {
    pub url: String,
    pub username: String,
    pub password: String,
}

#[derive(Clone, Debug)]
pub struct Discovery {
    pub accounts: Vec<Account>,
}

/// Basic credentials for one CalDAV collection home.
pub(crate) struct Credentials {
    pub url: String,
    pub username: String,
    pub password: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
struct CalDavAccount {
    id: Uuid,
    url: String,
    username: String,
}

fn password_name(id: Uuid) -> String {
    format!("CALDAV_PASSWORD_{}", id.simple())
}

fn accounts_path() -> Result<std::path::PathBuf, Error> {
    crate::shared::storage::data_dir()
        .map(|root| root.join(ACCOUNTS_FILE))
        .map_err(|error| Error::Storage(error.to_string()))
}

fn load_caldav_accounts() -> Result<Vec<CalDavAccount>, Error> {
    let path = accounts_path()?;
    match std::fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|error| Error::Storage(error.to_string())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(Error::Storage(error.to_string())),
    }
}

fn save_caldav_accounts(accounts: &[CalDavAccount]) -> Result<(), Error> {
    crate::shared::storage::write_json_atomic(&accounts_path()?, &accounts)
        .map_err(|error| Error::Storage(error.to_string()))
}

fn server_label(url: &str) -> Option<String> {
    reqwest::Url::parse(url).ok().and_then(|url| {
        url.host_str().map(|host| {
            url.port()
                .map_or_else(|| host.to_owned(), |port| format!("{host}:{port}"))
        })
    })
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Error> + Send + 'static,
) -> Result<T, Error> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| Error::Failed)?
}

/// Loads an OS-managed OAuth access token. The OS refreshes expired tokens.
pub fn load_token(provider: Provider) -> Option<String> {
    yuos_sdk::app::secret(provider.token(), CREDENTIAL_NAMESPACE)
        .ok()
        .filter(|token| !token.is_empty())
}

pub(crate) async fn access_token(provider: Provider) -> Result<String, Error> {
    blocking(move || load_token(provider).ok_or(Error::NeedsReauth)).await
}

pub(crate) async fn caldav_credentials(account: &Account) -> Result<Credentials, Error> {
    let id = account.id;
    blocking(move || {
        let stored = load_caldav_accounts()?
            .into_iter()
            .find(|entry| entry.id == id)
            .ok_or(Error::NeedsReauth)?;
        let namespace = std::env::var("YUOS_APP_ID").unwrap_or_else(|_| "calendar".into());
        let password = yuos_sdk::app::secret(&password_name(id), &namespace)
            .map_err(|_| Error::NeedsReauth)?;
        Ok(Credentials {
            url: stored.url,
            username: stored.username,
            password,
        })
    })
    .await
}

pub async fn discover() -> Result<Discovery, Error> {
    blocking(|| {
        let mut accounts: Vec<Account> = Provider::ALL
            .into_iter()
            .filter(|provider| load_token(*provider).is_some())
            .map(|provider| Account {
                id: provider.account_id(),
                email: None,
                provider: provider.id().into(),
                server: None,
            })
            .collect();
        accounts.extend(load_caldav_accounts()?.into_iter().map(|entry| Account {
            id: entry.id,
            email: Some(entry.username),
            provider: "caldav".into(),
            server: server_label(&entry.url),
        }));
        Ok(Discovery { accounts })
    })
    .await
}

pub async fn add_caldav(form: AccountForm) -> Result<(), Error> {
    let url = reqwest::Url::parse(form.url.trim()).map_err(|_| Error::Unsupported)?;
    if url.scheme() != "https" || form.username.trim().is_empty() || form.password.is_empty() {
        return Err(Error::Unsupported);
    }
    let entry = CalDavAccount {
        id: Uuid::new_v4(),
        url: url.to_string(),
        username: form.username.trim().to_owned(),
    };
    let password = form.password.clone();
    let credentials = Credentials {
        url: entry.url.clone(),
        username: entry.username.clone(),
        password: form.password,
    };
    dav::verify(&credentials).await?;
    blocking(move || {
        yuos_sdk::app::store_secret(&password_name(entry.id), &password)
            .map_err(|error| Error::Storage(error.to_string()))?;
        let mut accounts = load_caldav_accounts()?;
        accounts.push(entry);
        save_caldav_accounts(&accounts)
    })
    .await
}

pub async fn remove(id: Uuid) -> Result<Uuid, Error> {
    blocking(move || {
        let mut accounts = load_caldav_accounts()?;
        let before = accounts.len();
        accounts.retain(|entry| entry.id != id);
        if accounts.len() == before {
            return Err(Error::Failed);
        }
        yuos_sdk::app::revoke_secret(&password_name(id))
            .map_err(|error| Error::Storage(error.to_string()))?;
        save_caldav_accounts(&accounts)?;
        Ok(id)
    })
    .await
}

/// Starts the OS OAuth sign-in in a terminal, as Settings does.
pub fn sign_in(provider: Provider) -> Result<(), Error> {
    let command = format!(
        "yuos-term -e sh -c 'yu credential oauth-login {}; printf \"\\n[Enter]\"; read _'",
        provider.id()
    );
    hypr_exec(&command).map_err(Error::Authentication)
}

fn hypr_exec(command: &str) -> Result<(), String> {
    use std::io::Read;

    let runtime = std::env::var("XDG_RUNTIME_DIR").map_err(|_| "XDG_RUNTIME_DIR is not set".to_string())?;
    let signature = std::env::var("HYPRLAND_INSTANCE_SIGNATURE")
        .map_err(|_| "Hyprland is not running".to_string())?;
    let socket = std::path::Path::new(&runtime)
        .join("hypr")
        .join(signature)
        .join(".socket.sock");
    let mut stream = UnixStream::connect(socket).map_err(|error| error.to_string())?;
    stream
        .write_all(format!("eval hl.exec_cmd({command:?})").as_bytes())
        .map_err(|error| error.to_string())?;
    let _ = stream.shutdown(std::net::Shutdown::Write);
    let mut reply = String::new();
    stream.read_to_string(&mut reply).map_err(|error| error.to_string())?;
    if reply.trim() == "ok" {
        Ok(())
    } else {
        Err(reply.trim().to_owned())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SyncStatus {
    Running {
        request_id: u64,
        previous_error: Option<Error>,
    },
    Finished(std::time::Instant, Option<Error>),
}

impl SyncStatus {
    pub fn error(&self) -> Option<Error> {
        match self {
            Self::Running { previous_error, .. } => previous_error.clone(),
            Self::Finished(_, error) => error.clone(),
        }
    }
}
