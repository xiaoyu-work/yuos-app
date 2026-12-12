// Copyright 2023 System76 <info@system76.com>
// SPDX-License-Identifier: GPL-3.0-only

use crate::PageCommands;
use crate::fl;
use crate::config::Config;
#[cfg(feature = "page-accessibility")]
use crate::pages::accessibility;
#[cfg(feature = "page-agent")]
use crate::pages::agent;
use crate::pages::applications;
use crate::pages::passwords;
#[cfg(feature = "page-bluetooth")]
use crate::pages::bluetooth;
use crate::pages::desktop::{self, appearance};
#[cfg(feature = "page-display")]
use crate::pages::display;
#[cfg(feature = "page-input")]
use crate::pages::input;
#[cfg(feature = "page-networking")]
use crate::pages::networking;
#[cfg(feature = "page-power")]
use crate::pages::power;
#[cfg(feature = "page-sound")]
use crate::pages::sound;
use crate::pages::{self, system, time};
use crate::subscription::desktop_files;
use crate::widget::{search_header, text};
#[cfg(feature = "wayland")]
use cosmic::cctk::{sctk::output::OutputInfo, wayland_client::protocol::wl_output::WlOutput};
use cosmic::{
    Element,
    app::{Core, Task, context_drawer::ContextDrawer},
    iced::{
        self, Alignment, Length, Subscription,
        event::{self, PlatformSpecific},
        keyboard, window,
    },
    prelude::*,
    surface,
    widget::{
        button, column, container, icon, id_container, mouse_area, nav_bar, row, scrollable,
        segmented_button, settings, space, text_input,
    },
};
#[cfg(feature = "cosmic-comp-config")]
use cosmic_comp_config::CosmicCompConfig;
#[cfg(feature = "wayland")]
use cosmic_panel_config::CosmicPanelConfig;
use yuos_settings_page::{self as page, section};
#[cfg(feature = "wayland")]
use desktop::{
    dock,
    panel::{self, applets_inner, inner as _panel},
};
#[cfg(feature = "wayland")]
use event::wayland;
use page::Entity;
use std::collections::BTreeSet;
use std::{borrow::Cow, str::FromStr};

#[allow(clippy::struct_excessive_bools)]
#[allow(clippy::module_name_repetitions)]
pub struct SettingsApp {
    last_active_page: Box<str>,
    active_page: page::Entity,
    active_context_page: Option<page::Entity>,
    loaded_pages: BTreeSet<page::Entity>,
    config: Config,
    core: Core,
    nav_model: nav_bar::Model,
    pages: page::Binder<crate::pages::Message>,
    search_active: bool,
    search_id: cosmic::widget::Id,
    search_input: String,
    search_selections: Vec<(page::Entity, section::Entity)>,
    context_title: Option<String>,
    user_name: String,
    user_initials: String,
    user_avatar: Option<cosmic::widget::image::Handle>,
    device_label: String,
    kernel_label: String,
}

impl SettingsApp {
    fn sidebar(&self) -> Element<'_, Message> {
        let mut active_root = self.active_page;
        while let Some(parent) = self.pages.info[active_root].parent {
            active_root = parent;
        }
        let active = &self.pages.info[self.active_page];
        let child_visible = active.parent == Some(active_root)
            && (self.pages.info[active_root].id == "desktop" || active.id == "wifi");

        let ask_yu = button::custom(
            container(yuos_symbol(17.0))
                .width(Length::Fixed(30.0))
                .height(Length::Fixed(30.0))
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        )
        .padding(0)
        .class(crate::theme::tool_button())
        .on_press(Message::AskYu);

        let mut search = text_input::search_input("Search", &self.search_input)
            .id(self.search_id.clone())
            .size(12.5)
            .on_input(Message::SearchChanged)
            .on_submit(|_| Message::SearchSubmit);
        if !self.search_input.is_empty() {
            search = search.on_clear(Message::SearchClear);
        }

        let top = container(
            row::with_capacity(2)
                .push(ask_yu)
                .push(search)
                .spacing(8)
                .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fixed(50.0))
        .padding([0, 12])
        .align_y(Alignment::Center);

        let mut entries = column::with_capacity(28).spacing(1);
        for (id, info) in self.pages.info.iter().filter(|(_, info)| info.parent.is_none()) {
            if matches!(info.id.as_ref(), "desktop" | "input-devices" | "time") {
                entries = entries.push(
                    container(
                        cosmic::iced::widget::rule::horizontal(1).class(crate::theme::rule()),
                    )
                    .padding([5, 4]),
                );
            }
            entries = entries.push(self.sidebar_entry(
                id,
                false,
                id == active_root && !child_visible && !self.search_active,
            ));
            if let Some(children) = self.pages.sub_pages(id) {
                let show_children = (info.id == "desktop" && active_root == id)
                    || children
                        .iter()
                        .any(|&child| self.pages.info[child].id == "wifi" && child == self.active_page);
                if show_children {
                    for &child in children {
                        if info.id == "desktop" || self.pages.info[child].id == "wifi" {
                            entries = entries.push(self.sidebar_entry(
                                child,
                                true,
                                child == self.active_page && !self.search_active,
                            ));
                        }
                    }
                }
            }
        }

        let nav_scroll = scrollable(container(entries).padding([2, 5, 8, 12]))
            .height(Length::Fill)
            .spacing(4.0)
            .scrollbar_width(3.0)
            .scroller_width(3.0)
            .scrollbar_padding(0.0)
            .class(cosmic::style::iced::Scrollable::Minimal);

