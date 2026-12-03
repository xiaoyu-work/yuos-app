use crate::widget::text;
use cosmic::cosmic_theme::palette::Srgba;
use cosmic::iced::Color;
use cosmic::iced::core::{Alignment, Length};
use cosmic::widget::icon::from_name;
use cosmic::widget::{self, button, column, container, list, row, settings, space};
use cosmic::{Apply, Element};
use std::collections::HashMap;
use yuos_settings_page::Section;

use super::{ContextView, Message, Page};

#[derive(Clone, Copy)]
enum ModeKind {
    Light,
    Dark,
    Auto,
}

fn mini_window_preview<'a>(kind: ModeKind) -> Element<'a, Message> {
    let (stage_bg, win_bg, side_bg, border, line_color) = match kind {
        ModeKind::Light => (
            Color::from_rgb8(0xE2, 0xEA, 0xF7),
            Color::WHITE,
            Color::from_rgb8(0xF1, 0xF2, 0xF4),
            Color::from_rgba(0.0, 0.0, 0.0, 0.08),
            Color::from_rgba(0.50, 0.52, 0.56, 0.25),
        ),
        ModeKind::Dark => (
            Color::from_rgb8(0x13, 0x1A, 0x2B),
            Color::from_rgb8(0x1A, 0x1A, 0x1E),
            Color::from_rgb8(0x14, 0x14, 0x17),
            Color::from_rgba(1.0, 1.0, 1.0, 0.10),
            Color::from_rgba(0.65, 0.67, 0.74, 0.22),
        ),
        ModeKind::Auto => (
            Color::from_rgb8(0xE2, 0xEA, 0xF7),
            Color::from_rgb8(0x1A, 0x1A, 0x1E),
            Color::from_rgb8(0xF1, 0xF2, 0xF4),
            Color::from_rgba(0.5, 0.5, 0.55, 0.20),
            Color::from_rgba(0.65, 0.67, 0.74, 0.26),
        ),
    };

    let pill = container(space().width(Length::Fill).height(Length::Fixed(5.0)))
        .class(crate::theme::accent_bar(3.0));
    let sidebar = container(
        column::with_capacity(1)
            .push(pill)
            .padding([7, 5, 0, 5]),
    )
    .width(Length::FillPortion(3))
    .height(Length::Fill)
    .class(crate::theme::solid_box(side_bg, 0.0));

    let lines = container(
        column::with_capacity(2)
            .push(
                container(space().width(Length::Fill).height(Length::Fixed(4.0)))
                    .class(crate::theme::solid_box(line_color, 2.0)),
            )
            .push(
                container(space().width(Length::FillPortion(6)).height(Length::Fixed(4.0)))
                    .class(crate::theme::solid_box(line_color, 2.0)),
            )
            .spacing(5)
            .padding(8),
    )
    .width(Length::FillPortion(7))
    .height(Length::Fill)
    .class(crate::theme::solid_box(win_bg, 0.0));

    let mini_win = container(row::with_capacity(2).push(sidebar).push(lines))
        .width(Length::Fill)
        .height(Length::Fill)
        .clip(true)
        .class(crate::theme::bordered_box(win_bg, border, 5.0));

    if matches!(kind, ModeKind::Auto) {
        let left_half = container(space().width(Length::Fill).height(Length::Fill))
            .width(Length::FillPortion(1))
            .height(Length::Fill)
            .class(crate::theme::solid_box_radii(
                Color::from_rgb8(0xE2, 0xEA, 0xF7),
                [7.0, 0.0, 0.0, 7.0],
            ));
        let right_half = container(space().width(Length::Fill).height(Length::Fill))
            .width(Length::FillPortion(1))
            .height(Length::Fill)
            .class(crate::theme::solid_box_radii(
                Color::from_rgb8(0x14, 0x1A, 0x28),
                [0.0, 7.0, 7.0, 0.0],
            ));
        let split_bg = row::with_capacity(2)
            .push(left_half)
            .push(right_half)
            .width(Length::Fill)
            .height(Length::Fill);
        let overlay = container(mini_win)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([12, 14, 14, 14]);
        cosmic::iced::widget::stack![split_bg, overlay]
            .width(Length::Fill)
            .height(Length::Fixed(86.0))
            .into()
    } else {
        container(mini_win)
            .width(Length::Fill)
            .height(Length::Fixed(86.0))
            .padding([12, 14, 14, 14])
            .class(crate::theme::solid_box(stage_bg, 7.0))
            .into()
    }
}

