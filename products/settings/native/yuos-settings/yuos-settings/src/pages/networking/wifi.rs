// Copyright 2024 System76 <info@system76.com>
// SPDX-License-Identifier: GPL-3.0-only

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, LazyLock},
};

use cosmic::{
    Apply, Element, Task,
    app::ContextDrawer,
    iced::core::text::Wrapping,
    iced::{Alignment, Length, widget::operation::focus_next},
    task,
    widget::{self, column, icon, space::horizontal, text_input::focus},
};
use yuos_settings_network_manager_subscription::{
    self as network_manager, NetworkManagerState,
    available_wifi::{AccessPoint, NetworkType},
    current_networks::ActiveConnectionInfo,
    dbus::interface::enums::ActiveConnectionState,
    nm_secret_agent,
};
use yuos_settings_page::{self as page, Section, section};
use futures::{SinkExt, StreamExt};
use secure_string::SecureString;
use tokio::sync::Mutex;

use crate::pages::networking::SecretSender;

pub static SECURE_INPUT_WIFI: LazyLock<widget::Id> = LazyLock::new(widget::Id::unique);

#[derive(Clone, Debug)]
pub enum Message {
    /// Add a network connection with nm-connection-editor
    AddNetwork,
    /// Cancels a dialog.
    CancelDialog,
    /// Connect to a WiFi network access point.
    Connect(network_manager::SSID),
    /// Connect with a password
    ConnectWithPassword,
    /// Settings for known connections.
    ConnectionSettings(BTreeMap<Box<str>, Box<str>>),
    /// Disconnect from an access point.
    Disconnect(network_manager::SSID),
    /// An error occurred.
    Error(String),
    /// Identity update from the dialog
    IdentityUpdate(String),
    /// Focus the secure input
    FocusSecureInput,
    /// Create a dialog to ask for confirmation on forgetting a connection.
    ForgetRequest(network_manager::SSID),
    /// Forget a known access point.
    Forget(network_manager::SSID),
    /// An update from the network manager daemon
    NetworkManager(network_manager::Event),
    /// An update from the secret agent
    SecretAgent(network_manager::nm_secret_agent::Event),
    /// Successfully connected to the system dbus.
    NetworkManagerConnect(zbus::Connection),
    /// Request an auth dialog
    PasswordRequest(network_manager::SSID),
    /// Update the password from the dialog
    PasswordUpdate(SecureString),
    /// Request QR code drawer for sharing WiFi credentials
    QRCodeRequest(network_manager::SSID),
    /// Selects a device to display connections from
    SelectDevice(Arc<network_manager::devices::DeviceInfo>),
    /// Opens settings page for the access point.
    Settings(network_manager::SSID),
    /// Identity submitted from the dialog
    SubmitIdentity,
    /// Toggles visibility of the password input
    TogglePasswordVisibility,
    /// Update NetworkManagerState
    UpdateState(NetworkManagerState),
    /// Update the devices lists
    UpdateDevices(Vec<network_manager::devices::DeviceInfo>),
    /// Display more options for an access point
    ViewMore(Option<network_manager::SSID>),
    /// Toggle WiFi access
    WiFiEnable(bool),
    /// Update search query for filtering networks
    SearchQuery(String),
}

impl From<Message> for crate::app::Message {
    fn from(message: Message) -> Self {
        crate::pages::Message::WiFi(message).into()
    }
}

impl From<Message> for crate::pages::Message {
    fn from(message: Message) -> Self {
        crate::pages::Message::WiFi(message)
    }
}

#[derive(Clone, Debug)]
enum WiFiDialog {
    Error(String),
    Forget(network_manager::SSID),
    Password {
        ssid: network_manager::SSID,
        identity: Option<String>,
        password: SecureString,
        password_hidden: bool,
        error: Option<String>,
        tx: SecretSender,
    },
}

/// QR code sharing context drawer state
#[derive(Clone, Debug, PartialEq, Eq)]
struct QRCodeDrawer {
    ssid: network_manager::SSID,
    password: Option<SecureString>,
    security_type: NetworkType,
}

#[derive(Debug, Default)]
pub struct Page {
    entity: page::Entity,
    nm_task: Option<tokio::sync::oneshot::Sender<()>>,
    secret_tx: Option<tokio::sync::mpsc::Sender<nm_secret_agent::Request>>,
    nm_state: Option<NmState>,
    /// When defined, displays connections for the specific device.
    active_device: Option<Arc<network_manager::devices::DeviceInfo>>,
    dialog: Option<WiFiDialog>,
    view_more_popup: Option<network_manager::SSID>,
    connecting: BTreeSet<network_manager::SSID>,
    ssid_to_uuid: BTreeMap<Box<str>, Box<str>>,
    /// Withhold device update if the view more popup is shown.
    withheld_devices: Option<Vec<network_manager::devices::DeviceInfo>>,
    /// Withhold state update if the view more popup is shown.
    withheld_state: Option<NetworkManagerState>,
    /// QR code data for WiFi sharing drawer
    qr_code_data: Option<widget::qr_code::Data>,
    /// QR code context drawer state
    qr_drawer: Option<QRCodeDrawer>,
    /// Search query for filtering WiFi networks
    search_query: String,
}

#[derive(Debug)]
pub struct NmState {
    conn: zbus::Connection,
    sender: futures::channel::mpsc::UnboundedSender<network_manager::Request>,
    state: network_manager::NetworkManagerState,
    devices: Vec<network_manager::devices::DeviceInfo>,
}

impl page::AutoBind<crate::pages::Message> for Page {}

impl page::Page<crate::pages::Message> for Page {
    fn set_id(&mut self, entity: page::Entity) {
        self.entity = entity;
    }

    fn info(&self) -> yuos_settings_page::Info {
        page::Info::new("wifi", "preferences-wireless-symbolic")
            .title(fl!("wifi"))
            .description(fl!("xdg-entry-wireless-comment"))
    }