        let avatar: Element<'_, Message> = if let Some(handle) = &self.user_avatar {
            cosmic::widget::image(handle.clone())
                .width(Length::Fixed(30.0))
                .height(Length::Fixed(30.0))
                .content_fit(cosmic::iced::ContentFit::Cover)
                .border_radius(15.0)
                .into()
        } else {
            container(text::caption_heading(self.user_initials.as_str()).size(11.0))
                .width(Length::Fixed(30.0))
                .height(Length::Fixed(30.0))
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .class(crate::theme::avatar_badge())
                .into()
        };

        let profile_meta = container(
            column::with_capacity(2)
                .push(
                    text::heading(self.user_name.as_str())
                        .size(12.5)
                        .wrapping(cosmic::iced::core::text::Wrapping::None),
                )
                .push(
                    text::caption(self.device_label.as_str())
                        .size(11.0)
                        .wrapping(cosmic::iced::core::text::Wrapping::None)
                        .class(crate::theme::tertiary_text()),
                )
                .spacing(1),
        )
        .width(Length::Fill)
        .clip(true);

        let footer = button::custom(
            container(
                row::with_capacity(2)
                    .push(avatar)
                    .push(profile_meta)
                    .spacing(10)
                    .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([9, 12])
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding(0)
        .class(crate::theme::profile_button())
        .on_press(Message::OpenSystem);

        container(
            column::with_capacity(4)
                .push(top)
                .push(nav_scroll)
                .push(cosmic::iced::widget::rule::horizontal(1).class(crate::theme::rule()))
                .push(footer),
        )
        .width(Length::Fixed(248.0))
        .height(Length::Fill)
        .class(crate::theme::sidebar())
        .into()
    }

    fn sidebar_entry(&self, id: page::Entity, child: bool, selected: bool) -> Element<'_, Message> {
        let info = &self.pages.info[id];
        let label = if child {
            if selected {
                text::heading(info.title.as_str()).size(12.5)
            } else {
                text::body(info.title.as_str()).size(12.5)
            }
        } else if selected {
            text::heading(info.title.as_str()).size(13.0)
        } else {
            text::body(info.title.as_str()).size(13.0)
        };
        let mut content = row::with_capacity(2)
            .align_y(Alignment::Center)
            .spacing(9);
        if !child {
            let glyph: Element<'_, Message> = if info.id.as_ref() == "agent" {
                yuos_symbol(15.0)
            } else {
                match sidebar_icon_svg(info.id.as_ref()) {
                    Some(svg) => icon::from_svg_bytes(svg)
                        .symbolic(true)
                        .icon()
                        .size(16)
                        .class(crate::theme::sidebar_icon(selected))
                        .into(),
                    None => icon::from_name(info.icon_name.as_ref())
                        .symbolic(true)
                        .icon()
                        .size(16)
                        .class(crate::theme::sidebar_icon(selected))
                        .into(),
                }
            };
            content = content.push(
                container(glyph)
                    .width(Length::Fixed(18.0))
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
            );
        }
        content = content.push(label);
        button::custom(
            container(content)
                .width(Length::Fill)
                .height(Length::Fixed(if child { 25.0 } else { 29.0 }))
                .padding(if child { [0, 10, 0, 34] } else { [0, 10, 0, 10] })
                .align_y(Alignment::Center),
        )
        .padding(0)
        .width(Length::Fill)
        .selected(selected)
        .class(crate::theme::navigation_button(selected, child))
        .on_press(Message::SidebarPage(id))
        .into()
    }

    fn topbar(&self) -> Element<'_, Message> {
        let page_info = &self.pages.info[self.active_page];
        let page = &self.pages.page[self.active_page];

        let left: Element<'_, Message> = if self.search_active && !self.search_input.is_empty() {
            text::title3("Search").size(15.5).into()
        } else if let Some(parent) = page_info.parent {
            let parent_title = self.pages.info[parent].title.as_str();
            let current_title = page.title().unwrap_or(page_info.title.as_str());
            let back = button::custom(
                container(
                    icon::from_name("go-previous-symbolic")
                        .symbolic(true)
                        .size(15)
                        .icon(),
                )
                .width(Length::Fixed(28.0))
                .height(Length::Fixed(28.0))
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
            )
            .padding(0)
            .class(crate::theme::tool_button())
            .on_press(Message::Page(parent));
            let crumb = button::custom(
                container(text::body(parent_title).size(13.5))
                    .height(Length::Fixed(28.0))
                    .padding([0, 6])
                    .align_y(Alignment::Center),
            )
            .padding(0)
            .class(crate::theme::tool_button())
            .on_press(Message::Page(parent));
            row::with_capacity(4)
                .push(back)
                .push(crumb)
                .push(text::body("/").size(13.0).class(crate::theme::tertiary_text()))
                .push(text::title3(current_title).size(15.5))
                .spacing(4)
                .align_y(Alignment::Center)
                .into()
        } else {
            text::title3(page_info.title.as_str()).size(15.5).into()
        };

        let drag_space = mouse_area(
            container(space().width(Length::Fill).height(Length::Fill))
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .on_drag(Message::WindowDrag)
        .on_double_click(Message::WindowToggleMaximize);

        let is_dark = cosmic::theme::is_dark();
        let theme_toggle = button::custom(
            container(
                row::with_capacity(2)
                    .push(
                        icon::from_name(if is_dark {
                            "weather-clear-symbolic"
                        } else {
                            "weather-clear-night-symbolic"
                        })
                        .symbolic(true)
                        .size(13)
                        .icon(),
                    )
                    .push(text::caption_heading(if is_dark {
                        fl!("light")
                    } else {
                        fl!("dark")
                    }))
                    .spacing(6)
                    .align_y(Alignment::Center),
            )
            .height(Length::Fixed(28.0))
            .padding([0, 10])
            .align_y(Alignment::Center),
        )
        .padding(0)
        .class(crate::theme::theme_pill())
        .on_press(Message::ToggleDarkMode);

        let win_btn = |name: &'static str, msg: Message, close: bool| {
            button::custom(
                container(
                    icon::from_name(name)
                        .symbolic(true)
                        .size(14)
                        .icon(),
                )
                .width(Length::Fixed(28.0))
                .height(Length::Fixed(28.0))
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
            )
            .padding(0)
            .class(if close {
                crate::theme::close_button()
            } else {
                crate::theme::tool_button()
            })
            .on_press(msg)
        };

        let controls = row::with_capacity(5)
            .push(theme_toggle)
            .push(
                container(cosmic::iced::widget::rule::vertical(1).class(crate::theme::rule()))
                    .height(Length::Fixed(18.0))
                    .padding([0, 4]),
            )
            .push(win_btn("window-minimize-symbolic", Message::WindowMinimize, false))
            .push(win_btn("window-maximize-symbolic", Message::WindowToggleMaximize, false))
            .push(win_btn("window-close-symbolic", Message::WindowClose, true))
            .spacing(4)
            .align_y(Alignment::Center);

        container(
            row::with_capacity(3)
                .push(left)
                .push(drag_space)
                .push(controls)
                .spacing(12)
                .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fixed(52.0))
        .padding([0, 14, 0, 36])
        .align_y(Alignment::Center)
        .into()
    }

    fn subtask_to_page(&self, cmd: &PageCommands) -> Option<Entity> {
        match cmd {
            #[cfg(feature = "page-accessibility")]
            PageCommands::Accessibility => self.pages.page_id::<accessibility::Page>(),
            #[cfg(feature = "page-accessibility")]
            PageCommands::AccessibilityMagnifier => {
                self.pages.page_id::<accessibility::magnifier::Page>()
            }
            #[cfg(feature = "page-about")]
            PageCommands::About => self.pages.page_id::<system::about::Page>(),
            #[cfg(feature = "page-agent")]
            PageCommands::Agent => self.pages.page_id::<agent::Page>(),
            PageCommands::Appearance { command: _ } => {
                self.pages.page_id::<desktop::appearance::Page>()
            }
            PageCommands::Applications => self.pages.page_id::<applications::Page>(),
            #[cfg(feature = "page-bluetooth")]
            PageCommands::Bluetooth => self.pages.page_id::<bluetooth::Page>(),
            #[cfg(feature = "page-date")]
            PageCommands::DateTime => self.pages.page_id::<time::date::Page>(),
            #[cfg(feature = "page-default-apps")]
            PageCommands::DefaultApps => self.pages.page_id::<applications::default_apps::Page>(),
            PageCommands::Desktop => self.pages.page_id::<desktop::Page>(),
            PageCommands::DesktopIcons => self.pages.page_id::<desktop::icons::Page>(),
            #[cfg(feature = "page-display")]
            PageCommands::Displays => self.pages.page_id::<display::Page>(),
            #[cfg(feature = "wayland")]
            PageCommands::Dock => self.pages.page_id::<desktop::dock::Page>(),
            #[cfg(feature = "wayland")]
            PageCommands::DockApplet => self.pages.page_id::<desktop::dock::applets::Page>(),
            #[cfg(feature = "page-input")]
            PageCommands::Input => self.pages.page_id::<input::Page>(),
            #[cfg(feature = "page-input")]
            PageCommands::InputMethod => self.pages.page_id::<input::input_method::Page>(),
            #[cfg(feature = "page-input")]
            PageCommands::Keyboard => self.pages.page_id::<input::keyboard::Page>(),
            #[cfg(feature = "page-legacy-applications")]
            PageCommands::LegacyApplications => self
                .pages
                .page_id::<applications::legacy_applications::Page>(),
            #[cfg(feature = "page-input")]
            PageCommands::Mouse => self.pages.page_id::<input::mouse::Page>(),
            #[cfg(feature = "page-networking")]
            PageCommands::Network => self.pages.page_id::<networking::Page>(),
            PageCommands::Notifications => {
                self.pages.page_id::<system::notifications::Page>()
            }
            #[cfg(feature = "wayland")]
            PageCommands::Panel => self.pages.page_id::<desktop::panel::Page>(),
            #[cfg(feature = "wayland")]
            PageCommands::PanelApplet => {
                self.pages.page_id::<desktop::panel::applets_inner::Page>()
            }
            PageCommands::Passwords => self.pages.page_id::<passwords::Page>(),
            #[cfg(feature = "page-power")]
            PageCommands::Power => self.pages.page_id::<power::Page>(),
            #[cfg(feature = "page-power")]
            PageCommands::DesktopWidgets => self.pages.page_id::<desktop::widgets::Page>(),
            #[cfg(feature = "page-display")]
            PageCommands::NightLight => self.pages.page_id::<display::night_light::Page>(),
            PageCommands::LockScreen => self.pages.page_id::<system::lock_screen::Page>(),
            PageCommands::Motion => self.pages.page_id::<accessibility::motion::Page>(),
            PageCommands::TextSize => self.pages.page_id::<accessibility::text_size::Page>(),
            PageCommands::SystemSounds => self.pages.page_id::<sound::system_sounds::Page>(),
            PageCommands::Backup => self.pages.page_id::<system::backup::Page>(),
            PageCommands::Privacy => self.pages.page_id::<system::privacy::Page>(),
            PageCommands::Sharing => self.pages.page_id::<system::sharing::Page>(),
            PageCommands::OnlineAccounts => self.pages.page_id::<system::online_accounts::Page>(),
            PageCommands::Firewall => self.pages.page_id::<system::firewall::Page>(),
            PageCommands::DeviceSecurity => self.pages.page_id::<system::security::Page>(),
            PageCommands::Printers => self.pages.page_id::<system::printers::Page>(),
            PageCommands::Storage => self.pages.page_id::<system::storage::Page>(),
            PageCommands::Battery => self.pages.page_id::<power::battery::Page>(),
            #[cfg(feature = "page-region")]
            PageCommands::RegionLanguage => self.pages.page_id::<time::region::Page>(),
            #[cfg(feature = "page-sound")]
            PageCommands::Sound => self.pages.page_id::<sound::Page>(),
            PageCommands::InstalledApps => self.pages.page_id::<applications::installed_apps::Page>(),
            PageCommands::StartupApps => self.pages.page_id::<applications::startup_apps::Page>(),
            PageCommands::System => self.pages.page_id::<system::Page>(),
            PageCommands::Time => self.pages.page_id::<time::Page>(),
            #[cfg(feature = "page-input")]
            PageCommands::Touchpad => self.pages.page_id::<input::touchpad::Page>(),
            #[cfg(feature = "page-users")]
            PageCommands::Users => self.pages.page_id::<system::users::Page>(),
            #[cfg(feature = "page-networking")]
            PageCommands::Vpn => self.pages.page_id::<networking::vpn::Page>(),
            PageCommands::Wallpaper => self.pages.page_id::<desktop::wallpaper::Page>(),
            #[cfg(feature = "page-window-management")]
            PageCommands::WindowManagement => {
                self.pages.page_id::<desktop::window_management::Page>()
            }
            #[cfg(feature = "page-networking")]
            PageCommands::Wired => self.pages.page_id::<networking::wired::Page>(),
            #[cfg(feature = "page-networking")]
            PageCommands::Wireless => self.pages.page_id::<networking::wifi::Page>(),
            #[cfg(feature = "page-workspaces")]
            PageCommands::Workspaces => self.pages.page_id::<desktop::workspaces::Page>(),
        }
    }

    fn id(&self) -> cosmic::iced::id::Id {
        let cur_page_name = self.pages.info[self.active_page].id.as_ref();
        cosmic::iced::id::Id::new(cur_page_name.to_owned())
    }
}