fn mode_cards_row<'a>(page: &'a Page) -> Element<'a, Message> {
    let mode = page.theme_manager.mode();
    let is_auto = mode.auto_switch;
    let is_light = !is_auto && !mode.is_dark;
    let is_dark = !is_auto && mode.is_dark;

    let card = |kind: ModeKind, label: String, selected: bool, msg: Message| -> Element<'a, Message> {
        let preview = button::custom(mini_window_preview(kind))
            .padding(2)
            .width(Length::Fill)
            .class(crate::theme::mode_card_button(selected))
            .on_press(msg);
        let title = if selected {
            text::caption_heading(label)
        } else {
            text::caption(label).class(crate::theme::secondary_text())
        };
        column::with_capacity(2)
            .push(preview)
            .push(title)
            .spacing(7)
            .align_x(Alignment::Center)
            .width(Length::FillPortion(1))
            .into()
    };

    row::with_capacity(3)
        .push(card(
            ModeKind::Light,
            fl!("light"),
            is_light,
            Message::ThemePreset { auto: false, dark: false },
        ))
        .push(card(
            ModeKind::Dark,
            fl!("dark"),
            is_dark,
            Message::ThemePreset { auto: false, dark: true },
        ))
        .push(card(
            ModeKind::Auto,
            fl!("auto"),
            is_auto,
            Message::ThemePreset { auto: true, dark: mode.is_dark },
        ))
        .spacing(12)
        .width(Length::Fill)
        .padding([6, 0])
        .into()
}

fn accent_swatches_row<'a>(page: &'a Page) -> Element<'a, Message> {
    let accent = page.theme_manager.accent_palette().as_ref().unwrap();
    let cur_accent = page
        .theme_manager
        .builder()
        .accent
        .map(Srgba::from)
        .unwrap_or_else(|| accent[0]);
    let mut swatches = Vec::with_capacity(accent.len() + 1);

    let matches_color = |a: Srgba, b: Srgba| -> bool {
        (a.red - b.red).abs() < 0.02
            && (a.green - b.green).abs() < 0.02
            && (a.blue - b.blue).abs() < 0.02
    };
    let any_matched = accent.iter().any(|&c| matches_color(cur_accent, c));

    for (idx, &color) in accent.iter().enumerate() {
        let selected = matches_color(cur_accent, color) || (!any_matched && idx == 0);
        swatches.push(color_button(
            Some(Message::PaletteAccent(color.into())),
            color.into(),
            selected,
            20,
            20,
        ));
    }

    if let Some(c) = page.drawer.custom_accent.get_applied_color() {
        swatches.push(color_button(
            Some(Message::DrawerOpen(ContextView::CustomAccent)),
            c,
            cosmic::iced::Color::from(cur_accent) == c,
            20,
            20,
        ));
    } else {
        swatches.push(
            button::custom(
                container(
                    from_name("list-add-symbolic")
                        .symbolic(true)
                        .size(12)
                        .icon()
                        .class(crate::theme::row_icon()),
                )
                .width(Length::Fixed(20.0))
                .height(Length::Fixed(20.0))
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
            )
            .padding(0)
            .class(crate::theme::custom_swatch_button())
            .on_press(Message::DrawerOpen(ContextView::CustomAccent))
            .into(),
        );
    }

    row::with_capacity(2)
        .push(text::body(fl!("accent-color")).width(Length::Fill))
        .push(row::with_children(swatches).spacing(9).align_y(Alignment::Center))
        .align_y(Alignment::Center)
        .padding([4, 0])
        .width(Length::Fill)
        .into()
}

pub(crate) fn quick_section<'a>(page: &'a Page) -> Element<'a, Message> {
    crate::widget::yuos_section_with_capacity(2)
        .title(fl!("appearance"))
        .add(mode_cards_row(page))
        .add(accent_swatches_row(page))
        .into()
}

