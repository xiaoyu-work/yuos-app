// SPDX-License-Identifier: GPL-3.0-only

use cosmic::app::Core;
use cosmic::iced::Length;
use cosmic::iced::keyboard::Modifiers;
use cosmic::iced::widget::rule;
use cosmic::iced::widget::text::LineHeight;
use cosmic::widget::menu::key_bind::KeyBind;
use cosmic::widget::menu::{self, ItemHeight, ItemWidth, MenuBar};
use cosmic::widget::{self, button, column, container, responsive_menu_bar};
use cosmic::{Element, theme};
use i18n_embed::LanguageLoader;
use mime_guess::Mime;
use std::collections::HashMap;
use std::sync::LazyLock;

use crate::app::{Action, Message};
use crate::config::{Config, ContextActionPreset};
use crate::fl;
use crate::tab::{self, HeadingOptions, Location, LocationMenuAction, SearchLocation, Tab};
use crate::trash::{Trash, TrashExt};

static MENU_ID: LazyLock<cosmic::widget::Id> =
    LazyLock::new(|| cosmic::widget::Id::new("responsive-menu"));

fn context_item<'a>(label: String, on_press: Option<tab::Message>) -> Element<'a, tab::Message> {
    button::custom(
        widget::text(label)
            .size(13)
            .line_height(LineHeight::Absolute(18.0.into())),
    )
    .width(Length::Fill)
    .padding([4, 8])
    .class(crate::glass::menu_item_button())
    .on_press_maybe(on_press)
    .into()
}

fn context_divider<'a>() -> Element<'a, tab::Message> {
    container(rule::horizontal(1).class(crate::glass::divider_rule()))
        .padding([3, 6])
        .into()
}

fn context_panel<'a>(
    children: impl IntoIterator<Item = Element<'a, tab::Message>>,
) -> Element<'a, tab::Message> {
    container(column::with_children(children))
        .padding(5)
        .style(crate::glass::menu)
        .width(Length::Fixed(236.0))
        .into()
}

fn build_tags_menu_section<'a>(
    tab: &Tab,
    selected_paths: &[ std::path::PathBuf],
) -> Vec<Element<'a, tab::Message>> {
    use cosmic::iced::Alignment;
    use crate::yuos_glue::tags::{self, TagPresence};

    let favs = tags::favorite_tags();
    let mut dot_items: Vec<Element<'a, tab::Message>> = Vec::with_capacity(favs.len());
    for tag in &favs {
        let presence = tags::presence_for_paths(selected_paths, &tag.name);
        let mark = match presence {
            TagPresence::All => "✓",
            TagPresence::Some => "–",
            TagPresence::None => "",
        };
        let swatch = button::custom(
            container(widget::text(mark).size(10))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        )
        .width(Length::Fixed(18.0))
        .height(Length::Fixed(18.0))
        .padding(0)
        .class(crate::glass::tag_swatch_button(
            tag.color.rgb(),
            presence != TagPresence::None,
        ))
        .on_press(tab::Message::ContextToggleTag(tag.name.clone()));

        let hover_name = tag.name.clone();
        let hover_wrapped = crate::mouse_area::MouseArea::new(swatch)
            .on_enter(move || tab::Message::ContextHoverTag(Some(hover_name.clone())))
            .on_exit(|| tab::Message::ContextHoverTag(None));
        dot_items.push(hover_wrapped.into());
    }

    let dots_row = container(
        widget::row::with_children(dot_items)
            .align_y(Alignment::Center)
            .spacing(8),
    )
    .padding([5, 8, 3, 8]);

    let expanded = tab.context_submenu == Some(tab::ContextSubmenu::Tags);
    let label = if let Some(hovered) = &tab.context_hovered_tag {
        match tags::presence_for_paths(selected_paths, hovered) {
            TagPresence::All => format!("Remove \"{hovered}\""),
            TagPresence::Some | TagPresence::None => format!("Add \"{hovered}\""),
        }
    } else {
        "Tags…".to_string()
    };
    let chev = if expanded { "▾" } else { "▸" };
    let tags_toggle = button::custom(
        widget::row::with_children([
            widget::text(label)
                .size(13)
                .line_height(LineHeight::Absolute(18.0.into()))
                .width(Length::Fill)
                .into(),
            widget::text(chev).size(12).into(),
        ])
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([4, 8])
    .class(crate::glass::menu_item_button())
    .on_press(tab::Message::ContextToggleSubmenu(tab::ContextSubmenu::Tags));

    let mut out: Vec<Element<'a, tab::Message>> = vec![dots_row.into(), tags_toggle.into()];

    if expanded {
        for tag in tags::all_tags() {
            let presence = tags::presence_for_paths(selected_paths, &tag.name);
            let check = match presence {
                TagPresence::All => "✓",
                TagPresence::Some => "–",
                TagPresence::None => " ",
            };
            let dot = container(widget::space::horizontal().width(Length::Fixed(9.0)))
                .width(Length::Fixed(9.0))
                .height(Length::Fixed(9.0))
                .class(theme::Container::custom(crate::glass::tag_dot_style(
                    tag.color.rgb(),
                    4.5,
                )));
            let row = widget::row::with_children([
                container(widget::text(check).size(12))
                    .width(Length::Fixed(14.0))
                    .into(),
                dot.into(),
                widget::text(tag.name.clone())
                    .size(12.5)
                    .line_height(LineHeight::Absolute(17.0.into()))
                    .width(Length::Fill)
                    .into(),
            ])
            .align_y(Alignment::Center)
            .spacing(6);
            let edit_name = tag.name.clone();
            let toggle_btn = button::custom(row)
                .width(Length::Fill)
                .padding([3, 8, 3, 12])
                .class(crate::glass::menu_item_button())
                .on_press(tab::Message::ContextToggleTag(tag.name));
            let edit_btn = button::custom(
                widget::text("✎")
                    .size(12)
                    .line_height(LineHeight::Absolute(17.0.into())),
            )
            .padding([3, 7])
            .class(crate::glass::menu_item_button())
            .on_press(tab::Message::ContextEditTag(edit_name));
            out.push(
                widget::row::with_children([toggle_btn.into(), edit_btn.into()])
                    .align_y(Alignment::Center)
                    .spacing(2)
                    .into(),
            );
        }
        out.push(
            button::custom(
                widget::text("+ New Tag…")
                    .size(12.5)
                    .line_height(LineHeight::Absolute(17.0.into())),
            )
            .width(Length::Fill)
            .padding([4, 16])
            .class(crate::glass::menu_item_button())
            .on_press(tab::Message::ContextNewTag)
            .into(),
        );
    }

    out
}