#[derive(Clone, Debug)]
pub enum Message {
    AskYu,
    CheckPendingPage,
    #[cfg(feature = "wayland")]
    DesktopInfo,
    Error(String),
    None,
    OpenContextDrawer(Entity),
    #[cfg(feature = "wayland")]
    OutputAdded(OutputInfo, WlOutput),
    #[cfg(feature = "wayland")]
    OutputRemoved(WlOutput),
    Page(page::Entity),
    SidebarPage(page::Entity),
    PageMessage(crate::pages::Message),
    #[cfg(feature = "wayland")]
    PanelConfig(Box<CosmicPanelConfig>),
    #[cfg(feature = "cosmic-comp-config")]
    CompConfig(Box<CosmicCompConfig>),
    SearchActivate,
    SearchActivateWith(String),
    SearchChanged(String),
    SearchClear,
    SearchSubmit,
    AskYuSearch,
    SetTheme(cosmic::theme::Theme),
    SetWindowTitle,
    Surface(surface::Action),
    ToggleDarkMode,
    OpenSystem,
    UserProfileLoaded {
        name: Option<String>,
        avatar: Option<std::path::PathBuf>,
    },
    WindowDrag,
    WindowMinimize,
    WindowToggleMaximize,
    WindowClose,
}

impl cosmic::Application for SettingsApp {
    type Executor = cosmic::executor::single::Executor;
    type Flags = crate::Args;
    type Message = Message;

    const APP_ID: &'static str = "com.yuos.Settings";

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(mut core: Core, flags: Self::Flags) -> (Self, Task<Self::Message>) {
        core.window.show_headerbar = false;
        core.window.content_container = false;
        core.window.show_window_menu = false;

        let config = Config::new();
        let (user_name, user_initials, user_avatar, device_label, kernel_label) =
            detect_host_profile();

        let mut app = SettingsApp {
            active_page: page::Entity::default(),
            active_context_page: None,
            last_active_page: config.active_page(),
            loaded_pages: BTreeSet::new(),
            config,
            core,
            nav_model: nav_bar::Model::default(),
            pages: page::Binder::default(),
            search_active: false,
            search_id: cosmic::widget::Id::unique(),
            search_input: String::new(),
            search_selections: Vec::default(),
            context_title: None,
            user_name,
            user_initials,
            user_avatar,
            device_label,
            kernel_label,
        };

        #[cfg(feature = "page-networking")]
        app.insert_page::<networking::Page>();
        #[cfg(feature = "page-bluetooth")]
        app.insert_page::<bluetooth::Page>();
        let desktop_id = app.insert_page::<desktop::Page>().id();
        #[cfg(feature = "page-display")]
        app.insert_page::<display::Page>();
        #[cfg(feature = "page-sound")]
        app.insert_page::<sound::Page>();
        #[cfg(feature = "page-power")]
        app.insert_page::<power::Page>();
        #[cfg(feature = "page-input")]
        app.insert_page::<input::Page>();
        app.insert_page::<applications::Page>();
        #[cfg(feature = "page-agent")]
        app.insert_page::<agent::Page>();
        app.insert_page::<passwords::Page>();
        app.insert_page::<time::Page>();
        #[cfg(feature = "page-accessibility")]
        app.insert_page::<accessibility::Page>();
        app.insert_page::<system::Page>();

        let active_id = match flags.sub_command {
            Some(p) => app.subtask_to_page(&p),
            None => crate::display_settings::take_pending_settings_page()
                .and_then(|page_id| app.pages.find_page_by_id(&page_id).map(|(id, _)| id))
                .or_else(|| {
                    app.pages
                        .find_page_by_id(&app.last_active_page)
                        .map(|(id, _info)| id)
                }),
        }
        .unwrap_or(desktop_id);

        let task = Task::batch([
            cosmic::command::set_theme(crate::owner_config::theme()
                .unwrap_or_else(|_| cosmic::theme::system_preference())),
            app.activate_page(active_id),
            cosmic::task::future(load_accounts_profile()),
        ]);
        (app, task)
    }

    fn nav_model(&self) -> Option<&nav_bar::Model> {
        None
    }

