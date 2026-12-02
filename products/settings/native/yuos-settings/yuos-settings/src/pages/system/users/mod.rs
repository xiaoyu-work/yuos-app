// Copyright 2024 System76 <info@system76.com>
// SPDX-License-Identifier: GPL-3.0-only

mod getent;

use crate::pages;
use cosmic::{
    Apply, Element,
    cosmic_theme::palette::WithAlpha,
    dialog::file_chooser,
    iced::{Alignment, Length},
    widget::{self, column, icon, list, row, settings, space::horizontal},
};
use crate::widget::text;
use yuos_settings_page::{self as page, Section, section};
use image::GenericImageView;
use pwhash::{bcrypt, md5_crypt, sha256_crypt, sha512_crypt};
use regex::Regex;
use slotmap::SlotMap;
use std::{
    collections::HashMap,
    fs::File,
    future::Future,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    sync::Arc,
};
use url::Url;
use zbus_polkit::policykit1::CheckAuthorizationFlags;

const DEFAULT_ICON_FILE: &str = "/usr/share/yuos/avatars/robot.png";
const BUILTIN_AVATARS: &[&str] = &[
    "/usr/share/yuos/avatars/fox.png",
    "/usr/share/yuos/avatars/frog.png",
    "/usr/share/yuos/avatars/penguin.png",
    "/usr/share/yuos/avatars/rabbit.png",
    "/usr/share/yuos/avatars/robot.png",
    "/usr/share/yuos/avatars/star.png",
];
const USERS_ADMIN_POLKIT_POLICY_ID: &str = "org.freedesktop.accounts.user-administration";

// AccountsService has a hard limit of 1MB for icon files
// https://gitlab.freedesktop.org/accountsservice/accountsservice/-/blob/main/src/user.c#L3131
const MAX_ICON_SIZE_BYTES: u64 = 1_048_576;
// Use a smaller threshold to ensure compressed images stay under the limit
const ICON_SIZE_THRESHOLD: u64 = 900_000; // 900KB
// Target dimensions for resized profile icons
const TARGET_ICON_SIZE: u32 = 512;

#[derive(Clone, Debug, Default)]
pub struct User {
    id: u64,
    profile_icon: Option<icon::Handle>,
    profile_icon_path: Option<PathBuf>,
    full_name: String,
    username: String,
    password: String,
    password_confirm: String,
    full_name_edit: bool,
    username_edit: bool,
    is_admin: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditorField {
    FullName,
    Username,
}

#[derive(Clone, Debug)]
pub enum Dialog {
    AddNewUser(User),
    UpdatePassword(User),
}

#[derive(Clone, Debug)]
pub struct Page {
    on_enter_handle: Option<cosmic::iced::task::Handle>,
    current_user_id: u64,
    entity: page::Entity,
    users: Vec<User>,
    selected_user_idx: Option<usize>,
    dialog: Option<Dialog>,
    default_icon: icon::Handle,
    builtin_avatars: Vec<(PathBuf, icon::Handle)>,
    password_label: String,
    password_confirm_label: String,
    username_label: String,
    fullname_label: String,
    password_hidden: bool,
    password_confirm_hidden: bool,
    error: Option<String>,
}

impl Default for Page {
    fn default() -> Self {
        let builtin_avatars = BUILTIN_AVATARS
            .iter()
            .map(|&path| {
                let pb = PathBuf::from(path);
                let handle = icon::from_path(pb.clone());
                (pb, handle)
            })
            .collect();
        Self {
            on_enter_handle: None,
            current_user_id: 0,
            entity: page::Entity::default(),
            users: Vec::default(),
            selected_user_idx: None,
            dialog: None,
            default_icon: icon::from_path(PathBuf::from(DEFAULT_ICON_FILE)),
            builtin_avatars,
            password_label: crate::fl!("password"),
            password_confirm_label: crate::fl!("password-confirm"),
            username_label: crate::fl!("username"),
            fullname_label: crate::fl!("full-name"),
            password_hidden: true,
            password_confirm_hidden: true,
            error: None,
        }
    }
}
#[derive(Clone, Debug)]
pub enum Message {
    ApplyEdit(usize, EditorField),
    ChangedAccountType(u64, bool),
    DeletedUser(u64),
    Dialog(Option<Dialog>),
    Edit(usize, EditorField, String),
    Error(String),
    LoadedIcon(u64, PathBuf, icon::Handle),
    LoadPage(u64, Vec<User>),
    NewUser(String, String, String, bool),
    None,
    SelectBuiltinAvatar(u64, PathBuf),
    SelectProfileImage(u64),
    SelectedProfileImage(u64, Arc<Result<Url, file_chooser::Error>>),
    SelectUser(usize),
    SelectedUserDelete(u64),
    SelectedUserSetAdmin(u64, bool),
    ToggleEdit(usize, EditorField),
    TogglePasswordVisibility,
    TogglePasswordConfirmVisibility,
    SaveNewPassword(User),
}

impl From<Message> for crate::app::Message {
    fn from(message: Message) -> Self {
        crate::pages::Message::User(message).into()
    }
}

impl From<Message> for crate::pages::Message {
    fn from(message: Message) -> Self {
        crate::pages::Message::User(message)
    }
}

fn prepare_icon_file(path: &Path) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let metadata = std::fs::metadata(path)?;
    let file_size = metadata.len();