    fn content(
        &self,
        sections: &mut slotmap::SlotMap<section::Entity, Section<crate::pages::Message>>,
    ) -> Option<page::Content> {
        Some(vec![sections.insert(devices_view())])
    }

    fn dialog(&'_ self) -> Option<Element<'_, crate::pages::Message>> {
        self.dialog.as_ref().map(|dialog| match dialog {
            WiFiDialog::Error(error) => widget::dialog()
                .title(fl!("network-and-wireless"))
                .body(error)
                .primary_action(dialog_button(
                    fl!("close"),
                    crate::theme::secondary_button(),
                    Message::CancelDialog,
                ))
                .apply(Element::from)
                .map(crate::pages::Message::WiFi),
            WiFiDialog::Password {
                ssid,
                password,
                identity,
                password_hidden,
                error,
                ..
            } => {
                let password = widget::text_input::secure_input(
                    fl!("password"),
                    password.unsecure(),
                    Some(Message::TogglePasswordVisibility),
                    *password_hidden,
                )
                .id(SECURE_INPUT_WIFI.clone())
                .style(crate::theme::text_input())
                .size(13.0)
                .on_input(|input| Message::PasswordUpdate(SecureString::from(input)))
                .on_submit(|_| Message::ConnectWithPassword);

                let primary_action = dialog_button(
                    fl!("connect"),
                    crate::theme::primary_button(),
                    Message::ConnectWithPassword,
                );

                let secondary_action = dialog_button(
                    fl!("cancel"),
                    crate::theme::secondary_button(),
                    Message::CancelDialog,
                );

                let mut control_col = column::with_capacity(3).spacing(8);
                if let Some(identity) = identity {
                    control_col = control_col.push(
                        widget::text_input::text_input(fl!("identity"), identity)
                            .style(crate::theme::text_input())
                            .size(13.0)
                            .on_input(Message::IdentityUpdate)
                            .on_submit(|_| Message::SubmitIdentity),
                    );
                }
                control_col = control_col.push(password);
                if let Some(err) = error {
                    control_col = control_col.push(
                        crate::widget::text::caption(err)
                            .size(12.0)
                            .class(crate::theme::danger_text()),
                    );
                }

                widget::dialog()
                    .title(ssid.as_ref())
                    .body(fl!("auth-dialog", "wifi-description"))
                    .control(control_col)
                    .primary_action(primary_action)
                    .secondary_action(secondary_action)
                    .apply(Element::from)
                    .map(crate::pages::Message::WiFi)
            }

            WiFiDialog::Forget(ssid) => {
                let primary_action = dialog_button(
                    fl!("forget"),
                    crate::theme::danger_soft_button(),
                    Message::Forget(ssid.clone()),
                );

                let secondary_action = dialog_button(
                    fl!("cancel"),
                    crate::theme::secondary_button(),
                    Message::CancelDialog,
                );

                widget::dialog()
                    .title(fl!("forget-dialog"))
                    .body(fl!("forget-dialog", "description"))
                    .primary_action(primary_action)
                    .secondary_action(secondary_action)
                    .apply(Element::from)
                    .map(crate::pages::Message::WiFi)
            }
        })
    }

    fn context_drawer(&self) -> Option<ContextDrawer<'_, crate::pages::Message>> {
        let drawer = self.qr_drawer.as_ref()?;
        let spacing = cosmic::theme::spacing();

        let qr_section = if let Some(ref qr_data) = self.qr_code_data {
            widget::container(widget::qr_code(qr_data).cell_size(5)).center_x(Length::Fill)
        } else {
            widget::container(crate::widget::text::body(fl!("qr-code-unavailable")))
        };

        let description = crate::widget::text::body(fl!("scan-to-connect-description"))
            .apply(widget::container)
            .center_x(Length::Fill);

        let mut info_items = crate::widget::yuos_list_column();

        info_items = info_items.add(widget::settings::item(
            fl!("network-name"),
            drawer.ssid.as_ref(),
        ));

        if let Some(ref pass) = drawer.password {
            info_items = info_items.add(widget::settings::item(fl!("password"), pass.unsecure()));
        }

        let content = column::with_capacity(3)
            .spacing(spacing.space_s)
            .push(qr_section)
            .push(description)
            .push(info_items);

        Some(
            cosmic::app::context_drawer(
                content
                    .apply(Element::from)
                    .map(crate::pages::Message::WiFi),
                crate::pages::Message::CloseContextDrawer,
            )
            .title(fl!("share")),
        )
    }

    fn header_view(&self) -> Option<cosmic::Element<'_, crate::pages::Message>> {
        None
    }

    fn on_enter(&mut self) -> cosmic::Task<crate::pages::Message> {
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        self.secret_tx = Some(tx);
        if self.nm_task.is_none() {
            return Task::batch(vec![cosmic::Task::future(async move {
                zbus::Connection::system()
                    .await
                    .map_or_else(
                        |why| Message::Error(why.to_string()),
                        Message::NetworkManagerConnect,
                    )
                    .apply(crate::pages::Message::WiFi)
            }), cosmic::Task::stream(
                yuos_settings_network_manager_subscription::nm_secret_agent::secret_agent_stream("com.yuos.Settings.WiFi.NetworkManager.SecretAgent", rx),
            )
            .map(|m| crate::pages::Message::WiFi(Message::SecretAgent(m)))]);
        }

        Task::none()
    }

    fn on_leave(&mut self) -> Task<crate::pages::Message> {
        self.active_device = None;
        self.view_more_popup = None;
        self.nm_state = None;
        self.ssid_to_uuid.clear();
        self.connecting.clear();
        self.withheld_state = None;
        self.withheld_devices = None;
        self.search_query.clear();

        if let Some(cancel) = self.nm_task.take() {
            _ = cancel.send(());
        }

        Task::none()
    }

    fn on_context_drawer_close(&mut self) -> Task<crate::pages::Message> {
        self.qr_drawer = None;
        self.qr_code_data = None;
        Task::none()
    }
}