    fn nav_bar(&self) -> Option<Element<'_, cosmic::Action<Message>>> {
        None
    }

    fn on_app_exit(&mut self) -> Option<Self::Message> {
        self.pages.on_leave(self.active_page);
        None
    }

    fn on_escape(&mut self) -> Task<Self::Message> {
        if self.search_active {
            self.search_active = false;
            self.search_clear();
        } else if self.core.window.show_context {
            return self.close_context_drawer();
        } else {
            self.close_condensed_nav();
        }

        Task::none()
    }

    fn on_nav_select(&mut self, id: nav_bar::Id) -> Task<Self::Message> {
        if let Some(page) = self.nav_model.data::<page::Entity>(id).copied() {
            return self.activate_page(page);
        }

        Task::none()
    }

    fn on_search(&mut self) -> Task<Self::Message> {
        self.search_active = true;
        // Search results render in the content area, which the condensed nav overlay hides.
        self.close_condensed_nav();
        cosmic::widget::text_input::focus(self.search_id.clone())
    }

    fn subscription(&self) -> Subscription<Message> {
        let page = &self.pages.page[self.active_page];

        let subscriptions = vec![
            #[cfg(feature = "ashpd")]
            crate::subscription::daytime().map(|daytime| {
                Message::PageMessage(pages::Message::Appearance(appearance::Message::Daytime(
                    daytime,
                )))
            }),
            event::listen_with(|event, status, _id| match event {
                #[cfg(feature = "wayland")]
                iced::Event::PlatformSpecific(PlatformSpecific::Wayland(
                    wayland::Event::Output(wayland::OutputEvent::Created(Some(info)), o),
                )) if info.name.is_some() => Some(Message::OutputAdded(info, o)),
                #[cfg(feature = "wayland")]
                iced::Event::PlatformSpecific(PlatformSpecific::Wayland(
                    wayland::Event::Output(wayland::OutputEvent::Removed, o),
                )) => Some(Message::OutputRemoved(o)),
                iced::Event::Window(window::Event::Focused) => Some(Message::CheckPendingPage),
                iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Character(c),
                    modifiers: m,
                    ..
                }) if status == event::Status::Ignored && !m.control() && !m.alt() && !m.logo() => {
                    Some(Message::SearchActivateWith(c.to_string()))
                }
                _ => None,
            }),
            #[cfg(feature = "wayland")]
            // Watch for changes to installed desktop entries
            desktop_files(0).map(|_| Message::DesktopInfo),
            crate::display_settings::watch_settings_page().map(|_| Message::CheckPendingPage),
            // Watch for configuration changes to the panel.
            // TODO: This should only be active when the panel page is active.
            #[cfg(feature = "wayland")]
            crate::owner_config::watch::<CosmicPanelConfig>("com.yuos.Panel.Panel")
                .map(|update| {
                    for why in update.errors {
                        tracing::error!(?why, "panel config load error");
                    }

                    Message::PanelConfig(Box::new(update.config))
                }),
            // TODO: This should only be active when the dock page is active.
            #[cfg(feature = "wayland")]
            crate::owner_config::watch::<CosmicPanelConfig>("com.yuos.Panel.Dock")
                .map(|update| {
                    for why in update.errors {
                        tracing::error!(?why, "dock config load error");
                    }

                    Message::PanelConfig(Box::new(update.config))
                }),
            page.subscription(self.core()).map(Message::PageMessage),
            #[cfg(feature = "cosmic-comp-config")]
            crate::owner_config::watch::<CosmicCompConfig>("com.yuos.Comp")
                .map(|update| {
                    for why in update.errors {
                        tracing::error!(?why, "comp config load error");
                    }

                    Message::CompConfig(Box::new(update.config))
                }),
        ];

        Subscription::batch(subscriptions)
    }

    #[allow(clippy::too_many_lines)]
    fn update(&mut self, message: Message) -> Task<Self::Message> {
        match message {
            Message::AskYu => {
                let page_info = &self.pages.info[self.active_page];
                if let Err(err) = crate::yuos_glue::ask_yu_page(&page_info.id, &page_info.title) {
                    tracing::error!(?err, "failed to open Ask Yu OS overlay");
                }
            }
            Message::CheckPendingPage => {
                if let Some(page_id) = crate::display_settings::take_pending_settings_page() {
                    if let Some((id, _)) = self.pages.find_page_by_id(&page_id) {
                        return self.activate_page(id);
                    }
                }
                if self.pages.info[self.active_page].id.as_ref() == "panel" {
                    return self
                        .pages
                        .on_enter(self.active_page)
                        .map(Message::PageMessage)
                        .map(Into::into);
                }
            }

            Message::Page(page) => return self.activate_page(page),

            Message::SidebarPage(page) => {
                if self.core.is_condensed() {
                    self.core.nav_bar_toggle_condensed();
                }
                return self.activate_page(page);
            }

            Message::None => (),

            Message::SetWindowTitle => return self.set_title(),

            Message::SearchChanged(phrase) => {
                self.search_active = true;
                return self.search_changed(phrase);
            }

            Message::SearchActivate => return self.on_search(),

            Message::SearchActivateWith(phrase) => {
                return self.on_search().chain(self.search_changed(phrase));
            }

            Message::SearchClear => {
                self.search_active = false;
                self.search_clear();
            }

            Message::SearchSubmit => {
                self.search_active = true;
                if self.core.is_condensed() && self.core.nav_bar_active() {
                    self.core.nav_bar_toggle_condensed();
                }
            }

            Message::AskYuSearch => {
                // Bridge yuos-settings' literal search to the kernel
                // agent so a natural-language query like "make pointer
                // bigger" can be resolved to the relevant settings page
                // even when keyword matching falls flat. The agent has
                // access to the `settings.search` MCP tool we ship — it
                // can iterate page ids/titles itself and tell the user
                // which page to open.
                let query = self.search_input.trim().to_string();
                if !query.is_empty() {
                    if let Err(err) = crate::yuos_glue::ask_yu_search(&query) {
                        tracing::error!(?err, "failed to open Ask Yu OS overlay");
                    }
                }
            }

            Message::PageMessage(message) => match message {
                crate::pages::Message::CloseContextDrawer => return self.close_context_drawer(),
                crate::pages::Message::AiBudget(message) => {
                    if let Some(page) = self.pages.page_mut::<system::ai_budget::Page>() {
                        return page
                            .update(message)
                            .map(|message| Message::PageMessage(message).into());
                    }
                }
                crate::pages::Message::Extra(id, message) => {
                    return self
                        .update_extra(id, message)
                        .map(|message| Message::PageMessage(message).into());
                }
                crate::pages::Message::Notifications(message) => {
                    if let Some(page) = self.pages.page_mut::<system::notifications::Page>() {
                        return page
                            .update(message)
                            .map(|message| Message::PageMessage(message).into());
                    }
                }
                #[cfg(feature = "page-users")]
                crate::pages::Message::MachineSettings(login, message) => {
                    let task = if login {
                        self.pages
                            .page_mut::<system::machine::SignInPage>()
                            .map(|page| page.update(message))
                    } else {
                        self.pages
                            .page_mut::<system::machine::UpdatesPage>()
                            .map(|page| page.update(message))
                    };
                    if let Some(task) = task {
                        return task.map(|message| Message::PageMessage(message).into());
                    }
                }

                #[cfg(feature = "page-accessibility")]
                crate::pages::Message::Accessibility(message) => {
                    if let Some(page) = self.pages.page_mut::<accessibility::Page>() {
                        return page.update(message).map(Into::into);
                    }
                }
                #[cfg(feature = "page-about")]
                crate::pages::Message::About(message) => {
                    if let Some(page) = self.pages.page_mut::<system::about::Page>() {
                        return page.update(message).map(Into::into);
                    }
                }
                #[cfg(feature = "page-agent")]
                crate::pages::Message::Agent(modality, message) => match modality {
                    agent::Modality::Llm => {
                        if let Some(page) = self.pages.page_mut::<agent::llm::Page>() {
                            return page.update(message).map(Into::into);
                        }
                    }
                    agent::Modality::Decision => {
                        if let Some(page) = self.pages.page_mut::<agent::decision::Page>() {
                            return page.update(message).map(Into::into);
                        }
                    }
                    agent::Modality::Tts => {
                        if let Some(page) = self.pages.page_mut::<agent::tts::Page>() {
                            return page.update(message).map(Into::into);
                        }
                    }
                    agent::Modality::Stt => {
                        if let Some(page) = self.pages.page_mut::<agent::stt::Page>() {
                            return page.update(message).map(Into::into);
                        }
                    }
                    agent::Modality::Imagegen => {
                        if let Some(page) = self.pages.page_mut::<agent::imagegen::Page>() {
                            return page.update(message).map(Into::into);
                        }
                    }
                    agent::Modality::Embed => {
                        if let Some(page) = self.pages.page_mut::<agent::embed::Page>() {
                            return page.update(message).map(Into::into);
                        }
                    }
                },
                #[cfg(feature = "page-accessibility")]
                crate::pages::Message::AccessibilityMagnifier(message) => {
                    if let Some(page) = self.pages.page_mut::<accessibility::magnifier::Page>() {
                        return page.update(self.active_page, message).map(Into::into);
                    }
                }
                #[cfg(feature = "page-input")]
                crate::pages::Message::AccessibilityShortcuts(message) => {
                    if let Some(page) = self
                        .pages
                        .page_mut::<input::keyboard::shortcuts::accessibility::Page>()
                    {
                        return page.update(message).map(Into::into);
                    }
                }
                crate::pages::Message::Appearance(message) => {
                    if let Some(page) = self.pages.page_mut::<appearance::Page>() {
                        return page.update(message).map(Into::into);
                    }
                }

                crate::pages::Message::Applications(message) => {
                    if let Some(page) = self.pages.page_mut::<applications::Page>() {
                        return page.update(message).map(Into::into);
                    }
                }

                crate::pages::Message::Passwords(message) => {
                    if let Some(page) = self.pages.page_mut::<passwords::Page>() {
                        return page
                            .update(message)
                            .map(|message| Message::PageMessage(message).into());
                    }
                }

                #[cfg(feature = "page-bluetooth")]
                crate::pages::Message::Bluetooth(message) => {
                    if let Some(page) = self.pages.page_mut::<bluetooth::Page>() {
                        return page.update(message).map(Into::into);
                    }
                }

                #[cfg(feature = "page-date")]
                crate::pages::Message::DateAndTime(message) => {
                    if let Some(page) = self.pages.page_mut::<time::date::Page>() {
                        return page.update(message).map(Into::into);
                    }
                }

                #[cfg(feature = "page-default-apps")]
                crate::pages::Message::DefaultApps(message) => {
                    if let Some(page) = self.pages.page_mut::<applications::default_apps::Page>() {
                        return page.update(message).map(Into::into);
                    }
                }

                crate::pages::Message::Desktop(message) => {
                    page::update!(self.pages, message, desktop::Page);
                }

                crate::pages::Message::DesktopIcons(message) => {
                    if let Some(page) = self.pages.page_mut::<desktop::icons::Page>() {
                        return page.update(message).map(Into::into);
                    }
                }

                crate::pages::Message::DesktopWallpaper(message) => {
                    if let Some(page) = self.pages.page_mut::<desktop::wallpaper::Page>() {
                        return page.update(message).map(Into::into);
                    }
                }

                #[cfg(feature = "page-workspaces")]
                crate::pages::Message::DesktopWorkspaces(message) => {
                    page::update!(self.pages, message, desktop::workspaces::Page);
                }

                #[cfg(feature = "page-display")]
                crate::pages::Message::Displays(message) => {
                    if let Some(page) = self.pages.page_mut::<display::Page>() {
                        return page.update(message).map(Into::into);
                    }
                }

                #[cfg(feature = "wayland")]
                crate::pages::Message::Dock(message) => {
                    if let Some(page) = self.pages.page_mut::<dock::Page>() {
                        return page.update(message).map(Into::into);
                    }
                }

                #[cfg(feature = "wayland")]
                crate::pages::Message::DockApplet(message) => {
                    if let Some(page) = self.pages.page_mut::<dock::applets::Page>() {
                        return page.update(message).map(Into::into);
                    }
                }

                #[cfg(feature = "page-input")]
                crate::pages::Message::Input(message) => {
                    if let Some(page) = self.pages.page_mut::<input::Page>() {
                        return page.update(message).map(Into::into);
                    }
                }

                #[cfg(feature = "page-input")]
                crate::pages::Message::InputMethod(message) => {
                    if let Some(page) = self.pages.page_mut::<input::input_method::Page>() {
                        return page.update(message).map(Into::into);
                    }
                }

                #[cfg(feature = "page-input")]
                crate::pages::Message::Keyboard(message) => {
                    if let Some(page) = self.pages.page_mut::<input::keyboard::Page>() {
                        return page.update(message).map(Into::into);
                    }
                }

                #[cfg(feature = "page-input")]
                crate::pages::Message::KeyboardShortcuts(message) => {
                    if let Some(page) = self.pages.page_mut::<input::keyboard::shortcuts::Page>() {
                        return page.update(message).map(Into::into);
                    }
                }

                #[cfg(feature = "page-input")]
                crate::pages::Message::CustomShortcuts(message) => {
                    if let Some(page) = self
                        .pages
                        .page_mut::<input::keyboard::shortcuts::custom::Page>()
                    {
                        return page.update(message).map(Into::into);
                    }
                }

                #[cfg(feature = "page-legacy-applications")]
                crate::pages::Message::LegacyApplications(message) => {
                    if let Some(page) = self
                        .pages
                        .page_mut::<applications::legacy_applications::Page>()
                    {
                        return page.update(message).map(Into::into);
                    }
                }

                #[cfg(feature = "page-input")]
                crate::pages::Message::ManageWindowShortcuts(message) => {
                    if let Some(page) = self
                        .pages
                        .page_mut::<input::keyboard::shortcuts::manage_windows::Page>()
                    {
                        return page.update(message).map(Into::into);
                    }
                }

                #[cfg(feature = "page-input")]
                crate::pages::Message::MoveWindowShortcuts(message) => {
                    if let Some(page) = self
                        .pages
                        .page_mut::<input::keyboard::shortcuts::move_window::Page>()
                    {
                        return page.update(message).map(Into::into);
                    }
                }

                #[cfg(feature = "page-input")]
                crate::pages::Message::NavShortcuts(message) => {
                    if let Some(page) = self
                        .pages
                        .page_mut::<input::keyboard::shortcuts::nav::Page>()
                    {
                        return page.update(message).map(Into::into);
                    }
                }

                #[cfg(feature = "page-region")]
                crate::pages::Message::Region(message) => {
                    if let Some(page) = self.pages.page_mut::<time::region::Page>() {
                        return page.update(message).map(Into::into);
                    }
                }

                #[cfg(feature = "page-sound")]
                crate::pages::Message::Sound(message) => {
                    if let Some(page) = self.pages.page_mut::<sound::Page>() {
                        return page.update(message).map(Into::into);
                    }
                }

                #[cfg(feature = "page-sound")]
                crate::pages::Message::SoundDeviceProfiles(message) => {
                    if let Some(page) = self.pages.page_mut::<sound::device_profiles::Page>() {
                        return page.update(message).map(Into::into);
                    }
                }

                crate::pages::Message::InstalledApps(message) => {
                    if let Some(page) = self.pages.page_mut::<applications::installed_apps::Page>() {
                        return page.update(message).map(Into::into);
                    }
                }

                crate::pages::Message::StartupApps(message) => {
                    if let Some(page) = self.pages.page_mut::<applications::startup_apps::Page>() {
                        return page.update(message).map(Into::into);
                    }
                }

                #[cfg(feature = "page-users")]
                crate::pages::Message::User(message) => {
                    let current_uid = u64::from(rustix::process::getuid().as_raw());
                    let mut refresh_profile = false;
                    match &message {
                        system::users::Message::LoadedIcon(uid, path, _)
                            if *uid == current_uid && path.is_file() =>
                        {
                            self.user_avatar =
                                Some(cosmic::widget::image::Handle::from_path(path.clone()));
                        }
                        system::users::Message::ApplyEdit(_, _) => {
                            refresh_profile = true;
                        }
                        _ => {}
                    }
                    if let Some(page) = self.pages.page_mut::<system::users::Page>() {
                        let task = page.update(message).map(Into::into);
                        if refresh_profile {
                            return Task::batch([
                                task,
                                cosmic::task::future(load_accounts_profile()),
                            ]);
                        }
                        return task;
                    }
                }

                #[cfg(feature = "page-input")]
                crate::pages::Message::SystemShortcuts(message) => {
                    if let Some(page) = self
                        .pages
                        .page_mut::<input::keyboard::shortcuts::system::Page>()
                    {
                        return page.update(message).map(Into::into);
                    }
                }

                #[cfg(feature = "page-input")]
                crate::pages::Message::TilingShortcuts(message) => {
                    if let Some(page) = self
                        .pages
                        .page_mut::<input::keyboard::shortcuts::tiling::Page>()
                    {
                        return page.update(message).map(Into::into);
                    }
                }

                crate::pages::Message::External { .. } => {
                    todo!("external plugins not supported yet");
                }

                crate::pages::Message::Page(page) => {
                    return self.activate_page(page);
                }

                #[cfg(feature = "page-networking")]
                crate::pages::Message::Networking(message) => {
                    if let Some(page) = self.pages.page_mut::<networking::Page>() {
                        return page.update(message).map(Into::into);
                    }
                }

                #[cfg(feature = "wayland")]
                crate::pages::Message::Panel(message) => {
                    if let Some(page) = self.pages.page_mut::<panel::Page>() {
                        return page.update(message).map(Into::into);
                    }
                }

                #[cfg(feature = "wayland")]
                crate::pages::Message::PanelApplet(message) => {
                    if let Some(page) = self.pages.page_mut::<applets_inner::Page>() {
                        return page.update(message).map(Into::into);
                    }
                }

                #[cfg(feature = "page-power")]
                crate::pages::Message::Power(message) => {
                    if let Some(page) = self.pages.page_mut::<power::Page>() {
                        return page.update(message).map(Into::into);
                    }
                }

                #[cfg(feature = "page-networking")]
                crate::pages::Message::Vpn(message) => {
                    if let Some(page) = self.pages.page_mut::<networking::vpn::Page>() {
                        return page.update(message).map(Into::into);
                    }
                }

                #[cfg(feature = "page-networking")]
                crate::pages::Message::WiFi(message) => {
                    if let Some(page) = self.pages.page_mut::<networking::wifi::Page>() {
                        return page.update(message).map(Into::into);
                    }
                }

                #[cfg(feature = "page-window-management")]
                crate::pages::Message::WindowManagement(message) => {
                    if let Some(page) = self.pages.page_mut::<desktop::window_management::Page>() {
                        return page.update(message).map(Into::into);
                    }
                }

                #[cfg(feature = "page-networking")]
                crate::pages::Message::Wired(message) => {
                    if let Some(page) = self.pages.page_mut::<networking::wired::Page>() {
                        return page.update(message).map(Into::into);
                    }
                }

                #[cfg(feature = "page-workspaces")]
                crate::pages::Message::Workspaces(message) => {
                    if let Some(page) = self.pages.page_mut::<desktop::workspaces::Page>() {
                        return page.update(message).map(Into::into);
                    }
                }
            },

            #[cfg(feature = "wayland")]
            Message::OutputAdded(info, output) => {
                let mut commands = vec![];
                if let Some(page) = self.pages.page_mut::<panel::Page>() {
                    commands.push(
                        page.update(panel::Message(_panel::Message::OutputAdded(
                            info.name.clone().unwrap_or_default(),
                            output.clone(),
                        )))
                        .map(Into::into),
                    );
                }

                if let Some(page) = self.pages.page_mut::<dock::Page>() {
                    commands.push(
                        page.update(dock::Message::Inner(_panel::Message::OutputAdded(
                            info.name.unwrap_or_default(),
                            output,
                        )))
                        .map(Into::into),
                    );
                }
                return Task::batch(commands);
            }

            #[cfg(feature = "wayland")]
            Message::OutputRemoved(output) => {
                let mut commands = vec![];
                if let Some(page) = self.pages.page_mut::<panel::Page>() {
                    commands.push(
                        page.update(panel::Message(_panel::Message::OutputRemoved(
                            output.clone(),
                        )))
                        .map(Into::into),
                    );
                }

                if let Some(page) = self.pages.page_mut::<dock::Page>() {
                    commands.push(
                        page.update(dock::Message::Inner(_panel::Message::OutputRemoved(output)))
                            .map(Into::into),
                    );
                }
                return Task::batch(commands);
            }

            #[cfg(feature = "wayland")]
            Message::PanelConfig(config) if config.name.to_lowercase().contains("panel") => {
                let mut tasks = Vec::new();

                if let Some(page) = self.pages.page_mut::<panel::Page>() {
                    tasks.push(
                        page.update(panel::Message(_panel::Message::PanelConfig(config.clone())))
                            .map(Into::into),
                    );
                }

                if let Some(page) = self.pages.page_mut::<applets_inner::Page>() {
                    tasks.push(
                        page.update(applets_inner::Message::PanelConfig(config))
                            .map(Into::into),
                    );
                }

                return Task::batch(tasks);
            }

            #[cfg(feature = "wayland")]
            Message::PanelConfig(config) if config.name.to_lowercase().contains("dock") => {
                let mut tasks = Vec::new();

                if let Some(page) = self.pages.page_mut::<dock::Page>() {
                    tasks.push(
                        page.update(dock::Message::Inner(_panel::Message::PanelConfig(
                            config.clone(),
                        )))
                        .map(Into::into),
                    );
                }

                if let Some(page) = self.pages.page_mut::<dock::applets::Page>() {
                    tasks.push(
                        page.update(dock::applets::Message(applets_inner::Message::PanelConfig(
                            config,
                        )))
                        .map(Into::into),
                    );
                }

                return Task::batch(tasks);
            }

            #[cfg(feature = "cosmic-comp-config")]
            Message::CompConfig(comp_config) => {
                let mut tasks = Vec::new();

                #[cfg(feature = "page-window-management")]
                if let Some(page) = self
                    .pages
                    .page_mut::<crate::pages::desktop::window_management::Page>()
                {
                    tasks.push(
                        page.update(
                            crate::pages::desktop::window_management::Message::CompConfigUpdate(
                                comp_config.clone(),
                            ),
                        )
                        .map(Into::into),
                    );
                }

                #[cfg(feature = "page-accessibility")]
                if let Some(page) = self.pages.page_mut::<accessibility::magnifier::Page>() {
                    tasks.push(
                        page.update(
                            self.active_page,
                            crate::pages::accessibility::magnifier::Message::CompConfigUpdate(
                                comp_config.clone(),
                            ),
                        )
                        .map(Into::into),
                    );
                }

                return Task::batch(tasks);
            }

            #[cfg(feature = "wayland")]
            Message::PanelConfig(_) => {}
            #[cfg(feature = "wayland")]
            Message::DesktopInfo => {
                let info_list: Vec<_> = freedesktop_desktop_entry::Iter::new(
                    freedesktop_desktop_entry::default_paths(),
                )
                .filter_map(|p| applets_inner::Applet::try_from(Cow::from(p)).ok())
                .collect();

                page::update!(
                    self.pages,
                    dock::applets::Message(applets_inner::Message::Applets(info_list.clone())),
                    dock::applets::Page
                );
                if let Some(page) = self.pages.page_mut::<applets_inner::Page>() {
                    return page
                        .update(applets_inner::Message::Applets(info_list))
                        .map(Into::into);
                }
            }

            Message::SetTheme(t) => {
                return cosmic::command::set_theme(t);
            }
            Message::ToggleDarkMode => {
                let target_dark = !cosmic::theme::is_dark();
                if let Some(page) = self.pages.page_mut::<appearance::Page>() {
                    return page
                        .update(appearance::Message::ThemePreset {
                            auto: false,
                            dark: target_dark,
                        })
                        .map(Into::into);
                }
            }
            Message::OpenSystem => {
                if let Some(id) = self.pages.page_id::<system::Page>() {
                    return self.activate_page(id);
                }
            }
            Message::UserProfileLoaded { name, avatar } => {
                if let Some(name) = name {
                    self.user_initials = initials_from(&name);
                    self.user_name = name;
                }
                if let Some(path) = avatar {
                    self.user_avatar = Some(cosmic::widget::image::Handle::from_path(path));
                }
            }
            Message::WindowDrag => {
                if let Some(id) = self.core.main_window_id() {
                    return window::drag(id);
                }
            }
            Message::WindowMinimize => {
                if let Some(id) = self.core.main_window_id() {
                    return window::minimize(id, true);
                }
            }
            Message::WindowToggleMaximize => {
                if let Some(id) = self.core.main_window_id() {
                    return window::toggle_maximize(id);
                }
            }
            Message::WindowClose => {
                if let Some(id) = self.core.main_window_id() {
                    return window::close(id);
                }
            }
            Message::OpenContextDrawer(page) => {
                self.core.window.show_context = true;
                self.active_context_page = Some(page);
            }

            Message::Error(error) => {
                tracing::error!(error, "error occurred");
            }
            Message::Surface(a) => {
                return cosmic::task::message(cosmic::Action::Cosmic(
                    cosmic::app::Action::Surface(a),
                ));
            }
        }

        Task::none()
    }

    #[cfg(feature = "single-instance")]
    fn dbus_activation(&mut self, msg: cosmic::dbus_activation::Message) -> Task<Self::Message> {
        match msg.msg {
            cosmic::dbus_activation::Details::Activate
            | cosmic::dbus_activation::Details::Open { .. } => None,
            cosmic::dbus_activation::Details::ActivateAction { action, .. } => {
                PageCommands::from_str(&action)
                    .ok()
                    .and_then(|action| self.subtask_to_page(&action))
                    .map(|e| self.activate_page(e))
            }
        }
        .unwrap_or_else(Task::none)
    }

    fn view(&self) -> Element<'_, Message> {
        let body = if self.search_active && !self.search_input.is_empty() {
            self.search_view()
        } else if let Some(content) = self.pages.content(self.active_page) {
            self.page_view(content)
        } else if let Some(sub_pages) = self.pages.sub_pages(self.active_page) {
            self.sub_page_view(sub_pages)
        } else {
            self.page_container(cosmic::widget::space())
        };

        let main_pane = container(
            column::with_capacity(2)
                .push(self.topbar())
                .push(body)
                .height(Length::Fill)
                .width(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .class(crate::theme::page());

        row::with_capacity(3)
            .push(self.sidebar())
            .push(cosmic::iced::widget::rule::vertical(1).class(crate::theme::rule()))
            .push(main_pane)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    #[allow(clippy::too_many_lines)]
    fn view_window(&self, id: window::Id) -> Element<'_, Message> {
        panic!("unknown window ID: {id:?}");
    }

    fn context_drawer(&self) -> Option<ContextDrawer<'_, Message>> {
        if self.core.window.show_context {
            self.active_context_page.and_then(|context_page| {
                self.pages.context_drawer(context_page).map(|cd| {
                    let cd = cd.map(Message::from);

                    // TODO: The page should handle this?
                    if let Some(title) = self.context_title.as_ref() {
                        cd.title(title)
                    } else {
                        cd
                    }
                })
            })
        } else {
            None
        }
    }

    fn dialog(&self) -> Option<Element<'_, Self::Message>> {
        self.pages
            .dialog(self.active_page)
            .map(|e| e.map(Message::PageMessage))
    }

    fn system_theme_update(
        &mut self,
        _keys: &[&'static str],
        new_theme: &cosmic::cosmic_theme::Theme,
    ) -> Task<Self::Message> {
        let mut tasks = Vec::new();
        #[cfg(feature = "page-accessibility")]
        if let Some(page) = self.pages.page_mut::<accessibility::Page>() {
            tasks.push(
                page.update(accessibility::Message::SystemTheme(Box::new(
                    new_theme.clone(),
                )))
                .map(Into::into),
            );
        }

        Task::batch(tasks)
    }
}