    tracing::debug!("Icon file size: {} bytes", file_size);

    if file_size <= ICON_SIZE_THRESHOLD {
        tracing::debug!("File size is acceptable, using original file");
        return Ok(path.to_path_buf());
    }

    tracing::info!(
        "Icon file is {} bytes, resizing to fit under 1MB limit",
        file_size
    );

    let img = image::open(path)?;
    let (width, height) = img.dimensions();

    tracing::debug!("Original image dimensions: {}x{}", width, height);

    let (new_width, new_height) = if width > height {
        let ratio = TARGET_ICON_SIZE as f32 / width as f32;
        (TARGET_ICON_SIZE, (height as f32 * ratio) as u32)
    } else {
        let ratio = TARGET_ICON_SIZE as f32 / height as f32;
        ((width as f32 * ratio) as u32, TARGET_ICON_SIZE)
    };

    tracing::debug!("Resizing to {}x{}", new_width, new_height);

    let resized = img.resize(new_width, new_height, image::imageops::FilterType::Lanczos3);

    // Create a temporary file for the resized icon
    let temp_dir = std::env::temp_dir();
    let temp_filename = format!("cosmic-settings-icon-{}.png", std::process::id());
    let temp_path = temp_dir.join(temp_filename);

    tracing::debug!("Saving resized icon to: {:?}", temp_path);

    resized.save(&temp_path)?;

    let new_size = std::fs::metadata(&temp_path)?.len();
    tracing::info!("Resized icon file size: {} bytes", new_size);

    if new_size > MAX_ICON_SIZE_BYTES {
        tracing::warn!("Resized file is still too large, but attempting anyway");
    }

    Ok(temp_path)
}

fn current_user_face_path() -> Option<PathBuf> {
    std::env::var_os("YUOS_OWNER_HOME")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .map(|home| home.join(".face"))
}

fn sync_current_user_face(uid: u64, icon_path: &Path) {
    if uid != rustix::process::getuid().as_raw() as u64 {
        return;
    }
    let Some(face_path) = current_user_face_path() else {
        return;
    };
    if let Ok(bytes) = std::fs::read(icon_path) {
        if std::fs::write(&face_path, &bytes).is_ok() {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&face_path, std::fs::Permissions::from_mode(0o644));
            }
        }
    }
}

fn match_builtin_avatar(path: &Path) -> Option<PathBuf> {
    if BUILTIN_AVATARS.iter().any(|&b| Path::new(b) == path) {
        return Some(path.to_path_buf());
    }
    let bytes = std::fs::read(path).ok()?;
    for &builtin in BUILTIN_AVATARS {
        let builtin_path = Path::new(builtin);
        if std::fs::read(builtin_path).ok().as_ref() == Some(&bytes) {
            return Some(builtin_path.to_path_buf());
        }
    }
    None
}

async fn apply_profile_image(uid: u64, path: PathBuf) -> Message {
    let icon_path = match prepare_icon_file(&path) {
        Ok(p) => p,
        Err(why) => return Message::Error(why.to_string()),
    };

    sync_current_user_face(uid, &icon_path);

    let conn = match zbus::Connection::system().await {
        Ok(conn) => conn,
        Err(why) => return Message::Error(why.to_string()),
    };

    let user = match accounts_zbus::UserProxy::from_uid(&conn, uid).await {
        Ok(user) => user,
        Err(why) => return Message::Error(why.to_string()),
    };

    let result = request_permission_on_denial(&conn, || {
        user.set_icon_file(icon_path.to_str().unwrap())
    })
    .await;

    if let Err(why) = result {
        return Message::Error(why.to_string());
    }

    let matched = match_builtin_avatar(&path).unwrap_or_else(|| path.clone());
    Message::LoadedIcon(uid, matched, icon::from_path(path))
}

impl page::Page<crate::pages::Message> for Page {
    fn set_id(&mut self, entity: page::Entity) {
        self.entity = entity;
    }