fn build_workspaces_menu_section<'a>(
    tab: &Tab,
    selected_paths: &[std::path::PathBuf],
) -> Vec<Element<'a, tab::Message>> {
    use cosmic::iced::Alignment;
    use crate::yuos_glue::workspace::WorkspaceMembership;

    let expanded = tab.context_submenu == Some(tab::ContextSubmenu::Workspaces);
    let matched_count = tab
        .workspaces_cache
        .iter()
        .filter(|ws| ws.membership(selected_paths) != WorkspaceMembership::None)
        .count();
    let header_title = if matched_count > 0 {
        format!("Add to Workspace ({matched_count})")
    } else {
        "Add to Workspace".to_string()
    };
    let chev = if expanded { "▾" } else { "▸" };
    let header = button::custom(
        widget::row::with_children([
            widget::text(header_title)
                .size(13)
                .line_height(LineHeight::Absolute(18.0.into()))
                .width(Length::Fill)
                .into(),
            widget::text(chev).size(12).into(),
        ])
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([4, 8])
    .class(crate::glass::menu_item_button())
    .on_press(tab::Message::ContextToggleSubmenu(
        tab::ContextSubmenu::Workspaces,
    ));

    let mut out: Vec<Element<'a, tab::Message>> = vec![header.into()];
    if expanded {
        for ws in &tab.workspaces_cache {
            let check = match ws.membership(selected_paths) {
                WorkspaceMembership::All => "✓",
                WorkspaceMembership::Some => "–",
                WorkspaceMembership::None => " ",
            };
            let row = widget::row::with_children([
                container(widget::text(check).size(12))
                    .width(Length::Fixed(14.0))
                    .into(),
                widget::text(format!("▣  {}", ws.name))
                    .size(12.5)
                    .line_height(LineHeight::Absolute(17.0.into()))
                    .width(Length::Fill)
                    .into(),
            ])
            .align_y(Alignment::Center)
            .spacing(4);
            out.push(
                button::custom(row)
                    .width(Length::Fill)
                    .padding([3, 12])
                    .class(crate::glass::menu_item_button())
                    .on_press(tab::Message::ContextToggleWorkspace(ws.id.clone()))
                    .into(),
            );
        }
        out.push(
            button::custom(
                widget::text("+ New Workspace…")
                    .size(12.5)
                    .line_height(LineHeight::Absolute(17.0.into())),
            )
            .width(Length::Fill)
            .padding([4, 16])
            .class(crate::glass::menu_item_button())
            .on_press(tab::Message::ContextNewWorkspace)
            .into(),
        );
        out.push(
            button::custom(
                widget::text("↗ Open in Workspace")
                    .size(12.5)
                    .line_height(LineHeight::Absolute(17.0.into())),
            )
            .width(Length::Fill)
            .padding([4, 16])
            .class(crate::glass::menu_item_button())
            .on_press(tab::Message::ContextOpenWorkspace)
            .into(),
        );
    }
    out
}