impl SettingsApp {
    /// Activates a page.
    fn activate_page(&mut self, page: page::Entity) -> Task<crate::Message> {
        let current_page = self.active_page;
        self.active_page = page;

        let mut leave_task = iced::Task::none();
        let mut close_context_drawer_task = iced::Task::none();

        if current_page != page {
            self.loaded_pages.remove(&current_page);

            close_context_drawer_task = self.close_context_drawer();

            leave_task = self
                .pages
                .on_leave(current_page)
                .unwrap_or(iced::Task::none())
                .map(Message::PageMessage)
                .map(Into::into);
            self.last_active_page = Box::from(&*self.pages.info[page].id);
            self.config.set_active_page(self.last_active_page.clone());
        }

        self.search_clear();
        self.search_active = false;
        self.activate_navbar(page);
        self.close_condensed_nav();
        self.loaded_pages.insert(page);

        let page_task = self
            .pages
            .on_enter(page)
            .map(Message::PageMessage)
            .map(Into::into);

        Task::batch(vec![
            leave_task,
            page_task,
            close_context_drawer_task,
            cosmic::task::future(async { Message::SetWindowTitle }),
        ])
    }

    fn set_title(&mut self) -> Task<crate::Message> {
        self.set_window_title(
            format!(
                "{} - {}",
                self.pages.info[self.active_page].title,
                crate::fl!("settings")
            ),
            self.core.main_window_id().unwrap(),
        )
    }