    fn content(
        &self,
        sections: &mut SlotMap<section::Entity, Section<crate::pages::Message>>,
    ) -> Option<page::Content> {
        Some(vec![sections.insert(user_list())])
    }

    fn info(&self) -> page::Info {
        page::Info::new("users", "system-users-symbolic")
            .title(fl!("users"))
            .description(fl!("xdg-entry-users-comment"))
    }

    fn dialog(&self) -> Option<Element<'_, pages::Message>> {
        let dialog = self.dialog.as_ref()?;

        let dialog_element = match dialog {
            Dialog::AddNewUser(user) => {
                let full_name_input = widget::container(
                    widget::text_input("", &user.full_name)
                        .label(&self.fullname_label)
                        .on_input(|value| {
                            Message::Dialog(Some(Dialog::AddNewUser(User {
                                full_name: value,
                                ..user.clone()
                            })))
                        }),
                );

                let username_input = widget::container(
                    widget::text_input("", &user.username)
                        .label(&self.username_label)
                        .on_input(|value| {
                            Message::Dialog(Some(Dialog::AddNewUser(User {
                                username: value,
                                ..user.clone()
                            })))
                        }),
                );

                let password_input = widget::container(
                    widget::secure_input(
                        "",
                        &user.password,
                        Some(Message::TogglePasswordVisibility),
                        self.password_hidden,
                    )
                    .label(&self.password_label)
                    .on_input(|value| {
                        Message::Dialog(Some(Dialog::AddNewUser(User {
                            password: value,
                            ..user.clone()
                        })))
                    }),
                );

                let password_confirm_input = widget::container(
                    widget::secure_input(
                        "",
                        &user.password_confirm,
                        Some(Message::TogglePasswordConfirmVisibility),
                        self.password_confirm_hidden,
                    )
                    .label(&self.password_confirm_label)
                    .on_input(|value| {
                        Message::Dialog(Some(Dialog::AddNewUser(User {
                            password_confirm: value,
                            ..user.clone()
                        })))
                    }),
                );

                let admin_toggler = widget::toggler(user.is_admin).on_toggle(|value| {
                    Message::Dialog(Some(Dialog::AddNewUser(User {
                        is_admin: value,
                        ..user.clone()
                    })))
                });

                // validation
                let mut validation_msg = String::new();
                let username_regex = Regex::new("^[a-z][a-z0-9-]{0,30}$").unwrap();
                let username_valid = username_regex.is_match(&user.username);
                let complete_maybe = if !username_valid && !user.username.is_empty() {
                    validation_msg = fl!("invalid-username");
                    None
                } else if user.password != user.password_confirm
                    && !user.password.is_empty()
                    && !user.password_confirm.is_empty()
                {
                    validation_msg = fl!("password-mismatch");
                    None
                } else if user.full_name.is_empty()
                    || user.username.is_empty()
                    || user.password.is_empty()
                    || user.password_confirm.is_empty()
                {
                    None
                } else {
                    Some(Message::NewUser(
                        user.username.clone(),
                        user.full_name.clone(),
                        user.password.clone(),
                        user.is_admin,
                    ))
                };

                let add_user_button = widget::button::suggested(fl!("add-user"))
                    .on_press_maybe(complete_maybe)
                    .apply(Element::from);

                let cancel_button =
                    widget::button::standard(fl!("cancel")).on_press(Message::Dialog(None));

                widget::dialog()
                    .title(fl!("add-user"))
                    .control(
                        widget::ListColumn::default()
                            .add(full_name_input)
                            .add(username_input)
                            .add(password_input)
                            .add(password_confirm_input)
                            .add(
                                row::with_capacity(3)
                                    .push(
                                        column::with_capacity(2)
                                            .push(text::body(crate::fl!("administrator")))
                                            .push(text::caption(crate::fl!(
                                                "administrator",
                                                "desc"
                                            )))
                                            .width(Length::Fill),
                                    )
                                    .push(horizontal().width(5.))
                                    .push(admin_toggler)
                                    .align_y(Alignment::Center),
                            ),
                    )
                    .primary_action(add_user_button)
                    .secondary_action(cancel_button)
                    .tertiary_action(crate::widget::text::body(validation_msg))
                    .apply(Element::from)
            }

            Dialog::UpdatePassword(user) => {
                let password_input = widget::container(
                    widget::secure_input(
                        "",
                        &user.password,
                        Some(Message::TogglePasswordVisibility),
                        self.password_hidden,
                    )
                    .label(&self.password_label)
                    .on_input(|value| {
                        Message::Dialog(Some(Dialog::UpdatePassword(User {
                            password: value,
                            ..user.clone()
                        })))
                    }),
                );

                let password_confirm_input = widget::container(
                    widget::secure_input(
                        "",
                        &user.password_confirm,
                        Some(Message::TogglePasswordConfirmVisibility),
                        self.password_confirm_hidden,
                    )
                    .label(&self.password_confirm_label)
                    .on_input(|value| {
                        Message::Dialog(Some(Dialog::UpdatePassword(User {
                            password_confirm: value,
                            ..user.clone()
                        })))
                    }),
                );

                // validation
                let mut validation_msg = String::new();
                let complete_maybe = if user.password != user.password_confirm
                    && !user.password.is_empty()
                    && !user.password_confirm.is_empty()
                {
                    validation_msg = fl!("password-mismatch");
                    None
                } else if user.password.is_empty() || user.password_confirm.is_empty() {
                    None
                } else {
                    Some(Message::SaveNewPassword(user.clone()))
                };

                let save_button = widget::button::suggested(fl!("save"))
                    .on_press_maybe(complete_maybe)
                    .apply(Element::from);

                let cancel_button =
                    widget::button::standard(fl!("cancel")).on_press(Message::Dialog(None));

                widget::dialog()
                    .title(fl!("change-password"))
                    .control(
                        widget::ListColumn::default()
                            .add(password_input)
                            .add(password_confirm_input),
                    )
                    .primary_action(save_button)
                    .secondary_action(cancel_button)
                    .tertiary_action(crate::widget::text::body(validation_msg))
                    .apply(Element::from)
            }
        };