impl Page {
    pub fn update(&mut self, message: Message) -> Task<crate::app::Message> {
        let span = tracing::span!(tracing::Level::INFO, "vpn::update");
        let _span = span.enter();

        match message {
            Message::NetworkManager(network_manager::Event::RequestResponse {
                req,
                state,
                success,
            }) => {
                if !success {
                    tracing::error!(request = ?req, "network-manager request failed");
                }

                match req {
                    network_manager::Request::Authenticate { ssid, identity, .. } => {
                        self.connecting.remove(ssid.as_str());
                        if !success {
                            // Request to retry with an inline auth-failed message
                            self.dialog = Some(WiFiDialog::Password {
                                ssid: ssid.into(),
                                identity,
                                password: SecureString::from(""),
                                password_hidden: true,
                                error: Some(fl!("auth-dialog", "wifi-failed")),
                                tx: Arc::new(Mutex::new(None)),
                            });
                            self.update_state(state);
                            return task::message(Message::FocusSecureInput);
                        }
                    }

                    network_manager::Request::SelectAccessPoint(
                        ssid,
                        network_type,
                        _tx,
                        _interface,
                    ) => {
                        self.connecting.remove(ssid.as_ref());
                        if !success && !matches!(network_type, NetworkType::Open) {
                            self.dialog = Some(WiFiDialog::Password {
                                ssid,
                                identity: matches!(network_type, NetworkType::EAP)
                                    .then(String::new),
                                password: SecureString::from(""),
                                password_hidden: true,
                                error: Some(fl!("auth-dialog", "wifi-failed")),
                                tx: Arc::new(Mutex::new(None)),
                            });
                            self.update_state(state);
                            return task::message(Message::FocusSecureInput);
                        }
                    }

                    _ => (),
                }

                self.update_state(state);

                if let Some(NmState { ref conn, .. }) = self.nm_state {
                    return update_devices(conn.clone());
                }
            }
            Message::UpdateDevices(devices) => {
                self.update_devices(devices);
            }
            Message::UpdateState(state) => {
                self.update_state(state);

                if let Some(NmState { ref conn, .. }) = self.nm_state {
                    return connection_settings(conn.clone());
                }
            }
            Message::NetworkManager(
                network_manager::Event::ActiveConns
                | network_manager::Event::Devices
                | network_manager::Event::WiFiEnabled(_)
                | network_manager::Event::WirelessAccessPoints,
            ) => {
                if let Some(NmState { ref conn, .. }) = self.nm_state {
                    return cosmic::Task::batch(vec![
                        update_state(conn.clone()),
                        update_devices(conn.clone()),
                    ]);
                }
            }
            Message::ConnectionSettings(settings) => {
                self.ssid_to_uuid = settings;
            }
            Message::NetworkManager(network_manager::Event::Init {
                conn,
                sender,
                state,
            }) => {
                self.nm_state = Some(NmState {
                    conn: conn.clone(),
                    sender,
                    state,
                    devices: Vec::new(),
                });

                return update_devices(conn);
            }
            Message::NetworkManager(network_manager::Event::Error(error)) => {
                return self.update(Message::Error(error));
            }
            Message::NetworkManager(network_manager::Event::WiFiCredentials {
                ssid,
                password,
                security_type,
            }) => {
                // Generate QR code data in WiFi format: WIFI:T:<type>;S:<ssid>;P:<password>;;
                // Special characters must be escaped according to WiFi QR code spec
                let escaped_ssid = escape_wifi_qr_string(ssid.as_ref());
                let qr_string = if let Some(ref pass) = password {
                    let security = match security_type {
                        NetworkType::PskOrSae => "WPA",
                        NetworkType::EAP => "WPA",
                        NetworkType::Open => "",
                    };
                    let escaped_password = escape_wifi_qr_string(pass.unsecure());
                    format!(
                        "WIFI:T:{};S:{};P:{};;",
                        security, escaped_ssid, escaped_password
                    )
                } else {
                    format!("WIFI:T:;S:{};;", escaped_ssid)
                };

                self.qr_code_data = widget::qr_code::Data::new(qr_string).ok();

                self.qr_drawer = Some(QRCodeDrawer {
                    ssid,
                    password,
                    security_type,
                });

                // Open the context drawer
                return cosmic::task::message(crate::app::Message::OpenContextDrawer(self.entity));
            }
            Message::AddNetwork => {
                tokio::task::spawn(super::nm_add_wifi());
            }
            Message::Connect(ssid) => {
                if let Some(nm) = self.nm_state.as_mut() {
                    let Some(ap) = nm
                        .state
                        .wireless_access_points
                        .iter()
                        .chain(nm.state.known_access_points.iter())
                        .find(|ap| ap.ssid == ssid)
                    else {
                        return Task::none();
                    };
                    self.connecting.insert(ssid.clone());
                    _ = nm
                        .sender
                        .unbounded_send(network_manager::Request::SelectAccessPoint(
                            ssid,
                            ap.network_type,
                            self.secret_tx.clone(),
                            self.active_device.as_ref().map(|d| d.interface.clone()),
                        ));
                }
            }
            Message::IdentityUpdate(new_identity) => {
                if let Some(WiFiDialog::Password {
                    ref mut identity, ..
                }) = self.dialog
                {
                    *identity = Some(new_identity);
                }
            }
            Message::PasswordRequest(ssid) => {
                if let Some(nm) = self.nm_state.as_mut() {
                    let Some(ap) = nm
                        .state
                        .wireless_access_points
                        .iter()
                        .chain(nm.state.known_access_points.iter())
                        .find(|ap| ap.ssid == ssid)
                    else {
                        return Task::none();
                    };

                    self.dialog = Some(WiFiDialog::Password {
                        ssid,
                        identity: matches!(ap.network_type, NetworkType::EAP).then(String::new),
                        password: SecureString::from(""),
                        password_hidden: true,
                        error: None,
                        tx: Arc::new(Mutex::new(None)),
                    });
                    return task::message(Message::FocusSecureInput);
                }
            }
            Message::PasswordUpdate(pass) => {
                if let Some(WiFiDialog::Password {
                    ref mut password, ..
                }) = self.dialog
                {
                    *password = pass;
                }
            }
            Message::ConnectWithPassword => {
                let Some(dialog) = self.dialog.take() else {
                    return Task::none();
                };

                if let WiFiDialog::Password {
                    ssid,
                    identity,
                    password,
                    tx,
                    ..
                } = dialog
                    && let Some(nm) = self.nm_state.as_mut()
                {
                    self.connecting.insert(ssid.clone());
                    let nm_sender = nm.sender.clone();
                    let secret_tx = self.secret_tx.clone();
                    let interface = self.active_device.as_ref().map(|d| d.interface.clone());
                    return Task::future(async move {
                        let mut guard = tx.lock().await;
                        if let Some(tx) = guard.take() {
                            _ = tx.send(password);
                        } else {
                            _ = nm_sender.unbounded_send(network_manager::Request::Authenticate {
                                ssid: ssid.to_string(),
                                identity,
                                password,
                                secret_tx,
                                interface,
                            });
                        }
                    })
                    .discard();
                }
            }
            Message::TogglePasswordVisibility => {
                if let Some(WiFiDialog::Password {
                    ref mut password_hidden,
                    ..
                }) = self.dialog
                {
                    *password_hidden = !*password_hidden;
                }
            }
            Message::QRCodeRequest(ssid) => {
                self.view_more_popup = None;
                let Some(ap): Option<&AccessPoint> = self.nm_state.as_ref().and_then(|nm| {
                    nm.state
                        .wireless_access_points
                        .iter()
                        .chain(nm.state.known_access_points.iter())
                        .find(|ap| ap.ssid == ssid)
                }) else {
                    return Task::none();
                };
                if let Some(nm) = self.nm_state.as_ref() {
                    let uuid = self
                        .ssid_to_uuid
                        .get(ssid.as_ref())
                        .map(|uuid| uuid.as_ref())
                        .unwrap_or_default();
                    _ = nm
                        .sender
                        .unbounded_send(network_manager::Request::GetWiFiCredentials(
                            ssid,
                            uuid.into(),
                            ap.network_type,
                            self.secret_tx.clone(),
                        ));
                }
            }
            Message::ViewMore(ssid) => {
                self.view_more_popup = ssid;
                if self.view_more_popup.is_none() {
                    self.close_popup_and_apply_updates();
                }
            }
            Message::Disconnect(ssid) => {
                self.close_popup_and_apply_updates();
                if let Some(nm) = self.nm_state.as_mut() {
                    _ = nm
                        .sender
                        .unbounded_send(network_manager::Request::Disconnect(ssid));
                }
            }
            Message::ForgetRequest(ssid) => {
                self.dialog = Some(WiFiDialog::Forget(ssid));
                self.view_more_popup = None;
            }
            Message::Forget(ssid) => {
                self.dialog = None;
                self.close_popup_and_apply_updates();
                if let Some(nm) = self.nm_state.as_mut() {
                    _ = nm
                        .sender
                        .unbounded_send(network_manager::Request::Forget(ssid));
                }
            }
            Message::Settings(ssid) => {
                self.close_popup_and_apply_updates();

                if let Some(uuid) = self.ssid_to_uuid.get(ssid.as_ref()).cloned() {
                    tokio::task::spawn(
                        async move { super::nm_edit_connection(uuid.as_ref()).await },
                    );
                }
            }
            Message::SubmitIdentity => {
                if self.dialog.is_some() {
                    return focus_next();
                }
            }
            Message::WiFiEnable(enable) => {
                if let Some(nm) = self.nm_state.as_mut() {
                    _ = nm
                        .sender
                        .unbounded_send(network_manager::Request::SetWiFi(enable));
                    _ = nm.sender.unbounded_send(network_manager::Request::Reload);
                }
            }
            Message::CancelDialog => {
                if let Some(WiFiDialog::Password { ssid, .. }) = self.dialog.take() {
                    self.connecting.remove(&ssid);
                }
            }
            Message::Error(why) => {
                tracing::error!(why);
                self.connecting.clear();
                self.dialog = Some(WiFiDialog::Error(why));
            }
            Message::SelectDevice(device) => {
                // TODO: Per-device wifi connection handling.
                self.active_device = Some(device);
            }

            Message::SearchQuery(query) => {
                self.search_query = query;
            }

            Message::NetworkManagerConnect(conn) => {
                return cosmic::task::batch(vec![
                    self.connect(conn.clone()),
                    connection_settings(conn),
                ]);
            }
            Message::SecretAgent(event) => match event {
                nm_secret_agent::Event::RequestSecret {
                    uuid,
                    name,
                    description: _, // TODO do we want to display the description?
                    previous,
                    tx,
                } => {
                    let ssid = self
                        .ssid_to_uuid
                        .iter()
                        .find_map(|(ssid, conn_uuid)| {
                            if conn_uuid.as_ref() == uuid.as_str() {
                                Some(network_manager::SSID::from(ssid.as_ref()))
                            } else {
                                None
                            }
                        })
                        .unwrap_or_default();
                    let Some(ap): Option<&AccessPoint> = self.nm_state.as_ref().and_then(|nm| {
                        nm.state
                            .wireless_access_points
                            .iter()
                            .chain(nm.state.known_access_points.iter())
                            .find(|ap| ap.ssid == ssid)
                    }) else {
                        tracing::error!(
                            %uuid,
                            %name,
                            "received secret request for unknown connection"
                        );
                        return Task::none();
                    };

                    self.dialog = Some(WiFiDialog::Password {
                        ssid,
                        password: previous,
                        password_hidden: true,
                        identity: matches!(ap.network_type, NetworkType::EAP).then(String::new),
                        error: None,
                        tx,
                    });
                    return task::message(Message::FocusSecureInput);
                }
                nm_secret_agent::Event::CancelGetSecrets { uuid: _, name: _ } => {
                    self.dialog = self
                        .dialog
                        .take()
                        .filter(|d| !matches!(d, &WiFiDialog::Password { .. }));
                }
                nm_secret_agent::Event::Failed(error) => {
                    tracing::error!(%error, "secret agent failure");
                    if let Some(WiFiDialog::Password {
                        ssid,
                        password,
                        identity,
                        error: prev_error,
                        ..
                    }) = self.dialog.take()
                    {
                        self.dialog = Some(WiFiDialog::Password {
                            password,
                            password_hidden: true,
                            tx: Arc::new(Mutex::new(None)),
                            ssid,
                            identity,
                            error: prev_error,
                        });
                        return task::message(Message::FocusSecureInput);
                    }
                }
            },
            Message::FocusSecureInput => {
                // retry until the widget is in the tree and focused or the dialog is removed.
                if matches!(self.dialog, Some(WiFiDialog::Password { .. })) {
                    return cosmic::iced::runtime::task::widget(
                        cosmic::iced::core::widget::operation::focusable::find_focused(),
                    )
                    .collect()
                    .then(|id| {
                        if id
                            .first()
                            .is_some_and(|id| *id == SECURE_INPUT_WIFI.clone())
                        {
                            Task::none()
                        } else {
                            focus(SECURE_INPUT_WIFI.clone())
                                .chain(task::message(Message::FocusSecureInput))
                        }
                    });
                }
            }
        }

        Task::none()
    }