    /// Activates the navbar item associated with a page.
    fn activate_navbar(&mut self, mut page: page::Entity) {
        if let Some(parent) = self.pages.info[page].parent {
            page = parent;
        }

        if let Some(nav_id) = self.pages.data(page) {
            self.nav_model.activate(*nav_id);
        }
    }

    /// Hides the nav overlay in a condensed window so the page content is visible.
    fn close_condensed_nav(&mut self) {
        if self.core.is_condensed() && self.core.nav_bar_active() {
            self.core.nav_bar_toggle_condensed();
        }
    }

    fn update_extra(
        &mut self,
        id: &str,
        message: crate::pages::extra::Message,
    ) -> cosmic::Task<crate::pages::Message> {
        use crate::pages::extra::{Page, Spec};
        macro_rules! route {
            ($($spec:ty),* $(,)?) => {
                $(
                    if id == <$spec as Spec>::ID {
                        return self
                            .pages
                            .page_mut::<Page<$spec>>()
                            .map_or_else(cosmic::Task::none, |page| page.update(message));
                    }
                )*
            };
        }
        #[cfg(feature = "page-power")]
        route!(power::battery::Battery);
        route!(system::lock_screen::LockScreen, desktop::widgets::Widgets);
        route!(accessibility::motion::Motion, accessibility::text_size::TextSize);
        route!(sound::system_sounds::SystemSounds);
        route!(system::backup::Backup);
        route!(system::privacy::Privacy);
        route!(system::sharing::Sharing);
        route!(system::online_accounts::OnlineAccounts);
        route!(system::firewall::Firewall);
        route!(system::security::Security);
        route!(system::printers::Printers);
        route!(system::storage::Storage);
        #[cfg(feature = "page-display")]
        route!(display::night_light::NightLight);
        cosmic::Task::none()
    }