        dialog_element.map(crate::pages::Message::User).into()
    }

    fn on_enter(&mut self) -> cosmic::Task<crate::pages::Message> {
        if let Some(handle) = self.on_enter_handle.take() {
            handle.abort();
        }

        let (task, handle) = cosmic::task::future(async { Self::reload().await }).abortable();
        self.on_enter_handle = Some(handle);
        task
    }

    fn on_leave(&mut self) -> cosmic::Task<crate::pages::Message> {
        if let Some(handle) = self.on_enter_handle.take() {
            handle.abort();
        }

        cosmic::Task::none()
    }
}

impl Page {
    pub async fn reload() -> Message {
        let passwd_users = getent::passwd(uid_range());
        let mut users = Vec::with_capacity(passwd_users.len());
        let groups = getent::group();

        let uid = rustix::process::getuid().as_raw() as u64;

        let admin_group = groups.iter().find(|g| &*g.name == "sudo");

        let conn = match zbus::Connection::system().await {
            Ok(conn) => conn,
            Err(why) => return Message::Error(why.to_string()),
        };

        for user in passwd_users {
            let Ok(user_proxy) = accounts_zbus::UserProxy::from_uid(&conn, user.uid).await else {
                continue;
            };

            let raw_icon_path = user_proxy
                .icon_file()
                .await
                .ok()
                .map(PathBuf::from)
                .filter(|p| p.is_file())
                .or_else(|| {
                    (user.uid == uid)
                        .then(current_user_face_path)
                        .flatten()
                        .filter(|p| p.is_file())
                });
            let profile_icon_path = raw_icon_path
                .as_deref()
                .and_then(match_builtin_avatar)
                .or_else(|| raw_icon_path.clone());
            let profile_icon = raw_icon_path.map(icon::from_path);

            users.push(User {
                id: user.uid,
                profile_icon,
                profile_icon_path,
                is_admin: match user_proxy.account_type().await {
                    Ok(1) => true,
                    Ok(_) => false,
                    Err(_) => admin_group.is_some_and(|group| group.users.contains(&user.username)),
                },
                username: String::from(user.username),
                full_name: String::from(user.full_name),
                password: String::new(),
                password_confirm: String::new(),
                full_name_edit: false,
                username_edit: false,
            });
        }

        Message::LoadPage(uid, users)
    }