    fn connect(&mut self, conn: zbus::Connection) -> Task<crate::app::Message> {
        if self.nm_task.is_none() {
            let (canceller, task) =
                crate::utils::forward_event_loop(move |mut sender| async move {
                    let (tx, mut rx) = futures::channel::mpsc::channel(1);

                    let watchers = std::pin::pin!(async move {
                        futures::join!(
                            network_manager::watch(conn.clone(), tx.clone()),
                            network_manager::active_conns::watch(conn.clone(), tx.clone()),
                            network_manager::wireless_enabled::watch(conn.clone(), tx.clone()),
                            network_manager::watch_connections_changed(conn, tx)
                        );
                    });

                    let forwarder = std::pin::pin!(async move {
                        while let Some(message) = rx.next().await {
                            _ = sender
                                .send(crate::pages::Message::WiFi(Message::NetworkManager(
                                    message,
                                )))
                                .await;
                        }
                    });

                    futures::future::select(watchers, forwarder).await;
                });

            self.nm_task = Some(canceller);
            return task.map(crate::app::Message::from);
        }

        Task::none()
    }

    /// Closes the view more popup and applies any withheld updates.
    fn close_popup_and_apply_updates(&mut self) {
        self.view_more_popup = None;
        if let Some(ref mut nm_state) = self.nm_state {
            if let Some(state) = self.withheld_state.take() {
                nm_state.state = state;
            }

            if let Some(devices) = self.withheld_devices.take() {
                nm_state.devices = devices;
            }
        }
    }