    fn close_context_drawer(&mut self) -> Task<Message> {
        self.core.window.show_context = false;
        self.active_context_page = None;
        self.pages
            .on_context_drawer_close(self.active_page)
            .unwrap_or(iced::Task::none())
            .map(Message::PageMessage)
            .map(Into::into)
    }

    /// Adds a main page to the settings application.
    fn insert_page<P: page::AutoBind<crate::pages::Message>>(
        &mut self,
    ) -> page::Insert<'_, crate::pages::Message> {
        let id = self.pages.register::<P>().id();
        self.navbar_insert(id);

        page::Insert {
            model: &mut self.pages,
            id,
        }
    }

    fn navbar_insert(&mut self, id: page::Entity) -> segmented_button::SingleSelectEntityMut<'_> {
        let page = &self.pages.info[id];

        self.nav_model
            .insert()
            .text(page.title.clone())
            .icon(icon::from_name(&*page.icon_name))
            .data(id)
            .with_id(|nav_id| self.pages.data_set(id, nav_id))
    }

    /// Displays the view of a page.
    fn page_view(&self, content: &[section::Entity]) -> cosmic::Element<'_, Message> {
        let page = &self.pages.page[self.active_page];
        let page_info = &self.pages.info[self.active_page];
        let mut sections_column = Vec::with_capacity(content.len() + 2);

        if let Some(custom_header) = page.header() {
            sections_column.push(custom_header.map(Message::from));
        } else if let Some(element) = page.header_view() {
            sections_column.push(element.map(Message::from));
        }

        for id in content.iter().copied() {
            let section = &self.pages.sections[id];
            let model = &self.pages.page[self.active_page];

            if section
                .show_while
                .as_ref()
                .is_none_or(|func| func(model.as_ref()))
            {
                sections_column.push(
                    (section.view_fn)(&self.pages, model.as_ref(), section)
                        .map(Message::PageMessage),
                );
            }
        }

        if page_info.id == "applications" {
            if let Some(sub_pages) = self.pages.sub_pages(self.active_page) {
                sections_column.push(
                    column::with_capacity(2)
                        .push(
                            container(
                                text::caption_heading(fl!("application-settings"))
                                    .class(crate::theme::secondary_text()),
                            )
                            .padding([0, 4]),
                        )
                        .push(self.sub_page_list(sub_pages))
                        .spacing(8)
                        .into(),
                );
            }
        }

        self.page_container(settings::view_column(sections_column).spacing(20))
            .apply(scrollable)
            .height(Length::Fill)
            .spacing(4.0)
            .scrollbar_width(4.0)
            .scroller_width(4.0)
            .scrollbar_padding(0.0)
            .class(cosmic::style::iced::Scrollable::Minimal)
            .apply(|w| id_container(w, self.id()))
            .into()
    }

    fn search_changed(&mut self, phrase: String) -> Task<crate::Message> {
        // If the text was cleared, clear the search results too.
        if phrase.is_empty() {
            self.search_clear();
            return Task::none();
        }

        let mut tasks = Vec::new();

        // Create a case-insensitive regular expression for the search function.
        let search_expression = regex::RegexBuilder::new(&phrase)
            .case_insensitive(true)
            .unicode(true)
            .ignore_whitespace(true)
            .size_limit(16 * 1024)
            .build();

        if let Ok(expression) = search_expression {
            // With the new search expression, generate new search results.
            let results: Vec<_> = self.pages.search(&expression).collect();

            // Use the results if results were found.
            if !results.is_empty() {
                self.search_selections = results;

                let mut unload = BTreeSet::new();
                let mut load = BTreeSet::new();

                'outer: for loaded_page in &self.loaded_pages {
                    for (page, _) in &self.search_selections {
                        if loaded_page == page {
                            continue 'outer;
                        }
                    }

                    unload.insert(*loaded_page);
                }

                for (page, _) in &self.search_selections {
                    if !self.loaded_pages.contains(page) {
                        load.insert(*page);
                    }
                }

                for page in load {
                    self.loaded_pages.insert(page);
                    tasks.push(self.pages.on_enter(page));
                }

                for page in unload {
                    self.loaded_pages.remove(&page);
                    self.pages.on_leave(page);
                }
            }
        }

        self.search_input = phrase;

        if tasks.is_empty() {
            Task::none()
        } else {
            cosmic::task::batch(tasks)
                .map(Message::PageMessage)
                .map(Into::into)
        }
    }

    /// Clears the search results so that the search page will not be shown.
    fn search_clear(&mut self) {
        self.search_selections.clear();
        self.search_input.clear();
    }

    /// Displays the search view.
    fn search_view(&self) -> cosmic::Element<'_, Message> {
        let mut sections: Vec<cosmic::Element<Message>> = Vec::new();

        let mut current_page = page::Entity::default();
        for (page, section) in self.search_selections.iter().copied() {
            let section = &self.pages.sections[section];
            let model = &self.pages.page[page];

            if page != current_page {
                current_page = page;
                sections.push(search_header(&self.pages, page));
            }

            if section
                .show_while
                .as_ref()
                .is_none_or(|func| func(model.as_ref()))
            {
                let section = (section.view_fn)(&self.pages, model.as_ref(), section)
                    .map(Message::PageMessage)
                    .apply(container)
                    .padding([0, 0, 0, cosmic::theme::active().cosmic().space_l()]);

                sections.push(section.into());
            }
        }

        // Empty-state banner — shown only when keyword search returns
        // nothing. Pairs with the always-shown "Ask Yu OS" callout so
        // the user has a clear escape hatch.
        if self.search_selections.is_empty() {
            let banner = container(
                crate::widget::text::body(crate::fl!(
                    "ai-search-no-results",
                    query = self.search_input.clone()
                ))
                .width(Length::Fill),
            )
            .padding([
                cosmic::theme::active().cosmic().space_xs(),
                cosmic::theme::active().cosmic().space_l(),
            ]);
            sections.push(banner.into());
        }

        // Always-on natural-language fallback: hand the raw query to
        // the kernel agent, which can use the `settings.search` MCP
        // tool we ship to find the right page even when the literal
        // keyword scan above couldn't.
        if !self.search_input.trim().is_empty() {
            let spacing = cosmic::theme::active().cosmic().spacing;
            let title = crate::widget::text::heading(crate::fl!("ai-search-ask-yu"));
            let query_line =
                crate::widget::text::body(format!("\u{201C}{}\u{201D}", self.search_input)).class(
                    cosmic::theme::Text::Custom(|t| cosmic::iced::widget::text::Style {
                        color: Some(t.cosmic().on_bg_color().into()),
                    }),
                );
            let hint = crate::widget::text::caption(crate::fl!("ai-search-ask-yu-hint"));
            let card_col = cosmic::widget::column::with_children(vec![
                title.into(),
                query_line.into(),
                hint.into(),
            ])
            .spacing(spacing.space_xxs);

            let icon_widget = yuos_symbol(24.0);
            let inner = row::with_children(vec![icon_widget, card_col.into()])
                .spacing(spacing.space_s)
                .align_y(iced::Alignment::Center);
            let card = cosmic::widget::button::custom(inner)
                .width(Length::Fill)
                .padding([spacing.space_xs as u16, spacing.space_m as u16])
                .class(cosmic::style::Button::Suggested)
                .on_press(Message::AskYuSearch);
            let card = container(card)
                .padding([spacing.space_s, cosmic::theme::active().cosmic().space_l()]);
            sections.push(card.into());
        }

        self.page_container(settings::view_column(sections))
            .apply(scrollable)
            .into()
    }

    fn sub_page_list(&self, sub_pages: &[page::Entity]) -> Element<'_, Message> {
        let appearance_summary = self
            .pages
            .page::<appearance::Page>()
            .map(appearance::Page::mode_summary);

        sub_pages
            .iter()
            .copied()
            .fold(crate::widget::yuos_list_column(), |list, entity| {
                let sub_page = &self.pages.info[entity];
                let trailing: Cow<'_, str> = match sub_page.id.as_ref() {
                    "appearance" => appearance_summary
                        .as_ref()
                        .map(|s| Cow::Owned(s.clone()))
                        .unwrap_or(Cow::Borrowed("")),
                    "users" => Cow::Borrowed(self.user_name.as_str()),
                    _ => Cow::Borrowed(""),
                };
                list.add(crate::widget::page_list_item(
                    sub_page.title.as_str(),
                    sub_page.description.as_str(),
                    trailing,
                    &sub_page.icon_name,
                    Message::Page(entity),
                ))
            })
            .into()
    }

    fn system_hero_card(&self) -> Element<'_, Message> {
        let mark = container(yuos_symbol(26.0))
            .width(Length::Fixed(48.0))
            .height(Length::Fixed(48.0))
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .class(crate::theme::device_mark_box());

        let subtitle = if self.kernel_label.is_empty() {
            self.device_label.clone()
        } else {
            format!("{} · {}", self.device_label, self.kernel_label)
        };

        let meta = column::with_capacity(2)
            .push(text::title3("Yu OS").size(16.0))
            .push(
                text::body(subtitle)
                    .size(12.5)
                    .class(crate::theme::secondary_text()),
            )
            .spacing(2);

        container(
            row::with_capacity(2)
                .push(mark)
                .push(meta)
                .spacing(16)
                .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([18, 18])
        .class(crate::theme::section_card())
        .into()
    }

    /// Displays the sub-pages view of a page.
    fn sub_page_view(&self, sub_pages: &[page::Entity]) -> cosmic::Element<'_, Message> {
        let active_id = self.pages.info[self.active_page].id.as_ref();
        let mut blocks: Vec<Element<'_, Message>> = Vec::with_capacity(3);

        if active_id == "desktop" {
            if let Some(appearance_page) = self.pages.page::<appearance::Page>() {
                blocks.push(
                    appearance_page
                        .quick_appearance_card()
                        .map(Message::PageMessage),
                );
            }
            blocks.push(self.sub_page_list(sub_pages));
        } else if active_id == "system" {
            blocks.push(self.system_hero_card());
            blocks.push(self.sub_page_list(sub_pages));
        } else {
            blocks.push(self.sub_page_list(sub_pages));
        }

        scrollable(self.page_container(column::with_children(blocks).spacing(20)))
            .height(Length::Fill)
            .spacing(4.0)
            .scrollbar_width(4.0)
            .scroller_width(4.0)
            .scrollbar_padding(0.0)
            .class(cosmic::style::iced::Scrollable::Minimal)
            .into()
    }

    fn page_container<'a, Message: 'static>(
        &self,
        content: impl Into<cosmic::Element<'a, Message>>,
    ) -> cosmic::Element<'a, Message> {
        let padding: u16 = if self.core.is_condensed() { 16 } else { 36 };

        container(content.into())
            .max_width(680)
            .width(Length::Fill)
            .apply(container)
            .center_x(Length::Fill)
            .padding([8, padding, 48, padding])
            .into()
    }
}