    pub fn update(&mut self, message: Message) -> cosmic::Task<crate::app::Message> {
        match message {
            Message::None => (),

            Message::Error(why) => {
                tracing::error!(why);
                self.error = Some(why);
            }

            Message::ChangedAccountType(uid, is_admin) => {
                for user in &mut self.users {
                    if user.id == uid {
                        user.is_admin = is_admin;
                        return cosmic::Task::none();
                    }
                }
            }

            Message::LoadedIcon(uid, path, handle) => {
                for user in &mut self.users {
                    if user.id == uid {
                        user.profile_icon_path = Some(path);
                        user.profile_icon = Some(handle);
                        return cosmic::Task::none();
                    }
                }
            }

            Message::SelectBuiltinAvatar(uid, path) => {
                return cosmic::task::future(async move { apply_profile_image(uid, path).await });
            }

            Message::SelectProfileImage(uid) => {
                return cosmic::task::future(async move {
                    let dialog_result = file_chooser::open::Dialog::new()
                        .title(fl!("users", "profile-add"))
                        .accept_label(fl!("dialog-add"))
                        .modal(false)
                        .open_file()
                        .await
                        .map(|response| response.url().to_owned());

                    Message::SelectedProfileImage(uid, Arc::new(dialog_result))
                });
            }

            Message::SelectedProfileImage(uid, image_result) => {
                let url = match Arc::into_inner(image_result).unwrap() {
                    Ok(url) => url,
                    Err(file_chooser::Error::Cancelled) => return cosmic::Task::none(),
                    Err(why) => {
                        return self.update(Message::Error(why.to_string()));
                    }
                };

                return cosmic::task::future(async move {
                    let Ok(path) = url.to_file_path() else {
                        return Message::Error(format!("{url} is not a local file"));
                    };
                    apply_profile_image(uid, path).await
                });
            }

            Message::Edit(id, field, value) => {
                if let Some(user) = self.users.get_mut(id) {
                    match field {
                        EditorField::FullName => user.full_name = value,
                        EditorField::Username => user.username = value,
                    }
                }
            }

            Message::ToggleEdit(id, field) => {
                if let Some(user) = self.users.get_mut(id) {
                    match field {
                        EditorField::FullName => user.full_name_edit = !user.full_name_edit,
                        EditorField::Username => user.username_edit = !user.username_edit,
                    }
                }
            }

            Message::TogglePasswordVisibility => {
                self.password_hidden = !self.password_hidden;
            }
            Message::TogglePasswordConfirmVisibility => {
                self.password_confirm_hidden = !self.password_confirm_hidden;
            }

            Message::ApplyEdit(id, field) => {
                if let Some(user) = self.users.get_mut(id) {
                    let uid = user.id;

                    match field {
                        EditorField::FullName => {
                            if user.full_name_edit {
                                let full_name = user.full_name.clone();

                                return cosmic::task::future(async move {
                                    let result = async {
                                        let conn = zbus::Connection::system().await?;
                                        let user =
                                            accounts_zbus::UserProxy::from_uid(&conn, uid).await?;
                                        request_permission_on_denial(&conn, || {
                                            user.set_real_name(&full_name)
                                        })
                                        .await
                                    }
                                    .await;
                                    match result {
                                        Ok(()) => Message::None,
                                        Err(why) => Message::Error(why.to_string()),
                                    }
                                });
                            }
                        }

                        EditorField::Username => {
                            if user.username_edit {
                                let username = user.username.clone();

                                return cosmic::task::future(async move {
                                    let result = async {
                                        let conn = zbus::Connection::system().await?;
                                        let user =
                                            accounts_zbus::UserProxy::from_uid(&conn, uid).await?;
                                        request_permission_on_denial(&conn, || {
                                            user.set_user_name(&username)
                                        })
                                        .await
                                    }
                                    .await;
                                    match result {
                                        Ok(()) => Message::None,
                                        Err(why) => Message::Error(why.to_string()),
                                    }
                                });
                            }
                        }
                    }
                }
            }

            Message::SaveNewPassword(user) => {
                self.dialog = None;

                let uid = user.id;
                let password_hashed = hash_password(&user.password);

                return cosmic::task::future(async move {
                    let result = async {
                        let conn = zbus::Connection::system().await?;
                        let user = accounts_zbus::UserProxy::from_uid(&conn, uid).await?;
                        request_permission_on_denial(&conn, || {
                            user.set_password(&password_hashed, "")
                        })
                        .await
                    }
                    .await;
                    match result {
                        Ok(()) => Message::None,
                        Err(why) => Message::Error(why.to_string()),
                    }
                });
            }

            Message::LoadPage(uid, users) => {
                self.error = None;
                self.current_user_id = uid;
                if self.selected_user_idx.is_none() && !users.is_empty() {
                    self.selected_user_idx = Some(
                        users.iter().position(|u| u.id == uid).unwrap_or(0),
                    );
                }
                self.users = users;
            }

            Message::SelectUser(user_idx) => {
                match self.selected_user_idx {
                    Some(currently_selected_idx) if currently_selected_idx == user_idx => {
                        self.selected_user_idx = None;
                    }
                    _ => {
                        self.selected_user_idx = Some(user_idx);
                    }
                };
            }

            Message::SelectedUserDelete(uid) => {
                return cosmic::task::future(async move {
                    let conn = match zbus::Connection::system().await {
                        Ok(conn) => conn,
                        Err(why) => return Message::Error(why.to_string()),
                    };

                    let accounts = match accounts_zbus::AccountsProxy::new(&conn).await {
                        Ok(accounts) => accounts,
                        Err(why) => return Message::Error(why.to_string()),
                    };

                    let result = request_permission_on_denial(&conn, || {
                        accounts.delete_user(uid as i64, false)
                    })
                    .await;

                    if let Err(why) = result {
                        return Message::Error(why.to_string());
                    }

                    Message::DeletedUser(uid)
                });
            }

            Message::DeletedUser(uid) => {
                self.users.retain(|user| user.id != uid);
            }

            Message::Dialog(dialog) => {
                self.password_hidden = true;
                self.password_confirm_hidden = true;
                self.dialog = dialog;
            }

            Message::NewUser(username, full_name, password, is_admin) => {
                self.dialog = None;

                return cosmic::task::future(async move {
                    let conn = match zbus::Connection::system().await {
                        Ok(conn) => conn,
                        Err(why) => return Message::Error(why.to_string()),
                    };

                    let accounts = match accounts_zbus::AccountsProxy::new(&conn).await {
                        Ok(accounts) => accounts,
                        Err(why) => return Message::Error(why.to_string()),
                    };

                    let user_result = request_permission_on_denial(&conn, || {
                        accounts.create_user(&username, &full_name, if is_admin { 1 } else { 0 })
                    })
                    .await;

                    let user_object_path = match user_result {
                        Ok(path) => path,

                        Err(why) => {
                            return Message::Error(why.to_string());
                        }
                    };

                    let password_hashed = hash_password(&password);
                    match accounts_zbus::UserProxy::new(&conn, user_object_path).await {
                        Ok(user) => {
                            if let Err(why) = user.set_password(&password_hashed, "").await {
                                return Message::Error(why.to_string());
                            }
                            _ = user.set_icon_file(DEFAULT_ICON_FILE).await
                        }

                        Err(why) => return Message::Error(why.to_string()),
                    }

                    Self::reload().await
                });
            }

            Message::SelectedUserSetAdmin(uid, is_admin) => {
                return cosmic::task::future(async move {
                    let conn = match zbus::Connection::system().await {
                        Ok(conn) => conn,
                        Err(why) => return Message::Error(why.to_string()),
                    };

                    let user = match accounts_zbus::UserProxy::from_uid(&conn, uid).await {
                        Ok(user) => user,
                        Err(why) => return Message::Error(why.to_string()),
                    };

                    let result = request_permission_on_denial(&conn, || async {
                        user.set_account_type(if is_admin { 1 } else { 0 }).await
                    })
                    .await;

                    if let Err(why) = result {
                        return Message::Error(why.to_string());
                    }

                    Message::ChangedAccountType(uid, is_admin)
                });
            }
        };

        cosmic::Task::none()
    }
}