    /// Withholds updates if the view more popup is displayed.
    fn update_devices(&mut self, devices: Vec<network_manager::devices::DeviceInfo>) {
        if let Some(ref mut nm_state) = self.nm_state {
            if self.view_more_popup.is_some() {
                self.withheld_devices = Some(devices);
            } else {
                nm_state.devices = devices;
            }
        }
    }

    /// Withholds updates if the view more popup is displayed.
    fn update_state(&mut self, state: NetworkManagerState) {
        if let Some(ref mut nm_state) = self.nm_state {
            if self.view_more_popup.is_some() {
                self.withheld_state = Some(state);
            } else {
                nm_state.state = state;
            }
        }
    }
}

/// Escapes special characters in WiFi QR code strings according to the spec
/// Special characters that need escaping: \ ; , : "
/// https://github.com/zxing/zxing/wiki/Barcode-Contents#wi-fi-network-config-android-ios-11
fn escape_wifi_qr_string(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace(':', "\\:")
        .replace('"', "\\\"")
}

fn devices_view() -> Section<crate::pages::Message> {
    crate::slab!(descriptions {
        add_network_txt = fl!("add-network");
        airplane_mode_txt = fl!("airplane-on");
        connect_txt = fl!("connect");
        connected_txt = fl!("connected");
        connecting_txt = fl!("connecting");
        disconnect_txt = fl!("disconnect");
        forget_txt = fl!("wifi", "forget");
        known_networks_txt = fl!("known-networks");
        no_networks_txt = fl!("no-networks");
        no_search_results_txt = fl!("no-search-results");
        settings_txt = fl!("settings");
        share_txt = fl!("share");
        visible_networks_txt = fl!("visible-networks");
        wifi_txt = fl!("wifi");
    });

    Section::default()
        .descriptions(descriptions)
        .view::<Page>(move |_binder, page, section| {
            let Some(NmState { ref state, .. }) = page.nm_state else {
                return cosmic::widget::space().into();
            };

            let wifi_badge = widget::container(
                widget::icon::from_name("preferences-wireless-symbolic")
                    .size(15)
                    .symbolic(true)
                    .icon()
                    .class(crate::theme::white_icon()),
            )
            .width(Length::Fixed(26.0))
            .height(Length::Fixed(26.0))
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .class(crate::theme::wifi_badge());

            let wifi_header_row = widget::row::with_capacity(4)
                .push(wifi_badge)
                .push(crate::widget::text::heading(&section.descriptions[wifi_txt]).size(13.5))
                .push(horizontal())
                .push(widget::toggler(state.wifi_enabled).on_toggle(Message::WiFiEnable))
                .spacing(10)
                .align_y(Alignment::Center)
                .width(Length::Fill);

            let mut top_card = crate::widget::yuos_list_column().add(wifi_header_row);

            // Show current active/connecting Wi-Fi in the top card, matching macOS System Settings.
            let active_wifi = state
                .active_conns
                .iter()
                .find_map(|active| match active {
                    ActiveConnectionInfo::WiFi {
                        name,
                        state: conn_state,
                        strength,
                        ..
                    } if matches!(
                        conn_state,
                        ActiveConnectionState::Activated | ActiveConnectionState::Activating
                    ) =>
                    {
                        Some((
                            name.as_str(),
                            *conn_state == ActiveConnectionState::Activated,
                            *strength,
                        ))
                    }
                    _ => None,
                })
                .or_else(|| {
                    page.connecting
                        .iter()
                        .next()
                        .map(|ssid| (ssid.as_ref(), false, 75))
                });

            if let Some((active_ssid, ready, strength)) = active_wifi {
                let active_ap = state
                    .wireless_access_points
                    .iter()
                    .chain(state.known_access_points.iter())
                    .find(|ap| ap.ssid.as_ref() == active_ssid);
                let is_encrypted = active_ap.is_some_and(|ap| ap.network_type != NetworkType::Open);
                let strength = active_ap.map_or(strength, |ap| ap.strength);

                let status_dot = widget::container(horizontal().width(Length::Fixed(7.0)))
                    .width(Length::Fixed(7.0))
                    .height(Length::Fixed(7.0))
                    .class(crate::theme::status_dot(ready));

                let status_line = widget::row::with_capacity(2)
                    .push(status_dot)
                    .push(
                        crate::widget::text::caption(if ready {
                            &section.descriptions[connected_txt]
                        } else {
                            &section.descriptions[connecting_txt]
                        })
                        .size(12.0)
                        .class(crate::theme::secondary_text()),
                    )
                    .spacing(6)
                    .align_y(Alignment::Center);

                let left_meta = widget::column::with_capacity(2)
                    .push(crate::widget::text::heading(active_ssid).size(13.0))
                    .push(status_line)
                    .spacing(2);

                let mut right_controls = widget::row::with_capacity(3)
                    .spacing(10)
                    .align_y(Alignment::Center);
                if is_encrypted {
                    right_controls = right_controls.push(
                        widget::icon::from_name("connection-secure-symbolic")
                            .size(13)
                            .symbolic(true)
                            .icon()
                            .class(crate::theme::row_icon()),
                    );
                }
                right_controls = right_controls.push(
                    widget::icon::from_name(wifi_icon(strength))
                        .size(15)
                        .symbolic(true)
                        .icon()
                        .class(crate::theme::row_icon()),
                );
                if ready {
                    right_controls = right_controls.push(compact_button(
                        &section.descriptions[settings_txt],
                        crate::theme::secondary_button(),
                        Message::Settings(network_manager::SSID::from(active_ssid)),
                    ));
                }

                top_card = top_card.add(
                    widget::row::with_capacity(3)
                        .push(left_meta)
                        .push(horizontal())
                        .push(right_controls)
                        .spacing(12)
                        .align_y(Alignment::Center)
                        .width(Length::Fill),
                );
            }

            let mut view = widget::column::with_capacity(5)
                .push(top_card)
                .push_maybe(state.airplane_mode.then(|| {
                    widget::row::with_capacity(2)
                        .push(
                            icon::from_name("airplane-mode-symbolic")
                                .size(15)
                                .symbolic(true)
                                .icon()
                                .class(crate::theme::row_icon()),
                        )
                        .push(
                            crate::widget::text::body(&section.descriptions[airplane_mode_txt])
                                .class(crate::theme::secondary_text()),
                        )
                        .spacing(8)
                        .align_y(Alignment::Center)
                        .apply(widget::container)
                        .center_x(Length::Fill)
                }));

            if !state.airplane_mode
                && state.known_access_points.is_empty()
                && state.wireless_access_points.is_empty()
            {
                let no_networks_found = widget::container(
                    crate::widget::text::body(&section.descriptions[no_networks_txt])
                        .class(crate::theme::secondary_text()),
                )
                .center_x(Length::Fill);

                view = view.push(no_networks_found);
            } else {
                // Collect known SSIDs for deduplication
                let known_ssids: BTreeSet<&str> = state
                    .known_access_points
                    .iter()
                    .map(|ap| ap.ssid.as_ref())
                    .chain(state.active_conns.iter().filter_map(|active| {
                        if let ActiveConnectionInfo::WiFi { name, .. } = active {
                            Some(name.as_str())
                        } else {
                            None
                        }
                    }))
                    .collect();

                // Build Known Networks section (always unfiltered)
                let mut known_networks =
                    crate::widget::yuos_section().title(&section.descriptions[known_networks_txt]);
                let mut has_known = false;

                let mut seen_known: BTreeSet<&str> = BTreeSet::new();
                for network in state
                    .wireless_access_points
                    .iter()
                    .filter(|ap| known_ssids.contains(ap.ssid.as_ref()))
                    .chain(state.known_access_points.iter())
                {
                    if !seen_known.insert(network.ssid.as_ref()) {
                        continue;
                    }
                    has_known = true;
                    let connected = is_connected(state, network);
                    let connecting = is_connecting(state, &page.connecting, network);
                    let is_encrypted = network.network_type != NetworkType::Open;
                    let menu_open = page
                        .view_more_popup
                        .as_deref()
                        .is_some_and(|id| id == network.ssid.as_ref());

                    let check_slot: Element<'_, Message> = if connected {
                        widget::container(
                            widget::icon::from_name("object-select-symbolic")
                                .size(13)
                                .symbolic(true)
                                .icon()
                                .class(crate::theme::row_icon()),
                        )
                        .width(Length::Fixed(16.0))
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center)
                        .into()
                    } else {
                        horizontal().width(Length::Fixed(16.0)).into()
                    };

                    let identifier = widget::row::with_capacity(2)
                        .push(check_slot)
                        .push(
                            crate::widget::text::body(network.ssid.as_ref())
                                .size(13.0)
                                .wrapping(Wrapping::Glyph),
                        )
                        .spacing(8)
                        .align_y(Alignment::Center);

                    let more_trigger = |on_press: Message| {
                        widget::button::custom(
                            widget::container(
                                widget::icon::from_name("view-more-symbolic")
                                    .size(14)
                                    .symbolic(true)
                                    .icon(),
                            )
                            .width(Length::Fixed(24.0))
                            .height(Length::Fixed(24.0))
                            .align_x(Alignment::Center)
                            .align_y(Alignment::Center),
                        )
                        .padding(0)
                        .class(crate::theme::tool_button())
                        .on_press(on_press)
                    };

                    let view_more: Element<'_, Message> = if menu_open {
                        let mut menu_col = widget::column::with_capacity(5).spacing(1);
                        if connected {
                            menu_col = menu_col.push(popup_button(
                                Message::Disconnect(network.ssid.clone()),
                                &section.descriptions[disconnect_txt],
                                false,
                            ));
                        }
                        menu_col = menu_col
                            .push(popup_button(
                                Message::Settings(network.ssid.clone()),
                                &section.descriptions[settings_txt],
                                false,
                            ))
                            .push(popup_button(
                                Message::QRCodeRequest(network.ssid.clone()),
                                &section.descriptions[share_txt],
                                false,
                            ))
                            .push(
                                widget::container(
                                    cosmic::iced::widget::rule::horizontal(1)
                                        .class(crate::theme::rule()),
                                )
                                .padding([3, 6]),
                            )
                            .push(popup_button(
                                Message::ForgetRequest(network.ssid.clone()),
                                &section.descriptions[forget_txt],
                                true,
                            ));

                        widget::popover(more_trigger(Message::ViewMore(None)))
                            .position(widget::popover::Position::Bottom)
                            .on_close(Message::ViewMore(None))
                            .popup(
                                menu_col
                                    .width(Length::Fixed(164.0))
                                    .apply(widget::container)
                                    .padding(4)
                                    .class(cosmic::theme::Container::Dropdown),
                            )
                            .into()
                    } else {
                        more_trigger(Message::ViewMore(Some(network.ssid.clone()))).into()
                    };

                    let mut controls = widget::row::with_capacity(4)
                        .align_y(Alignment::Center)
                        .spacing(10);

                    if !connected {
                        if connecting {
                            controls = controls.push(
                                crate::widget::text::caption(&section.descriptions[connecting_txt])
                                    .size(12.5)
                                    .class(crate::theme::secondary_text()),
                            );
                        } else {
                            controls = controls.push(compact_button(
                                &section.descriptions[connect_txt],
                                crate::theme::secondary_button(),
                                Message::Connect(network.ssid.clone()),
                            ));
                        }
                    }

                    if is_encrypted {
                        controls = controls.push(
                            widget::icon::from_name("connection-secure-symbolic")
                                .size(13)
                                .symbolic(true)
                                .icon()
                                .class(crate::theme::row_icon()),
                        );
                    }
                    controls = controls
                        .push(
                            widget::icon::from_name(wifi_icon(network.strength))
                                .size(14)
                                .symbolic(true)
                                .icon()
                                .class(crate::theme::row_icon()),
                        )
                        .push(view_more);

                    known_networks = known_networks.add(
                        widget::row::with_capacity(3)
                            .push(identifier)
                            .push(horizontal())
                            .push(controls)
                            .spacing(12)
                            .align_y(Alignment::Center)
                            .width(Length::Fill),
                    );
                }

                if has_known {
                    view = view.push(known_networks);
                }

                // Build Visible Networks section (searchable when 15+ networks, filtered when user types)
                let show_search = state.wireless_access_points.len() >= 15;
                let search_query_lower = page.search_query.trim().to_lowercase();

                let filtered_visible: Vec<_> = state
                    .wireless_access_points
                    .iter()
                    .filter(|network| !known_ssids.contains(network.ssid.as_ref()))
                    .filter(|network| {
                        if show_search && !search_query_lower.is_empty() {
                            network
                                .ssid
                                .as_ref()
                                .to_lowercase()
                                .contains(&search_query_lower)
                        } else {
                            true
                        }
                    })
                    .collect();

                let has_any_visible = state
                    .wireless_access_points
                    .iter()
                    .any(|network| !known_ssids.contains(network.ssid.as_ref()));

                if has_any_visible {
                    let mut visible_section = widget::column::with_capacity(3).spacing(8);

                    visible_section = visible_section.push(
                        widget::container(
                            crate::widget::text::heading(
                                &section.descriptions[visible_networks_txt],
                            )
                            .size(13.0),
                        )
                        .padding([0, 4]),
                    );

                    if show_search {
                        let search_input = widget::search_input("", &page.search_query)
                            .style(crate::theme::text_input())
                            .size(13.0)
                            .on_input(Message::SearchQuery)
                            .on_clear(Message::SearchQuery(String::new()));
                        visible_section = visible_section.push(search_input);
                    }

                    if filtered_visible.is_empty() && show_search && !search_query_lower.is_empty()
                    {
                        visible_section = visible_section.push(
                            widget::container(
                                crate::widget::text::body(
                                    &section.descriptions[no_search_results_txt],
                                )
                                .class(crate::theme::secondary_text()),
                            )
                            .center_x(Length::Fill),
                        );
                    } else if !filtered_visible.is_empty() {
                        let mut visible_networks_list = crate::widget::yuos_list_column();
                        for network in filtered_visible {
                            let is_encrypted = network.network_type != NetworkType::Open;
                            let connecting = is_connecting(state, &page.connecting, network);

                            let identifier = widget::row::with_capacity(2)
                                .push(horizontal().width(Length::Fixed(16.0)))
                                .push(
                                    crate::widget::text::body(network.ssid.as_ref())
                                        .size(13.0)
                                        .wrapping(Wrapping::Glyph),
                                )
                                .spacing(8)
                                .align_y(Alignment::Center);

                            let mut controls = widget::row::with_capacity(3)
                                .spacing(10)
                                .align_y(Alignment::Center);

                            if connecting {
                                controls = controls.push(
                                    crate::widget::text::caption(
                                        &section.descriptions[connecting_txt],
                                    )
                                    .size(12.5)
                                    .class(crate::theme::secondary_text()),
                                );
                            } else {
                                controls = controls.push(compact_button(
                                    &section.descriptions[connect_txt],
                                    crate::theme::secondary_button(),
                                    if is_encrypted {
                                        Message::PasswordRequest(network.ssid.clone())
                                    } else {
                                        Message::Connect(network.ssid.clone())
                                    },
                                ));
                            }

                            if is_encrypted {
                                controls = controls.push(
                                    widget::icon::from_name("connection-secure-symbolic")
                                        .size(13)
                                        .symbolic(true)
                                        .icon()
                                        .class(crate::theme::row_icon()),
                                );
                            }
                            controls = controls.push(
                                widget::icon::from_name(wifi_icon(network.strength))
                                    .size(14)
                                    .symbolic(true)
                                    .icon()
                                    .class(crate::theme::row_icon()),
                            );

                            visible_networks_list = visible_networks_list.add(
                                widget::row::with_capacity(3)
                                    .push(identifier)
                                    .push(horizontal())
                                    .push(controls)
                                    .spacing(12)
                                    .align_y(Alignment::Center)
                                    .width(Length::Fill),
                            );
                        }
                        visible_section = visible_section.push(visible_networks_list);
                    }

                    view = view.push(visible_section);
                }
            };

            let footer = widget::row::with_capacity(2)
                .push(horizontal())
                .push(compact_button(
                    &section.descriptions[add_network_txt],
                    crate::theme::secondary_button(),
                    Message::AddNetwork,
                ))
                .align_y(Alignment::Center)
                .width(Length::Fill);

            view.push(footer)
                .spacing(16)
                .apply(Element::from)
                .map(crate::pages::Message::WiFi)
        })
}