fn shorten_device_name(raw: &str) -> String {
    let mut name = raw.trim().to_string();
    for suffix in [" with Intel", " with AMD", " with Qualcomm", " Edition"] {
        if let Some(idx) = name.find(suffix) {
            name.truncate(idx);
        }
    }
    name = name.replace(" for Business", "");
    name = name.replace(" 7th", " 7");
    name = name.replace(" 6th", " 6");
    name = name.replace(" 5th", " 5");
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn initials_from(name: &str) -> String {
    let initials: String = name
        .chars()
        .filter(|c| c.is_alphanumeric())
        .take(2)
        .collect::<String>()
        .to_uppercase();
    if initials.is_empty() {
        "YU".to_string()
    } else {
        initials
    }
}

fn detect_host_profile() -> (
    String,
    String,
    Option<cosmic::widget::image::Handle>,
    String,
    String,
) {
    let user_name = std::env::var("USER").unwrap_or_else(|_| "User".to_string());
    let user_initials = initials_from(&user_name);

    let face_path = std::env::var_os("YUOS_OWNER_HOME")
        .or_else(|| std::env::var_os("HOME"))
        .map(std::path::PathBuf::from)
        .map(|home| home.join(".face"))
        .filter(|p| p.is_file());
    let user_avatar = face_path.map(cosmic::widget::image::Handle::from_path);

    let device_label = std::fs::read_to_string("/sys/class/dmi/id/product_name")
        .ok()
        .map(|s| shorten_device_name(&s))
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("to be filled by o.e.m."))
        .or_else(|| {
            std::fs::read_to_string("/etc/hostname")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| "Yu OS".to_string());

    let kernel_label = std::fs::read_to_string("/proc/sys/kernel/osrelease")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(|v| format!("Kernel {v}"))
        .unwrap_or_default();

    (user_name, user_initials, user_avatar, device_label, kernel_label)
}

async fn load_accounts_profile() -> Message {
    #[cfg(feature = "page-users")]
    {
        let uid = u64::from(rustix::process::getuid().as_raw());
        if let Ok(conn) = zbus::Connection::system().await
            && let Ok(user) = accounts_zbus::UserProxy::from_uid(&conn, uid).await
        {
            let name = user
                .real_name()
                .await
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let avatar = user
                .icon_file()
                .await
                .ok()
                .map(std::path::PathBuf::from)
                .filter(|p| p.is_file());
            return Message::UserProfileLoaded { name, avatar };
        }
    }
    Message::UserProfileLoaded {
        name: None,
        avatar: None,
    }
}

fn yuos_symbol<'a>(size: f32) -> Element<'a, Message> {
    cosmic::widget::svg(cosmic::widget::svg::Handle::from_memory(
        if cosmic::theme::is_dark() {
            include_bytes!("../res/yuos-symbol-dark.svg").as_slice()
        } else {
            include_bytes!("../res/yuos-symbol.svg").as_slice()
        },
    ))
    .width(Length::Fixed(size))
    .height(Length::Fixed(size))
    .into()
}

fn sidebar_icon_svg(id: &str) -> Option<&'static [u8]> {
    Some(match id {
        "network-and-wireless" => include_bytes!("../res/sidebar-icons/wifi.svg").as_slice(),
        "bluetooth" => include_bytes!("../res/sidebar-icons/bluetooth.svg").as_slice(),
        "accessibility" => include_bytes!("../res/sidebar-icons/accessibility.svg").as_slice(),
        "desktop" => include_bytes!("../res/sidebar-icons/app-window.svg").as_slice(),
        "display" => include_bytes!("../res/sidebar-icons/monitor.svg").as_slice(),
        "sound" => include_bytes!("../res/sidebar-icons/volume-2.svg").as_slice(),
        "power" => include_bytes!("../res/sidebar-icons/battery-charging.svg").as_slice(),
        "input-devices" => include_bytes!("../res/sidebar-icons/keyboard.svg").as_slice(),
        "applications" => include_bytes!("../res/sidebar-icons/layout-grid.svg").as_slice(),
        "agent" => include_bytes!("../res/sidebar-icons/sparkles.svg").as_slice(),
        "passwords" => include_bytes!("../res/sidebar-icons/key-round.svg").as_slice(),
        "time" => include_bytes!("../res/sidebar-icons/languages.svg").as_slice(),
        "system" => include_bytes!("../res/sidebar-icons/users.svg").as_slice(),
        _ => return None,
    })
}