impl page::AutoBind<crate::pages::Message> for Page {}

fn avatar_button_style(selected: bool) -> cosmic::theme::Button {
    let style = move |focused: bool, theme: &cosmic::Theme, hovered: bool| {
        let cosmic = theme.cosmic();
        cosmic::widget::button::Style {
            background: Some(cosmic::iced::Background::Color(if selected {
                cosmic.accent.base.with_alpha(0.16).into()
            } else if hovered {
                cosmic.on_bg_color().with_alpha(0.08).into()
            } else {
                cosmic::iced::Color::TRANSPARENT
            })),
            border_radius: 999.0.into(),
            border_width: if selected { 2.0 } else { 1.0 },
            border_color: if selected {
                cosmic.accent.base.into()
            } else {
                cosmic.on_bg_color().with_alpha(0.15).into()
            },
            outline_width: if focused { 1.5 } else { 0.0 },
            outline_color: cosmic.accent.base.into(),
            icon_color: Some(cosmic.on_bg_color().into()),
            text_color: Some(cosmic.on_bg_color().into()),
            ..Default::default()
        }
    };
    cosmic::theme::Button::Custom {
        active: Box::new(move |focused, theme| style(focused, theme, false)),
        hovered: Box::new(move |focused, theme| style(focused, theme, true)),
        pressed: Box::new(move |focused, theme| style(focused, theme, true)),
        disabled: Box::new(move |theme| style(false, theme, false)),
    }
}

