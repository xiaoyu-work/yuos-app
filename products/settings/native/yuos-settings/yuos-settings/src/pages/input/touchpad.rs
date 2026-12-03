// Copyright 2023 System76 <info@system76.com>
// SPDX-License-Identifier: GPL-3.0-only

use cosmic::iced::{Alignment, Length};
use crate::widget::text;
use cosmic::widget::{self, row, settings};
use cosmic::{Apply, Element};
use cosmic_comp_config::input::{AccelProfile, ClickMethod, ScrollMethod};
use yuos_settings_page::Section;
use yuos_settings_page::{self as page, section};
use slotmap::SlotMap;

use super::Message;

#[derive(Default)]
pub struct Page;

impl page::Page<crate::pages::Message> for Page {
    fn content(
        &self,
        sections: &mut SlotMap<section::Entity, Section<crate::pages::Message>>,
    ) -> Option<page::Content> {
        Some(vec![
            sections.insert(point_and_click()),
            sections.insert(scrolling()),
            sections.insert(gestures()),
        ])
    }

    fn info(&self) -> page::Info {
        page::Info::new("touchpad", "input-touchpad-symbolic")
            .title(fl!("touchpad"))
            .description(fl!("xdg-entry-touchpad-comment"))
    }
}

impl page::AutoBind<crate::pages::Message> for Page {}

fn point_and_click() -> Section<crate::pages::Message> {
    crate::slab!(descriptions {
        touchpad_speed = fl!("touchpad", "speed");
        click_finger = fl!("click-behavior", "click-finger");
        button_areas = fl!("click-behavior", "button-areas");
        tap_to_click = fl!("tap-to-click");
        tap_and_drag = fl!("tap-and-drag");
        drag_lock = fl!("drag-lock");
        three_finger_drag = fl!("three-finger-drag");
        acceleration = fl!("touchpad", "acceleration");
        disable_while_typing = fl!("disable-while-typing");
        primary_button = fl!("primary-button");
    });

    Section::default()
        .title(fl!("point-and-click"))
        .descriptions(descriptions)
        .view::<Page>(move |binder, _page, section| {
            let descriptions = &section.descriptions;
            let input = binder.page::<super::Page>().expect("input page not found");
            let click_method = input
                .input_touchpad
                .click_method
                .or(Some(ClickMethod::Clickfinger));
            let tap_enabled = input
                .input_touchpad
                .tap_config
                .as_ref()
                .map_or(true, |x| x.enabled);
            let tap_drag = input
                .input_touchpad
                .tap_config
                .as_ref()
                .map_or(true, |x| x.drag);
            let drag_lock_enabled = input
                .input_touchpad
                .tap_config
                .as_ref()
                .is_some_and(|x| x.drag_lock);

            crate::widget::yuos_section()
                .title(&section.title)
                .add(
                    settings::item::builder(&descriptions[touchpad_speed]).flex_control({
                        let value = (input
                            .input_touchpad
                            .acceleration
                            .as_ref()
                            .map_or(0.0, |x| x.speed)
                            + 0.81)
                            * 70.71;

                        let slider = widget::slider(1.0..=100.0, value, |value| {
                            Message::SetMouseSpeed((value / 70.71) - 0.81, true)
                        })
                        .width(Length::Fill)
                        .breakpoints(&[50.0])
                        .apply(widget::container)
                        .max_width(250);

                        row::with_capacity(2)
                            .align_y(Alignment::Center)
                            .spacing(8)
                            .push(
                                text::body(format!("{:.0}", value.round()))
                                    .width(Length::Fixed(22.0))
                                    .align_x(Alignment::Center),
                            )
                            .push(slider)
                    }),
                )
                .add(settings::item::builder(&descriptions[click_finger]).radio(
                    ClickMethod::Clickfinger,
                    click_method,
                    |option| Message::SetSecondaryClickBehavior(Some(option), true),
                ))
                .add(settings::item::builder(&descriptions[button_areas]).radio(
                    ClickMethod::ButtonAreas,
                    click_method,
                    |option| Message::SetSecondaryClickBehavior(Some(option), true),
                ))
                .add(
                    settings::item::builder(&descriptions[tap_to_click])
                        .toggler(tap_enabled, Message::TapToClick),
                )
                .add(
                    settings::item::builder(&descriptions[tap_and_drag])
                        .toggler(tap_drag, Message::TapAndDrag),
                )
                .add(
                    settings::item::builder(&descriptions[drag_lock])
                        .toggler(drag_lock_enabled, Message::DragLock),
                )
                .add(
                    settings::item::builder(&descriptions[three_finger_drag])
                        .toggler(input.touchpad_gestures.drag_3fg, Message::ThreeFingerDrag),
                )
                .add(
                    settings::item::builder(&descriptions[acceleration]).toggler(
                        input
                            .input_touchpad
                            .acceleration
                            .as_ref()
                            .is_none_or(|x| x.profile == Some(AccelProfile::Adaptive)),
                        |x| Message::SetAcceleration(x, true),
                    ),
                )
                .add(
                    settings::item::builder(&descriptions[disable_while_typing]).toggler(
                        input.input_touchpad.disable_while_typing.unwrap_or(true),
                        |enabled| Message::DisableWhileTyping(enabled, true),
                    ),
                )
                .add(
                    settings::item::builder(&descriptions[primary_button]).flex_control(
                        cosmic::widget::segmented_control::horizontal(
                            &input.touchpad_primary_button,
                        )
                        .minimum_button_width(0)
                        .on_activate(|x| Message::PrimaryButtonSelected(x, true)),
                    ),
                )
                .apply(Element::from)
                .map(crate::pages::Message::Input)
        })
}