fn compact_button<'a>(
    label: &'a str,
    style: cosmic::theme::Button,
    on_press: Message,
) -> Element<'a, Message> {
    widget::button::custom(
        widget::container(crate::widget::text::body(label).size(12.5))
            .padding([3, 10])
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .padding(0)
    .class(style)
    .on_press(on_press)
    .into()
}

fn dialog_button<'a>(
    label: String,
    style: cosmic::theme::Button,
    on_press: Message,
) -> Element<'a, Message> {
    widget::button::custom(
        widget::container(crate::widget::text::body(label).size(13.0))
            .padding([4, 14])
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .padding(0)
    .class(style)
    .on_press(on_press)
    .into()
}

fn is_connected(state: &NetworkManagerState, network: &AccessPoint) -> bool {
    state.active_conns.iter().any(|active| {
        matches!(
            active,
            ActiveConnectionInfo::WiFi {
                name,
                state: ActiveConnectionState::Activated,
                ..
            } if name == network.ssid.as_ref()
        )
    })
}

fn is_connecting(
    state: &NetworkManagerState,
    connecting: &BTreeSet<network_manager::SSID>,
    network: &AccessPoint,
) -> bool {
    connecting.contains(&network.ssid)
        || state.active_conns.iter().any(|active| {
            matches!(
                active,
                ActiveConnectionInfo::WiFi {
                    name,
                    state: ActiveConnectionState::Activating,
                    ..
                } if name == network.ssid.as_ref()
            )
        })
}