const fn menu_button_optional(
    label: String,
    action: Action,
    enabled: bool,
) -> menu::Item<Action, String> {
    if enabled {
        menu::Item::Button(label, None, action)
    } else {
        menu::Item::ButtonDisabled(label, None, action)
    }
}

pub fn context_menu<'a>(
    tab: &Tab,
    modifiers: &Modifiers,
    clipboard_paste_available: bool,
    context_actions: &[ContextActionPreset],
) -> Element<'a, tab::Message> {
    let menu_item = |label, action| context_item(label, Some(tab::Message::ContextAction(action)));

    // Allow paste when clipboard has data and we're in a location that supports it
    let can_paste = clipboard_paste_available && tab.location.supports_paste();

    let (sort_name, sort_direction, _) = tab.sort_options();
    let sort_item = |label, variant| {
        menu_item(
            format!(
                "{} {}",
                label,
                match (sort_name == variant, sort_direction) {
                    (true, true) => "\u{2B07}",
                    (true, false) => "\u{2B06}",
                    _ => "",
                }
            ),
            Action::ToggleSort(variant),
        )
    };

    let mut selected_dir = 0;
    let mut selected = 0;
    let mut selected_trash_only = false;
    let mut selected_desktop_entry = None;
    let mut selected_types: Vec<Mime> = vec![];
    let mut selected_mount_point = 0;
    if let Some(items) = tab.items_opt() {
        for item in items {
            if item.selected {
                selected += 1;
                if item.metadata.is_dir() {
                    selected_mount_point += i32::from(item.is_mount_point);
                    selected_dir += 1;
                }
                match &item.location_opt {
                    Some(Location::Trash) | Some(Location::Search(SearchLocation::Trash, ..)) => {
                        selected_trash_only = true
                    }
                    Some(Location::Path(path))
                        if selected == 1
                            && path.extension().and_then(|s| s.to_str()) == Some("desktop") =>
                    {
                        selected_desktop_entry = Some(&**path);
                    }
                    _ => (),
                }
                selected_types.push(item.mime.clone());
            }
        }
    }
    selected_types.sort_unstable();
    selected_types.dedup();
    selected_trash_only = selected_trash_only && selected == 1;
    let context_action_items = |selected: usize, selected_dir: usize| {
        context_actions
            .iter()
            .enumerate()
            .filter(|(_, action)| action.matches_selection(selected, selected_dir))
            .map(|(i, action)| menu_item(action.name.clone(), Action::RunContextAction(i)))
            .collect::<Vec<Element<'a, tab::Message>>>()
    };
    // Parse the desktop entry if it is the only selection
    #[cfg(feature = "desktop")]
    let selected_desktop_entry = selected_desktop_entry.and_then(|path| {
        if selected == 1 {
            let lang_id = crate::localize::LANGUAGE_LOADER.current_language();
            let language = lang_id.language.as_str();
            // Cache?
            cosmic::desktop::load_desktop_file(&[language.into()], path.into())
        } else {
            None
        }
    });

    let mut children: Vec<Element<_>> = Vec::new();
    match (&tab.mode, &tab.location) {
        (
            tab::Mode::App | tab::Mode::Desktop,
            Location::Desktop(..)
            | Location::Path(..)
            | Location::Search(SearchLocation::Path(..), ..)
            | Location::Search(SearchLocation::Recents, ..)
            | Location::Recents
            | Location::Tag(..)
            | Location::Network(_, _, Some(_)),
        ) => {
            if selected_trash_only {
                children.push(menu_item(fl!("open"), Action::Open));
                if !Trash::is_empty() {
                    children.push(menu_item(fl!("empty-trash"), Action::EmptyTrash));
                }
            } else if let Some(entry) = selected_desktop_entry {
                children.push(menu_item(fl!("open"), Action::Open));
                #[cfg(feature = "desktop")]
                {
                    children.extend(
                        entry
                            .desktop_actions
                            .into_iter()
                            .enumerate()
                            .map(|(i, action)| menu_item(action.name, Action::ExecEntryAction(i))),
                    );
                }
                children.push(context_divider());
                children.push(menu_item(fl!("rename"), Action::Rename));
                children.push(menu_item(fl!("cut"), Action::Cut));
                if modifiers.shift() && !modifiers.control() {
                    children.push(menu_item(fl!("copy-path"), Action::CopyPath));
                } else {
                    children.push(menu_item(fl!("copy"), Action::Copy));
                }
                // Should this simply bypass trash and remove the shortcut?
                children.push(menu_item(fl!("move-to-trash"), Action::Delete));
                let action_items = context_action_items(selected, selected_dir);
                if !action_items.is_empty() {
                    children.push(context_divider());
                    children.extend(action_items);
                }
            } else if selected > 0 {
                if selected_dir == 1 && selected == 1 || selected_dir == 0 {
                    children.push(menu_item(fl!("open"), Action::Open));
                }
                if selected == 1 {
                    children.push(menu_item(fl!("menu-open-with"), Action::OpenWith));
                    if selected_dir == 0
                        && selected_types.iter().any(|mime| mime.type_() == "image")
                    {
                        children.push(menu_item(fl!("set-wallpaper"), Action::SetWallpaper));
                    }
                    if selected_dir == 1 {
                        children.push(menu_item(fl!("open-in-terminal"), Action::OpenTerminal));
                    }
                }
                if tab.location.is_recents()
                    || tab.location.is_tag()
                    || matches!(tab.location, Location::Search(..))
                {
                    children.push(menu_item(
                        fl!("open-item-location"),
                        Action::OpenItemLocation,
                    ));
                }
                // All selected items are directories
                if selected == selected_dir && matches!(tab.mode, tab::Mode::App) {
                    children.push(menu_item(fl!("open-in-new-tab"), Action::OpenInNewTab));
                    children.push(menu_item(
                        fl!("open-in-new-window"),
                        Action::OpenInNewWindow,
                    ));
                }
                if !children.is_empty() {
                    children.push(context_divider());
                }
                if selected_mount_point == 0 {
                    children.push(menu_item(fl!("rename"), Action::Rename));
                    children.push(menu_item(fl!("cut"), Action::Cut));
                }
                if modifiers.shift() && !modifiers.control() {
                    children.push(menu_item(fl!("copy-path"), Action::CopyPath));
                } else {
                    children.push(menu_item(fl!("copy"), Action::Copy));
                }
                if selected_mount_point == 0 {
                    children.push(menu_item(fl!("move-to"), Action::MoveTo));
                }
                children.push(menu_item(fl!("copy-to"), Action::CopyTo));

                let can_organize = selected_mount_point == 0
                    && !selected_trash_only
                    && (1..=crate::yuos_glue::workspace::MAX_PATHS).contains(&selected);
                let selected_paths = if can_organize {
                    tab.selected_local_paths()
                } else {
                    Vec::new()
                };
                if can_organize && !selected_paths.is_empty() {
                    children.push(context_divider());
                    children.extend(build_tags_menu_section(tab, &selected_paths));
                }

                children.push(context_divider());
                let supported_archive_types = crate::archive::SUPPORTED_ARCHIVE_TYPES;
                selected_types.retain(|t| supported_archive_types.iter().copied().all(|m| *t != m));
                if selected_types.is_empty() {
                    children.push(menu_item(fl!("extract-here"), Action::ExtractHere));
                    children.push(menu_item(fl!("extract-to"), Action::ExtractTo));
                }
                children.push(menu_item(fl!("compress"), Action::Compress));
                children.push(menu_item(fl!("show-details"), Action::Preview));
                if matches!(tab.mode, tab::Mode::App) {
                    children.push(menu_item(fl!("add-to-sidebar"), Action::AddToSidebar));
                }

                let action_items = context_action_items(selected, selected_dir);
                let show_ai = selected == 1 && selected_dir == 0;
                let show_ws = can_organize && !selected_paths.is_empty();
                if show_ws || show_ai || !action_items.is_empty() {
                    children.push(context_divider());
                    if show_ws {
                        children.extend(build_workspaces_menu_section(tab, &selected_paths));
                    }
                    if show_ai {
                        children.extend([
                            menu_item(fl!("ai-summarize"), Action::AiSummarize),
                            menu_item(fl!("ai-explain"), Action::AiExplain),
                            menu_item(fl!("ai-rewrite"), Action::AiRewrite),
                            menu_item(fl!("ai-find-similar"), Action::AiFindSimilar),
                        ]);
                    }
                    children.extend(action_items);
                }

                if tab.location.is_recents() || selected_mount_point == 0 || selected == 1 {
                    children.push(context_divider());
                }
                if tab.location.is_recents() {
                    children.push(menu_item(
                        fl!("remove-from-recents"),
                        Action::RemoveFromRecents,
                    ));
                }
                if selected_mount_point == 0 {
                    if modifiers.shift() && !modifiers.control() {
                        children.push(menu_item(
                            fl!("delete-permanently"),
                            Action::PermanentlyDelete,
                        ));
                    } else {
                        children.push(menu_item(fl!("move-to-trash"), Action::Delete));
                    }
                } else if selected == 1 {
                    children.push(menu_item(fl!("eject"), Action::Eject));
                }
            } else {
                //TODO: have things like properties but they apply to the folder?
                if tab.location != Location::Recents && !tab.location.is_tag() {
                    children.push(menu_item(fl!("new-folder"), Action::NewFolder));
                    children.push(menu_item(fl!("new-file"), Action::NewFile));
                    children.push(menu_item(fl!("open-in-terminal"), Action::OpenTerminal));
                    children.push(context_divider());
                }

                if tab.mode.multiple() {
                    children.push(menu_item(fl!("select-all"), Action::SelectAll));
                }
                children.push(context_item(
                    fl!("paste"),
                    can_paste.then_some(tab::Message::ContextAction(Action::Paste)),
                ));

                //TODO: only show if yuos-settings is found?
                if matches!(tab.mode, tab::Mode::Desktop) {
                    children.push(context_divider());
                    children.push(menu_item(
                        fl!("change-wallpaper"),
                        Action::YuOsSettingsWallpaper,
                    ));
                    children.push(menu_item(
                        fl!("desktop-appearance"),
                        Action::YuOsSettingsDesktop,
                    ));
                    children.push(menu_item(
                        fl!("display-settings"),
                        Action::YuOsSettingsDisplays,
                    ));
                }

                children.push(context_divider());
                // TODO: Nested menu
                children.push(sort_item(fl!("sort-by-name"), HeadingOptions::Name));
                children.push(sort_item(fl!("sort-by-modified"), HeadingOptions::Modified));
                children.push(sort_item(fl!("sort-by-size"), HeadingOptions::Size));
                if matches!(tab.location, Location::Desktop(..)) {
                    children.push(context_item(
                        format!(
                            "{}{}",
                            fl!("auto-arrange-icons"),
                            if tab.desktop_auto_arrange() { " \u{2713}" } else { "" }
                        ),
                        Some(tab::Message::ToggleDesktopAutoArrange),
                    ));
                    children.push(context_divider());
                    children.push(menu_item(
                        fl!("desktop-view-options"),
                        Action::DesktopViewOptions,
                    ));
                }
            }
        }
        (
            tab::Mode::Dialog(dialog_kind),
            Location::Desktop(..)
            | Location::Path(..)
            | Location::Search(SearchLocation::Path(..), ..)
            | Location::Search(SearchLocation::Recents, ..)
            | Location::Recents
            | Location::Tag(..)
            | Location::Network(_, _, Some(_)),
        ) => {
            if selected > 0 {
                if selected_dir == 1 && selected == 1 || selected_dir == 0 {
                    children.push(menu_item(fl!("open"), Action::Open));
                }
                if matches!(tab.location, Location::Search(..)) || tab.location.is_recents() {
                    children.push(menu_item(
                        fl!("open-item-location"),
                        Action::OpenItemLocation,
                    ));
                }
                if !children.is_empty() {
                    children.push(context_divider());
                }
                children.push(menu_item(fl!("show-details"), Action::Preview));
            } else {
                if dialog_kind.save() {
                    children.push(menu_item(fl!("new-folder"), Action::NewFolder));
                }
                if tab.mode.multiple() {
                    children.push(menu_item(fl!("select-all"), Action::SelectAll));
                }
                if !children.is_empty() {
                    children.push(context_divider());
                }
                children.push(sort_item(fl!("sort-by-name"), HeadingOptions::Name));
                children.push(sort_item(fl!("sort-by-modified"), HeadingOptions::Modified));
                children.push(sort_item(fl!("sort-by-size"), HeadingOptions::Size));
            }
        }
        (_, Location::Network(..)) => {
            if selected > 0 {
                if selected_dir == 1 && selected == 1 || selected_dir == 0 {
                    children.push(menu_item(fl!("open"), Action::Open));
                }
            } else {
                if tab.mode.multiple() {
                    children.push(menu_item(fl!("select-all"), Action::SelectAll));
                }
                if !children.is_empty() {
                    children.push(context_divider());
                }
                children.push(sort_item(fl!("sort-by-name"), HeadingOptions::Name));
                children.push(sort_item(fl!("sort-by-modified"), HeadingOptions::Modified));
                children.push(sort_item(fl!("sort-by-size"), HeadingOptions::Size));
            }
        }
        (_, Location::Trash | Location::Search(SearchLocation::Trash, ..)) => {
            if tab.mode.multiple() {
                children.push(menu_item(fl!("select-all"), Action::SelectAll));
            }
            if !children.is_empty() {
                children.push(context_divider());
            }
            if selected > 0 {
                children.push(menu_item(fl!("show-details"), Action::Preview));
                children.push(context_divider());
                children.push(menu_item(
                    fl!("restore-from-trash"),
                    Action::RestoreFromTrash,
                ));
                children.push(menu_item(fl!("delete-permanently"), Action::Delete));
            } else {
                // TODO: Nested menu
                children.push(sort_item(fl!("sort-by-name"), HeadingOptions::Name));
                children.push(sort_item(fl!("sort-by-trashed"), HeadingOptions::TrashedOn));
                children.push(sort_item(fl!("sort-by-size"), HeadingOptions::Size));
            }
        }
    }

    context_panel(children)
}