fn user_list() -> Section<crate::pages::Message> {
    crate::slab!(descriptions {
        user_type_standard = fl!("users", "standard");
        user_type_admin = fl!("users", "admin");
    });

    Section::default()
        .descriptions(descriptions)
        .view::<Page>(move |_binder, page, section| {
            let descriptions = &section.descriptions;
            let space_xxs = cosmic::theme::spacing().space_xxs;

            let users_list = page
                .users
                .iter()
                .enumerate()
                .map(|(idx, user)| {
                    let expanded =
                        matches!(page.selected_user_idx, Some(user_idx) if user_idx == idx);

                    let username =
                        widget::editable_input("", &user.username, user.username_edit, move |_| {
                            Message::ToggleEdit(idx, EditorField::Username)
                        })
                        .on_input(move |name| Message::Edit(idx, EditorField::Username, name))
                        .on_submit(move |_| Message::ApplyEdit(idx, EditorField::Username))
                        .on_unfocus(Message::ApplyEdit(idx, EditorField::Username));

                    let password = widget::button::standard(fl!("change-password"))
                        .on_press(Message::Dialog(Some(Dialog::UpdatePassword(user.clone()))))
                        .apply(Element::from);

                    let fullname = widget::editable_input(
                        "",
                        &user.full_name,
                        user.full_name_edit,
                        move |_| Message::ToggleEdit(idx, EditorField::FullName),
                    )
                    .on_input(move |name| Message::Edit(idx, EditorField::FullName, name))
                    .on_submit(move |_| Message::ApplyEdit(idx, EditorField::FullName))
                    .on_unfocus(Message::ApplyEdit(idx, EditorField::FullName));

                    let fullname_text = text::body(if !user.full_name.is_empty() {
                        &user.full_name
                    } else {
                        &user.username
                    });

                    let account_type = text::caption(if user.is_admin {
                        &descriptions[user_type_admin]
                    } else {
                        &descriptions[user_type_standard]
                    });

                    let profile_icon_handle = user
                        .profile_icon
                        .clone()
                        .unwrap_or_else(|| page.default_icon.clone());

                    let profile_icon = widget::button::icon(profile_icon_handle)
                        .large()
                        .padding(0)
                        .class(cosmic::theme::Button::Standard)
                        .on_press(Message::SelectProfileImage(user.id));

                    let account_details_content = settings::item_row(vec![
                        widget::row::with_capacity(2)
                            .push(profile_icon)
                            .push(
                                column::with_capacity(2)
                                    .push(fullname_text)
                                    .push(account_type),
                            )
                            .align_y(Alignment::Center)
                            .spacing(space_xxs)
                            .width(Length::Fill)
                            .into(),
                        icon::from_name(if expanded {
                            "go-up-symbolic"
                        } else {
                            "go-down-symbolic"
                        })
                        .icon()
                        .size(16)
                        .into(),
                    ]);

                    let mut user_list = crate::widget::yuos_list_column().add(
                        list::button(account_details_content)
                            .selected(expanded)
                            .on_press(Message::SelectUser(idx)),
                    );

                    let is_custom_selected = user
                        .profile_icon_path
                        .as_deref()
                        .is_some_and(|p| !BUILTIN_AVATARS.iter().any(|&b| Path::new(b) == p));

                    let mut avatar_row =
                        widget::row::with_capacity(page.builtin_avatars.len() + 1)
                            .spacing(8)
                            .align_y(Alignment::Center);

                    for (avatar_path, avatar_handle) in &page.builtin_avatars {
                        let selected =
                            user.profile_icon_path.as_deref() == Some(avatar_path.as_path());
                        let path_clone = avatar_path.clone();
                        let btn = widget::button::custom(
                            widget::container(avatar_handle.clone().icon().size(36))
                                .width(Length::Fixed(40.0))
                                .height(Length::Fixed(40.0))
                                .align_x(Alignment::Center)
                                .align_y(Alignment::Center),
                        )
                        .padding(2)
                        .selected(selected)
                        .class(avatar_button_style(selected))
                        .on_press(Message::SelectBuiltinAvatar(user.id, path_clone));
                        avatar_row = avatar_row.push(btn);
                    }

                    let custom_btn = widget::button::custom(
                        widget::container(
                            icon::from_name("folder-pictures-symbolic").size(18).icon(),
                        )
                        .width(Length::Fixed(40.0))
                        .height(Length::Fixed(40.0))
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center),
                    )
                    .padding(2)
                    .selected(is_custom_selected)
                    .class(avatar_button_style(is_custom_selected))
                    .on_press(Message::SelectProfileImage(user.id));
                    avatar_row = avatar_row.push(custom_btn);

                    user_list = user_list.add(settings::item_row(vec![avatar_row.into()]));

                    if expanded {
                        user_list = user_list
                            .add(settings::item(&page.fullname_label, fullname))
                            .add(settings::item(&page.username_label, username))
                            .add(settings::item(&page.password_label, password))
                            .add(settings::item_row(vec![
                                column::with_capacity(2)
                                    .push(text::body(crate::fl!("administrator")))
                                    .push(text::caption(crate::fl!("administrator", "desc")))
                                    .width(Length::Fill)
                                    .into(),
                                horizontal().width(5.).into(),
                                widget::toggler(user.is_admin)
                                    .on_toggle(|enabled| {
                                        Message::SelectedUserSetAdmin(user.id, enabled)
                                    })
                                    .into(),
                            ]));

                        if page.users.len() > 1 {
                            user_list = user_list.add(settings::item_row(vec![
                                horizontal().width(Length::Fill).into(),
                                widget::button::destructive(crate::fl!("remove-user"))
                                    .on_press(Message::SelectedUserDelete(user.id))
                                    .into(),
                            ]));
                        }
                    }

                    Element::from(user_list)
                })
                .fold(
                    widget::column::with_capacity(page.users.len()),
                    |col, user| col.push(user),
                )
                .spacing(space_xxs)
                .width(Length::Fill);

            let add_user = widget::button::standard(crate::fl!("add-user"))
                .on_press(Message::Dialog(Some(Dialog::AddNewUser(User::default()))))
                .apply(widget::container)
                .width(Length::Fill)
                .align_x(Alignment::End);

            widget::column::with_capacity(3)
                .push_maybe(page.error.as_deref().map(crate::widget::text::body))
                .push(users_list)
                .push(add_user)
                .spacing(space_xxs)
                .apply(Element::from)
                .map(crate::pages::Message::User)
        })
}