fn popup_button(message: Message, text: &str, destructive: bool) -> Element<'_, Message> {
    widget::button::custom(
        widget::container(crate::widget::text::body(text).size(13.0))
            .width(Length::Fill)
            .padding([4, 10])
            .align_y(Alignment::Center),
    )
    .padding(0)
    .width(Length::Fill)
    .class(crate::theme::menu_item_button(destructive))
    .on_press(message)
    .into()
}

fn connection_settings(conn: zbus::Connection) -> Task<crate::app::Message> {
    let settings = async move {
        let settings = network_manager::dbus::settings::NetworkManagerSettings::new(&conn).await?;

        _ = settings.load_connections(&[]).await;

        let settings = settings
            // Get a list of known connections.
            .list_connections()
            .await?
            // Prepare for wrapping in a concurrent stream.
            .into_iter()
            .map(|conn| async move { conn })
            // Create a concurrent stream for each connection.
            .apply(futures::stream::FuturesOrdered::from_iter)
            // Concurrently fetch settings for each connection.
            .filter_map(|conn| async move {
                conn.get_settings()
                    .await
                    .map(network_manager::Settings::new)
                    .ok()
            })
            // Reduce the settings list into a SSID->UUID map.
            .fold(BTreeMap::new(), |mut set, settings| async move {
                if let Some(ref wifi) = settings.wifi
                    && let Some(ssid) = wifi
                        .ssid
                        .clone()
                        .and_then(|ssid| String::from_utf8(ssid).ok())
                    && let Some(ref connection) = settings.connection
                    && let Some(uuid) = connection.uuid.clone()
                {
                    set.insert(ssid.into(), uuid.into());
                    return set;
                }

                set
            })
            .await;

        Ok::<_, zbus::Error>(settings)
    };

    cosmic::task::future(async move {
        settings
            .await
            .map_or_else(
                |why| Message::Error(why.to_string()),
                Message::ConnectionSettings,
            )
            .apply(crate::pages::Message::WiFi)
    })
}

pub fn update_state(conn: zbus::Connection) -> Task<crate::app::Message> {
    cosmic::task::future(async move {
        match NetworkManagerState::new(&conn).await {
            Ok(state) => Message::UpdateState(state),
            Err(why) => Message::Error(why.to_string()),
        }
    })
}

pub fn update_devices(conn: zbus::Connection) -> Task<crate::app::Message> {
    cosmic::task::future(async move {
        let filter =
            |device_type| matches!(device_type, network_manager::devices::DeviceType::Wifi);
        match network_manager::devices::list(&conn, filter).await {
            Ok(devices) => Message::UpdateDevices(devices),
            Err(why) => Message::Error(why.to_string()),
        }
    })
}

fn wifi_icon(strength: u8) -> &'static str {
    if strength < 25 {
        "network-wireless-signal-weak-symbolic"
    } else if strength < 50 {
        "network-wireless-signal-ok-symbolic"
    } else if strength < 75 {
        "network-wireless-signal-good-symbolic"
    } else {
        "network-wireless-signal-excellent-symbolic"
    }
}