pub fn dialog_menu(
    tab: &Tab,
    key_binds: &HashMap<KeyBind, Action>,
    show_details: bool,
) -> Element<'static, Message> {
    let (sort_name, sort_direction, _) = tab.sort_options();
    let sort_item = |label, sort, dir| {
        menu::Item::CheckBox(
            label,
            None,
            sort_name == sort && sort_direction == dir,
            Action::SetSort(sort, dir),
        )
    };
    let in_trash = tab.location.is_trash();

    let mut selected_gallery = 0;
    if let Some(items) = tab.items_opt() {
        for item in items {
            if item.selected && item.can_gallery() {
                selected_gallery += 1;
            }
        }
    }

    MenuBar::new(vec![
        menu::Tree::with_children(
            Element::from(
                widget::button::icon(widget::icon::from_name(match tab.config.view {
                    tab::View::Grid => "view-grid-symbolic",
                    tab::View::List => "view-list-symbolic",
                }))
                // This prevents the button from being shown as insensitive
                .on_press(Message::None)
                .padding(8),
            ),
            menu::items(
                key_binds,
                vec![
                    menu::Item::CheckBox(
                        fl!("grid-view"),
                        None,
                        matches!(tab.config.view, tab::View::Grid),
                        Action::TabViewGrid,
                    ),
                    menu::Item::CheckBox(
                        fl!("list-view"),
                        None,
                        matches!(tab.config.view, tab::View::List),
                        Action::TabViewList,
                    ),
                ],
            ),
        ),
        menu::Tree::with_children(
            Element::from(
                widget::button::icon(widget::icon::from_name(if sort_direction {
                    "view-sort-ascending-symbolic"
                } else {
                    "view-sort-descending-symbolic"
                }))
                // This prevents the button from being shown as insensitive
                .on_press(Message::None)
                .padding(8),
            ),
            menu::items(
                key_binds,
                vec![
                    sort_item(fl!("sort-a-z"), tab::HeadingOptions::Name, true),
                    sort_item(fl!("sort-z-a"), tab::HeadingOptions::Name, false),
                    sort_item(
                        fl!("sort-newest-first"),
                        if in_trash {
                            tab::HeadingOptions::TrashedOn
                        } else {
                            tab::HeadingOptions::Modified
                        },
                        false,
                    ),
                    sort_item(
                        fl!("sort-oldest-first"),
                        if in_trash {
                            tab::HeadingOptions::TrashedOn
                        } else {
                            tab::HeadingOptions::Modified
                        },
                        true,
                    ),
                    sort_item(
                        fl!("sort-smallest-to-largest"),
                        tab::HeadingOptions::Size,
                        true,
                    ),
                    sort_item(
                        fl!("sort-largest-to-smallest"),
                        tab::HeadingOptions::Size,
                        false,
                    ),
                    //TODO: sort by type
                ],
            ),
        ),
        menu::Tree::with_children(
            Element::from(
                widget::button::icon(widget::icon::from_name("view-more-symbolic"))
                    // This prevents the button from being shown as insensitive
                    .on_press(Message::None)
                    .padding(8),
            ),
            menu::items(
                key_binds,
                vec![
                    menu::Item::Button(fl!("zoom-in"), None, Action::ZoomIn),
                    menu::Item::Button(fl!("default-size"), None, Action::ZoomDefault),
                    menu::Item::Button(fl!("zoom-out"), None, Action::ZoomOut),
                    menu::Item::Divider,
                    menu::Item::CheckBox(
                        fl!("show-hidden-files"),
                        None,
                        tab.config.show_hidden,
                        Action::ToggleShowHidden,
                    ),
                    menu::Item::CheckBox(
                        fl!("list-directories-first"),
                        None,
                        tab.config.folders_first,
                        Action::ToggleFoldersFirst,
                    ),
                    menu::Item::CheckBox(fl!("show-details"), None, show_details, Action::Preview),
                    menu::Item::Divider,
                    menu_button_optional(
                        fl!("gallery-preview"),
                        Action::Gallery,
                        selected_gallery > 0,
                    ),
                ],
            ),
        ),
    ])
    .item_height(ItemHeight::Dynamic(40))
    .item_width(ItemWidth::Uniform(360))
    .spacing(theme::spacing().space_xxxs.into())
    .into()
}