#[allow(clippy::too_many_lines)]
pub fn section() -> Section<crate::pages::Message> {
    let (descriptions, label_keys) = i18n();

    Section::default()
        .title(fl!("mode-and-colors"))
        .descriptions(descriptions)
        .view::<Page>(move |_binder, page, section| {
            let label_keys = label_keys.clone();
            let descriptions = &section.descriptions;
            let theme_manager = &page.theme_manager;

            let mut section = crate::widget::yuos_section()
                .title(&section.title)
                .add(theme_mode(page, section, &label_keys))
                .add(auto_switch(page, section, &label_keys))
                .add(accent_color_palette(page, section, &label_keys))
                .add(application_background(page, section, &label_keys))
                .add(container_background(page, section, &label_keys))
                .add(interface_text(page, section, &label_keys))
                .add(control_tint(page, section, &label_keys))
                .add(
                    settings::item::builder(&descriptions[label_keys["window_hint_toggle"]])
                        .toggler(
                            theme_manager.custom_window_hint().is_none(),
                            Message::UseDefaultWindowHint,
                        ),
                );
            if theme_manager.custom_window_hint().is_some() {
                section = section.add(
                    settings::item::builder(&descriptions[label_keys["window_hint"]]).control(
                        page.drawer
                            .accent_window_hint
                            .picker_button(
                                |_| Message::DrawerOpen(ContextView::AccentWindowHint),
                                Some(24),
                            )
                            .width(Length::Fixed(48.0))
                            .height(Length::Fixed(24.0)),
                    ),
                );
            }
            section
                .apply(Element::from)
                .map(crate::pages::Message::Appearance)
        })
}

fn container_background<'a>(
    page: &Page,
    section: &'a Section<crate::pages::Message>,
    labels: &HashMap<String, usize>,
) -> list::ListButton<'a, Message> {
    let descriptions = &section.descriptions;
    let go_next_icon = from_name("go-next-symbolic").handle();

    list::button(
        settings::item::builder(&descriptions[labels["container_bg"]])
            .description(&descriptions[labels["container_bg_desc"]])
            .control(
                if page
                    .drawer
                    .container_background
                    .get_applied_color()
                    .is_some()
                {
                    Element::from(
                        page.drawer
                            .container_background
                            .picker_button(
                                |_| Message::DrawerOpen(ContextView::ContainerBackground),
                                Some(24),
                            )
                            .width(Length::Fixed(48.0))
                            .height(Length::Fixed(24.0)),
                    )
                } else {
                    container(
                        button::text(&descriptions[labels["auto"]])
                            .trailing_icon(go_next_icon.clone())
                            .on_press(Message::DrawerOpen(ContextView::ContainerBackground)),
                    )
                    .into()
                },
            ),
    )
    .on_press(Message::DrawerOpen(ContextView::ContainerBackground))
}

fn application_background<'a>(
    page: &Page,
    section: &'a Section<crate::pages::Message>,
    labels: &HashMap<String, usize>,
) -> list::ListButton<'a, Message> {
    let descriptions = &section.descriptions;

    list::button(
        settings::item::builder(&descriptions[labels["app_bg"]]).control(
            page.drawer
                .application_background
                .picker_button(
                    |_| Message::DrawerOpen(ContextView::ApplicationBackground),
                    Some(24),
                )
                .width(Length::Fixed(48.0))
                .height(Length::Fixed(24.0)),
        ),
    )
    .on_press(Message::DrawerOpen(ContextView::ApplicationBackground))
}

fn control_tint<'a>(
    page: &Page,
    section: &'a Section<crate::pages::Message>,
    labels: &HashMap<String, usize>,
) -> list::ListButton<'a, Message> {
    let descriptions = &section.descriptions;

    list::button(
        settings::item::builder(&descriptions[labels["control_tint"]])
            .description(&descriptions[labels["control_tint_desc"]])
            .control(
                page.drawer
                    .control_component
                    .picker_button(
                        |_| Message::DrawerOpen(ContextView::ControlComponent),
                        Some(24),
                    )
                    .width(Length::Fixed(48.0))
                    .height(Length::Fixed(24.0)),
            ),
    )
    .on_press(Message::DrawerOpen(ContextView::ControlComponent))
}