async fn check_authorization(conn: &zbus::Connection) -> anyhow::Result<()> {
    let proxy = zbus_polkit::policykit1::AuthorityProxy::new(conn).await?;
    let subject = zbus_polkit::policykit1::Subject::new_for_owner(std::process::id(), None, None)?;
    proxy
        .check_authorization(
            &subject,
            USERS_ADMIN_POLKIT_POLICY_ID,
            &HashMap::new(),
            CheckAuthorizationFlags::AllowUserInteraction.into(),
            "",
        )
        .await?;
    Ok(())
}

fn uid_range() -> (u64, u64) {
    let (mut min, mut max) = (1000, 60000);
    let Ok(file) = std::fs::File::open("/etc/login.defs") else {
        return (min, max);
    };

    let mut reader = BufReader::new(file);
    let mut line = String::new();

    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => break,
            _ => (),
        }

        let line = line.trim();

        let variable = if line.starts_with("UID_MIN ") {
            &mut min
        } else if line.starts_with("UID_MAX ") {
            &mut max
        } else {
            continue;
        };

        if let Some(value) = line
            .split_ascii_whitespace()
            .nth(1)
            .and_then(|value| value.parse::<u64>().ok())
        {
            *variable = value;
        }
    }

    (min, max)
}

async fn request_permission_on_denial<T, Fun, Fut>(
    conn: &zbus::Connection,
    action: Fun,
) -> zbus::Result<T>
where
    Fun: Fn() -> Fut,
    Fut: Future<Output = zbus::Result<T>>,
{
    match action().await {
        Ok(value) => Ok(value),
        Err(why) => {
            if permission_was_denied(&why) {
                _ = check_authorization(conn).await;
                action().await
            } else {
                Err(why)
            }
        }
    }
}

fn permission_was_denied(result: &zbus::Error) -> bool {
    matches!(result, zbus::Error::MethodError(name, _, _) if name.as_str() == "org.freedesktop.Accounts.Error.PermissionDenied")
}

// TODO: Should we allow deprecated methods?
fn hash_password(password_plain: &str) -> String {
    #[allow(deprecated)]
    match get_encrypt_method().as_str() {
        "SHA512" => sha512_crypt::hash(password_plain).unwrap(),
        "SHA256" => sha256_crypt::hash(password_plain).unwrap(),
        "MD5" => md5_crypt::hash(password_plain).unwrap(),
        _ => bcrypt::hash(password_plain).unwrap(),
    }
}

// TODO: In the future loading in the whole login.defs file into an object might be handy?
// For now, just grabbing what we need
fn get_encrypt_method() -> String {
    let mut value = String::new();
    let login_defs = if let Ok(file) = File::open("/etc/login.defs") {
        file
    } else {
        return value;
    };
    let reader = BufReader::new(login_defs);

    for line in reader.lines().map_while(Result::ok) {
        if !line.trim().is_empty()
            && let Some(index) = line.find(|c: char| c.is_whitespace())
        {
            let key = line[0..index].trim();
            if key == "ENCRYPT_METHOD" {
                value = line[(index + 1)..].trim().to_string();
            }
        }
    }
    value
}