pub fn menu_bar<'a>(
    core: &Core,
    tab_opt: Option<&Tab>,
    config: &Config,
    modifiers: &Modifiers,
    key_binds: &HashMap<KeyBind, Action>,
    clipboard_paste_available: bool,
) -> Element<'a, Message> {
    let sort_options = tab_opt.map(Tab::sort_options);
    let sort_item = |label, sort, dir| {
        menu::Item::CheckBox(
            label,
            None,
            sort_options.is_some_and(|(sort_name, sort_direction, _)| {
                sort_name == sort && sort_direction == dir
            }),
            Action::SetSort(sort, dir),
        )
    };
    let in_trash = tab_opt.is_some_and(|tab| tab.location.is_trash());

    let mut selected_dir = 0;
    let mut selected = 0;
    let mut selected_gallery = 0;
    if let Some(items) = tab_opt.and_then(|tab| tab.items_opt()) {
        for item in items {
            if item.selected {
                selected += 1;
                if item.metadata.is_dir() {
                    selected_dir += 1;
                }
                if item.can_gallery() {
                    selected_gallery += 1;
                }
            }
        }
    }

    // Allow paste when clipboard has data and we're in a location that supports it
    let can_paste =
        clipboard_paste_available && tab_opt.is_some_and(|tab| tab.location.supports_paste());

    let (delete_item, delete_item_action) = if in_trash || modifiers.shift() {
        (fl!("delete-permanently"), Action::Delete)
    } else {
        (fl!("move-to-trash"), Action::Delete)
    };

    responsive_menu_bar()
        .item_height(ItemHeight::Dynamic(40))
        .item_width(ItemWidth::Uniform(360))
        .spacing(theme::spacing().space_xxxs.into())
        .into_element(
            core,
            key_binds,
            MENU_ID.clone(),
            Message::Surface,
            vec![
                (
                    fl!("file"),
                    vec![
                        menu::Item::Button(fl!("new-tab"), None, Action::TabNew),
                        menu::Item::Button(fl!("new-window"), None, Action::WindowNew),
                        menu::Item::Button(fl!("new-folder"), None, Action::NewFolder),
                        menu::Item::Button(fl!("new-file"), None, Action::NewFile),
                        menu_button_optional(
                            fl!("open"),
                            Action::Open,
                            (selected > 0 && selected_dir == 0)
                                || (selected_dir == 1 && selected == 1),
                        ),
                        menu_button_optional(
                            fl!("menu-open-with"),
                            Action::OpenWith,
                            selected == 1,
                        ),
                        menu::Item::Divider,
                        menu_button_optional(fl!("rename"), Action::Rename, selected > 0),
                        menu::Item::Divider,
                        menu::Item::Button(fl!("reload-folder"), None, Action::Reload),
                        menu::Item::Divider,
                        menu_button_optional(
                            fl!("add-to-sidebar"),
                            Action::AddToSidebar,
                            selected > 0,
                        ),
                        menu::Item::Divider,
                        menu_button_optional(
                            fl!("restore-from-trash"),
                            Action::RestoreFromTrash,
                            selected > 0 && in_trash,
                        ),
                        menu_button_optional(delete_item, delete_item_action, selected > 0),
                        menu::Item::Divider,
                        menu::Item::Button(fl!("close-tab"), None, Action::TabClose),
                        menu::Item::Button(fl!("quit"), None, Action::Quit),
                    ],
                ),
                (
                    (fl!("edit")),
                    vec![
                        menu_button_optional(fl!("cut"), Action::Cut, selected > 0),
                        menu_button_optional(fl!("copy"), Action::Copy, selected > 0),
                        menu_button_optional(fl!("move-to"), Action::MoveTo, selected > 0),
                        menu_button_optional(fl!("copy-to"), Action::CopyTo, selected > 0),
                        menu_button_optional(fl!("paste"), Action::Paste, can_paste),
                        menu::Item::Button(fl!("select-all"), None, Action::SelectAll),
                        menu::Item::Divider,
                        menu::Item::Button(fl!("history"), None, Action::EditHistory),
                    ],
                ),
                (
                    (fl!("view")),
                    vec![
                        menu::Item::Button(fl!("zoom-in"), None, Action::ZoomIn),
                        menu::Item::Button(fl!("default-size"), None, Action::ZoomDefault),
                        menu::Item::Button(fl!("zoom-out"), None, Action::ZoomOut),
                        menu::Item::Divider,
                        menu::Item::CheckBox(
                            fl!("grid-view"),
                            None,
                            tab_opt.is_some_and(|tab| matches!(tab.config.view, tab::View::Grid)),
                            Action::TabViewGrid,
                        ),
                        menu::Item::CheckBox(
                            fl!("list-view"),
                            None,
                            tab_opt.is_some_and(|tab| matches!(tab.config.view, tab::View::List)),
                            Action::TabViewList,
                        ),
                        menu::Item::Divider,
                        menu::Item::CheckBox(
                            fl!("show-hidden-files"),
                            None,
                            tab_opt.is_some_and(|tab| tab.config.show_hidden),
                            Action::ToggleShowHidden,
                        ),
                        menu::Item::CheckBox(
                            fl!("list-directories-first"),
                            None,
                            tab_opt.is_some_and(|tab| tab.config.folders_first),
                            Action::ToggleFoldersFirst,
                        ),
                        menu::Item::CheckBox(
                            fl!("show-path-bar"),
                            None,
                            config.show_path_bar,
                            Action::ToggleShowPathBar,
                        ),
                        menu::Item::CheckBox(
                            fl!("show-status-bar"),
                            None,
                            config.show_status_bar,
                            Action::ToggleShowStatusBar,
                        ),
                        menu::Item::CheckBox(
                            fl!("show-details"),
                            None,
                            config.show_details,
                            Action::Preview,
                        ),
                        menu::Item::Divider,
                        menu_button_optional(
                            fl!("gallery-preview"),
                            Action::Gallery,
                            selected_gallery > 0,
                        ),
                        menu::Item::Divider,
                        menu::Item::Button(fl!("ai-assist-title"), None, Action::AiAssist),
                        menu::Item::Divider,
                        menu::Item::Button(fl!("menu-settings"), None, Action::Settings),
                        menu::Item::Divider,
                        menu::Item::Button(fl!("menu-about"), None, Action::About),
                    ],
                ),
                (
                    (fl!("sort")),
                    vec![
                        sort_item(fl!("sort-a-z"), tab::HeadingOptions::Name, true),
                        sort_item(fl!("sort-z-a"), tab::HeadingOptions::Name, false),
                        sort_item(
                            fl!("sort-newest-first"),
                            if in_trash {
                                tab::HeadingOptions::TrashedOn
                            } else {
                                tab::HeadingOptions::Modified
                            },
                            false,
                        ),
                        sort_item(
                            fl!("sort-oldest-first"),
                            if in_trash {
                                tab::HeadingOptions::TrashedOn
                            } else {
                                tab::HeadingOptions::Modified
                            },
                            true,
                        ),
                        sort_item(
                            fl!("sort-smallest-to-largest"),
                            tab::HeadingOptions::Size,
                            true,
                        ),
                        sort_item(
                            fl!("sort-largest-to-smallest"),
                            tab::HeadingOptions::Size,
                            false,
                        ),
                        //TODO: sort by type
                    ],
                ),
            ],
        )
}

pub fn location_context_menu<'a>(ancestor_index: usize) -> Element<'a, tab::Message> {
    //TODO: only add some of these when in App mode
    let item = |label, action| context_item(label, Some(tab::Message::LocationMenuAction(action)));
    context_panel([
        item(
            fl!("open-in-new-tab"),
            LocationMenuAction::OpenInNewTab(ancestor_index),
        ),
        item(
            fl!("open-in-new-window"),
            LocationMenuAction::OpenInNewWindow(ancestor_index),
        ),
        context_divider(),
        item(
            fl!("show-details"),
            LocationMenuAction::Preview(ancestor_index),
        ),
        item(
            fl!("add-to-sidebar"),
            LocationMenuAction::AddToSidebar(ancestor_index),
        ),
    ])
}