fn scrolling() -> Section<crate::pages::Message> {
    crate::slab!(descriptions {
        natural = fl!("scrolling", "natural");
        two_finger = fl!("scrolling", "two-finger");
        edge = fl!("scrolling", "edge");
        scroll_speed = fl!("scrolling", "speed");
    });

    Section::default()
        .title(fl!("scrolling"))
        .descriptions(descriptions)
        .view::<Page>(move |binder, _page, section| {
            let descriptions = &section.descriptions;
            let page = binder
                .page::<super::Page>()
                .expect("input devices page not found");
            let scroll_method = page
                .input_touchpad
                .scroll_config
                .as_ref()
                .and_then(|x| x.method)
                .or(Some(ScrollMethod::TwoFinger));

            crate::widget::yuos_section()
                .title(&section.title)
                .add(
                    settings::item::builder(&descriptions[natural]).toggler(
                        page.input_touchpad
                            .scroll_config
                            .as_ref()
                            .and_then(|conf| conf.natural_scroll)
                            .unwrap_or(true),
                        |enabled| Message::SetNaturalScroll(enabled, true),
                    ),
                )
                .add(settings::item::builder(&descriptions[two_finger]).radio(
                    ScrollMethod::TwoFinger,
                    scroll_method,
                    |option| Message::SetScrollMethod(Some(option), true),
                ))
                .add(settings::item::builder(&descriptions[edge]).radio(
                    ScrollMethod::Edge,
                    scroll_method,
                    |option| Message::SetScrollMethod(Some(option), true),
                ))
                .add(settings::item(&descriptions[scroll_speed], {
                    let value = page
                        .input_touchpad
                        .scroll_config
                        .as_ref()
                        .and_then(|x| x.scroll_factor)
                        .unwrap_or(1.)
                        .log(2.)
                        * 10.0
                        + 50.0;

                    let slider = widget::slider(1.0..=100.0, value, |value| {
                        Message::SetScrollFactor(2f64.powf((value - 50.0) / 10.0), true)
                    })
                    .width(Length::Fill)
                    .breakpoints(&[50.0])
                    .apply(widget::container)
                    .max_width(250);

                    row::with_capacity(2)
                        .align_y(Alignment::Center)
                        .spacing(8)
                        .push(
                            text::body(format!("{:.0}", value.round()))
                                .width(Length::Fixed(22.0))
                                .align_x(Alignment::Center),
                        )
                        .push(slider)
                }))
                .apply(Element::from)
                .map(crate::pages::Message::Input)
        })
}

fn gestures() -> Section<crate::pages::Message> {
    crate::slab!(descriptions {
        switch_spaces = fl!("gesture-switch-spaces");
        mission_control = fl!("gesture-mission-control");
        launcher_pinch = fl!("gesture-launcher-pinch");
    });

    Section::default()
        .title(fl!("gestures"))
        .descriptions(descriptions)
        .view::<Page>(move |binder, _page, section| {
            let descriptions = &section.descriptions;
            let input = binder.page::<super::Page>().expect("input page not found");

            crate::widget::yuos_section()
                .title(&section.title)
                .add(
                    settings::item::builder(&descriptions[switch_spaces]).flex_control(
                        cosmic::widget::segmented_control::horizontal(&input.switch_spaces_model)
                            .minimum_button_width(0)
                            .on_activate(Message::SwitchSpacesSelected),
                    ),
                )
                .add(
                    settings::item::builder(&descriptions[mission_control]).flex_control(
                        cosmic::widget::segmented_control::horizontal(&input.mission_control_model)
                            .minimum_button_width(0)
                            .on_activate(Message::MissionControlSelected),
                    ),
                )
                .add(
                    settings::item::builder(&descriptions[launcher_pinch])
                        .toggler(input.touchpad_gestures.launcher_pinch, Message::LauncherPinch),
                )
                .apply(Element::from)
                .map(crate::pages::Message::Input)
        })
}