fn interface_text<'a>(
    page: &Page,
    section: &'a Section<crate::pages::Message>,
    labels: &HashMap<String, usize>,
) -> list::ListButton<'a, Message> {
    let descriptions = &section.descriptions;

    list::button(
        settings::item::builder(&descriptions[labels["text_tint"]])
            .description(&descriptions[labels["text_tint_desc"]])
            .control(
                page.drawer
                    .interface_text
                    .picker_button(
                        |_| Message::DrawerOpen(ContextView::InterfaceText),
                        Some(24),
                    )
                    .width(Length::Fixed(48.0))
                    .height(Length::Fixed(24.0)),
            ),
    )
    .on_press(Message::DrawerOpen(ContextView::InterfaceText))
}
fn auto_switch<'a>(
    page: &Page,
    section: &'a Section<crate::pages::Message>,
    labels: &HashMap<String, usize>,
) -> list::ListButton<'a, Message> {
    let descriptions = &section.descriptions;

    settings::item::builder(&descriptions[labels["auto_switch"]])
        .description(
            if !page.day_time && page.theme_manager.mode().is_dark {
                &descriptions[labels["auto_switch_desc/sunrise"]]
            } else if page.day_time && !page.theme_manager.mode().is_dark {
                &descriptions[labels["auto_switch_desc/sunset"]]
            } else if page.day_time && page.theme_manager.mode().is_dark {
                &descriptions[labels["auto_switch_desc/next-sunrise"]]
            } else {
                &descriptions[labels["auto_switch_desc/next-sunset"]]
            }
            .clone(),
        )
        .toggler(page.theme_manager.mode().auto_switch, Message::Autoswitch)
}

fn accent_color_palette<'a>(
    page: &'a Page,
    _section: &'a Section<crate::pages::Message>,
    _labels: &HashMap<String, usize>,
) -> impl Into<Element<'a, Message>> {
    accent_swatches_row(page)
}

fn theme_mode<'a>(
    page: &'a Page,
    _section: &'a Section<crate::pages::Message>,
    _labels: &HashMap<String, usize>,
) -> impl Into<Element<'a, Message>> {
    mode_cards_row(page)
}

pub fn color_button<'a, Message: 'a + Clone>(
    on_press: Option<Message>,
    color: cosmic::iced::Color,
    selected: bool,
    width: u16,
    height: u16,
) -> Element<'a, Message> {
    button::custom(widget::space().width(width).height(height))
        .padding(0)
        .selected(selected)
        .class(crate::theme::color_swatch(color, selected))
        .on_press_maybe(on_press)
        .width(Length::Fixed(f32::from(width)))
        .height(Length::Fixed(f32::from(height)))
        .into()
}

#[inline]
fn i18n() -> (slab::Slab<String>, HashMap<String, usize>) {
    let mut descriptions = slab::Slab::new();
    let keys: HashMap<String, usize> = HashMap::from([
        ("auto".into(), descriptions.insert(fl!("auto"))),
        (
            "auto_switch".into(),
            descriptions.insert(fl!("auto-switch")),
        ),
        (
            "auto_switch_desc/sunrise".into(),
            descriptions.insert(fl!("auto-switch", "sunrise")),
        ),
        (
            "auto_switch_desc/sunset".into(),
            descriptions.insert(fl!("auto-switch", "sunset")),
        ),
        (
            "auto_switch_desc/next-sunrise".into(),
            descriptions.insert(fl!("auto-switch", "next-sunrise")),
        ),
        (
            "auto_switch_desc/next-sunset".into(),
            descriptions.insert(fl!("auto-switch", "next-sunset")),
        ),
        (
            "accent_color".into(),
            descriptions.insert(fl!("accent-color")),
        ),
        ("app_bg".into(), descriptions.insert(fl!("app-background"))),
        (
            "container_bg".into(),
            descriptions.insert(fl!("container-background")),
        ),
        (
            "container_bg_desc".into(),
            descriptions.insert(fl!("container-background", "desc")),
        ),
        ("text_tint".into(), descriptions.insert(fl!("text-tint"))),
        (
            "text_tint_desc".into(),
            descriptions.insert(fl!("text-tint", "desc")),
        ),
        (
            "control_tint".into(),
            descriptions.insert(fl!("control-tint")),
        ),
        (
            "control_tint_desc".into(),
            descriptions.insert(fl!("control-tint", "desc")),
        ),
        (
            "window_hint_toggle".into(),
            descriptions.insert(fl!("window-hint-accent-toggle")),
        ),
        (
            "window_hint".into(),
            descriptions.insert(fl!("window-hint-accent")),
        ),
        ("dark".into(), descriptions.insert(fl!("dark"))),
        ("light".into(), descriptions.insert(fl!("light"))),
    ]);

    (descriptions, keys)
}
