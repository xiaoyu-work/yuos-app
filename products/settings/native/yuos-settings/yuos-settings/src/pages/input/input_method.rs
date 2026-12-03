// SPDX-License-Identifier: GPL-3.0-only

use crate::app;
use crate::widget::text;
use cosmic::iced::{Alignment, Color, Length};
use cosmic::widget::{self, button, column, container, row, settings};
use cosmic::{Apply, Element, Task};
use slotmap::SlotMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use yuos_settings_page::{self as page, Section, section};

static RIME_DEPLOY_GEN: AtomicU64 = AtomicU64::new(0);
static RIME_DEPLOY_LOCK: Mutex<()> = Mutex::new(());

const THEME_LIGHT_ID: &str = "yuos-custom-light";
const THEME_DARK_ID: &str = "yuos-custom-dark";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppearanceMode {
    Auto,
    Light,
    Dark,
}

impl AppearanceMode {
    fn to_index(self) -> u16 {
        match self {
            Self::Auto => 0,
            Self::Light => 1,
            Self::Dark => 2,
        }
    }

    fn from_index(idx: u16) -> Self {
        match idx {
            1 => Self::Light,
            2 => Self::Dark,
            _ => Self::Auto,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShareState {
    All,
    Program,
    No,
}

impl ShareState {
    fn to_index(self) -> u16 {
        match self {
            Self::All => 0,
            Self::Program => 1,
            Self::No => 2,
        }
    }

    fn from_index(idx: u16) -> Self {
        match idx {
            1 => Self::Program,
            2 => Self::No,
            _ => Self::All,
        }
    }

    fn as_fcitx(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Program => "Program",
            Self::No => "No",
        }
    }

    fn from_fcitx(raw: &str) -> Self {
        match raw.trim() {
            "Program" => Self::Program,
            "No" => Self::No,
            _ => Self::All,
        }
    }
}

#[derive(Clone, Copy)]
struct SurfaceTone {
    light_bg: &'static str,
    light_border: &'static str,
    light_text: &'static str,
    dark_bg: &'static str,
    dark_border: &'static str,
    dark_text: &'static str,
    swatch_light: (u8, u8, u8),
    swatch_dark: (u8, u8, u8),
}

const SURFACE_TONES: &[SurfaceTone] = &[
    SurfaceTone {
        light_bg: "#f9f9f9",
        light_border: "#c8cbd0",
        light_text: "#181b20",
        dark_bg: "#181a20",
        dark_border: "#3a3f4b",
        dark_text: "#f2f4f8",
        swatch_light: (0xf4, 0xf5, 0xf7),
        swatch_dark: (0x18, 0x1a, 0x20),
    },
    SurfaceTone {
        light_bg: "#f7f3ea",
        light_border: "#d5cbb8",
        light_text: "#241e16",
        dark_bg: "#211d18",
        dark_border: "#4a4136",
        dark_text: "#f4efe6",
        swatch_light: (0xf4, 0xec, 0xdb),
        swatch_dark: (0x2c, 0x25, 0x1d),
    },
    SurfaceTone {
        light_bg: "#eef4fc",
        light_border: "#bdd0ea",
        light_text: "#132033",
        dark_bg: "#131b2b",
        dark_border: "#314261",
        dark_text: "#ebf2fc",
        swatch_light: (0xdf, 0xeb, 0xfa),
        swatch_dark: (0x17, 0x24, 0x3a),
    },
    SurfaceTone {
        light_bg: "#eef7f3",
        light_border: "#bad7cb",
        light_text: "#132620",
        dark_bg: "#13211d",
        dark_border: "#2e4d44",
        dark_text: "#e9f6f1",
        swatch_light: (0xdd, 0xf1, 0xe8),
        swatch_dark: (0x17, 0x2e, 0x27),
    },
];

#[derive(Clone, Copy)]
struct AccentPreset {
    hex: &'static str,
    rgb: (u8, u8, u8),
}

const ACCENT_PRESETS: &[AccentPreset] = &[
    AccentPreset { hex: "#6e7380", rgb: (0x6e, 0x73, 0x80) },
    AccentPreset { hex: "#2563eb", rgb: (0x25, 0x63, 0xeb) },
    AccentPreset { hex: "#0d9488", rgb: (0x0d, 0x94, 0x88) },
    AccentPreset { hex: "#16a34a", rgb: (0x16, 0xa3, 0x4a) },
    AccentPreset { hex: "#d97706", rgb: (0xd9, 0x77, 0x06) },
    AccentPreset { hex: "#e11d48", rgb: (0xe1, 0x1d, 0x48) },
    AccentPreset { hex: "#7c3aed", rgb: (0x7c, 0x3a, 0xed) },
];

const SAMPLE_CANDIDATES: &[&str] = &[
    "你好", "拟好", "霓虹", "逆行", "泥猴", "妮好", "昵称", "凝合", "拟合",
];

#[derive(Clone, Debug)]
pub enum Message {
    AppearanceSelected(cosmic::widget::segmented_button::Entity),
    SurfaceSelected(usize),
    AccentSelected(usize),
    LayoutSelected(cosmic::widget::segmented_button::Entity),
    FontSizeChanged(u16),
    PageSizeChanged(u16),
    ShareStateSelected(cosmic::widget::segmented_button::Entity),
    WheelPaging(bool),
    InlinePreedit(bool),
    Prediction(bool),
    CloudPinyin(bool),
}

pub struct Page {
    appearance: AppearanceMode,
    surface_idx: usize,
    accent_idx: usize,
    vertical: bool,
    font_size: u16,
    page_size: u16,
    share_state: ShareState,
    wheel_paging: bool,
    inline_preedit: bool,
    prediction: bool,
    cloud_pinyin: bool,

    appearance_model: cosmic::widget::segmented_button::SingleSelectModel,
    layout_model: cosmic::widget::segmented_button::SingleSelectModel,
    share_state_model: cosmic::widget::segmented_button::SingleSelectModel,
}

impl Default for Page {
    fn default() -> Self {
        let loaded = load_current_config();

        let mut appearance_model = cosmic::widget::segmented_button::SingleSelectModel::builder()
            .insert(|b| b.text(fl!("im-appearance", "auto")))
            .insert(|b| b.text(fl!("im-appearance", "light")))
            .insert(|b| b.text(fl!("im-appearance", "dark")))
            .build();
        appearance_model.activate_position(loaded.appearance.to_index());

        let mut layout_model = cosmic::widget::segmented_button::SingleSelectModel::builder()
            .insert(|b| b.text(fl!("im-layout", "horizontal")))
            .insert(|b| b.text(fl!("im-layout", "vertical")))
            .build();
        layout_model.activate_position(u16::from(loaded.vertical));

        let mut share_state_model = cosmic::widget::segmented_button::SingleSelectModel::builder()
            .insert(|b| b.text(fl!("im-share-state", "all")))
            .insert(|b| b.text(fl!("im-share-state", "program")))
            .insert(|b| b.text(fl!("im-share-state", "no")))
            .build();
        share_state_model.activate_position(loaded.share_state.to_index());

        Self {
            appearance: loaded.appearance,
            surface_idx: loaded.surface_idx,
            accent_idx: loaded.accent_idx,
            vertical: loaded.vertical,
            font_size: loaded.font_size,
            page_size: loaded.page_size,
            share_state: loaded.share_state,
            wheel_paging: loaded.wheel_paging,
            inline_preedit: loaded.inline_preedit,
            prediction: loaded.prediction,
            cloud_pinyin: loaded.cloud_pinyin,
            appearance_model,
            layout_model,
            share_state_model,
        }
    }
}

struct LoadedConfig {
    appearance: AppearanceMode,
    surface_idx: usize,
    accent_idx: usize,
    vertical: bool,
    font_size: u16,
    page_size: u16,
    share_state: ShareState,
    wheel_paging: bool,
    inline_preedit: bool,
    prediction: bool,
    cloud_pinyin: bool,
}

impl Page {
    pub fn update(&mut self, message: Message) -> Task<app::Message> {
        let mut needs_classicui = false;
        let mut needs_theme = false;
        let mut needs_global = false;
        let mut needs_engine = false;
        let mut needs_rime_deploy = false;

        match message {
            Message::AppearanceSelected(entity) => {
                self.appearance_model.activate(entity);
                if let Some(pos) = self.appearance_model.position(entity) {
                    self.appearance = AppearanceMode::from_index(pos);
                    needs_theme = true;
                    needs_classicui = true;
                }
            }
            Message::SurfaceSelected(idx) => {
                if idx < SURFACE_TONES.len() {
                    self.surface_idx = idx;
                    needs_theme = true;
                    needs_classicui = true;
                }
            }
            Message::AccentSelected(idx) => {
                if idx < ACCENT_PRESETS.len() {
                    self.accent_idx = idx;
                    needs_theme = true;
                    needs_classicui = true;
                }
            }
            Message::LayoutSelected(entity) => {
                self.layout_model.activate(entity);
                if let Some(pos) = self.layout_model.position(entity) {
                    self.vertical = pos == 1;
                    needs_classicui = true;
                }
            }
            Message::FontSizeChanged(size) => {
                let clamped = size.clamp(10, 20);
                if self.font_size != clamped {
                    self.font_size = clamped;
                    needs_classicui = true;
                }
            }
            Message::PageSizeChanged(count) => {
                let clamped = count.clamp(3, 9);
                if self.page_size != clamped {
                    self.page_size = clamped;
                    needs_global = true;
                    needs_engine = true;
                    needs_rime_deploy = profile_uses_rime();
                }
            }
            Message::ShareStateSelected(entity) => {
                self.share_state_model.activate(entity);
                if let Some(pos) = self.share_state_model.position(entity) {
                    self.share_state = ShareState::from_index(pos);
                    needs_global = true;
                }
            }
            Message::WheelPaging(enabled) => {
                self.wheel_paging = enabled;
                needs_classicui = true;
            }
            Message::InlinePreedit(enabled) => {
                self.inline_preedit = enabled;
                needs_engine = true;
            }
            Message::Prediction(enabled) => {
                self.prediction = enabled;
                needs_engine = true;
            }
            Message::CloudPinyin(enabled) => {
                self.cloud_pinyin = enabled;
                needs_engine = true;
            }
        }

        if needs_theme {
            write_custom_themes(self.surface_idx, self.accent_idx);
        }
        if needs_classicui {
            write_classicui_conf(
                self.appearance,
                self.vertical,
                self.font_size,
                self.wheel_paging,
            );
        }
        if needs_global {
            write_global_conf(self.share_state, self.page_size);
        }
        if needs_engine {
            write_pinyin_conf(
                self.page_size,
                self.inline_preedit,
                self.prediction,
                self.cloud_pinyin,
            );
            write_rime_conf(self.inline_preedit);
        }
        if needs_rime_deploy {
            write_rime_page_size(self.page_size);
            schedule_rime_redeploy();
        } else if needs_theme || needs_classicui || needs_global || needs_engine {
            reload_fcitx5();
        }

        Task::none()
    }
}

impl page::Page<crate::pages::Message> for Page {
    fn content(
        &self,
        sections: &mut SlotMap<section::Entity, Section<crate::pages::Message>>,
    ) -> Option<page::Content> {
        Some(vec![
            sections.insert(appearance_section()),
            sections.insert(behavior_section()),
        ])
    }

    fn info(&self) -> page::Info {
        page::Info::new("input-method", "preferences-desktop-locale-symbolic")
            .title(fl!("input-method"))
            .description(fl!("xdg-entry-input-method-comment"))
    }
}

impl page::AutoBind<crate::pages::Message> for Page {}

fn parse_hex_color(hex: &str) -> Color {
    let h = hex.trim_start_matches('#');
    if h.len() >= 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&h[0..2], 16),
            u8::from_str_radix(&h[2..4], 16),
            u8::from_str_radix(&h[4..6], 16),
        ) {
            return Color::from_rgb8(r, g, b);
        }
    }
    Color::from_rgb8(0x6e, 0x73, 0x80)
}

fn preview_card<'a>(page: &'a Page) -> Element<'a, Message> {
    let tone = SURFACE_TONES[page.surface_idx.min(SURFACE_TONES.len() - 1)];
    let accent = ACCENT_PRESETS[page.accent_idx.min(ACCENT_PRESETS.len() - 1)];
    let is_dark = match page.appearance {
        AppearanceMode::Dark => true,
        AppearanceMode::Light => false,
        AppearanceMode::Auto => cosmic::theme::is_dark(),
    };

    let bg = parse_hex_color(if is_dark { tone.dark_bg } else { tone.light_bg });
    let border = parse_hex_color(if is_dark { tone.dark_border } else { tone.light_border });
    let fg = parse_hex_color(if is_dark { tone.dark_text } else { tone.light_text });
    let accent_color = Color::from_rgb8(accent.rgb.0, accent.rgb.1, accent.rgb.2);
    let hl_fg = Color::WHITE;
    let font_px = f32::from(page.font_size.clamp(10, 20));
    let count = usize::from(page.page_size.clamp(3, 9)).min(SAMPLE_CANDIDATES.len());

    let preedit = text::body("ni'hao")
        .size(font_px)
        .class(cosmic::theme::Text::Color(fg));

    let items: Vec<Element<'a, Message>> = (0..count)
        .map(|i| {
            let label = format!("{} {}", i + 1, SAMPLE_CANDIDATES[i]);
            if i == 0 {
                container(
                    text::body(label)
                        .size(font_px)
                        .class(cosmic::theme::Text::Color(hl_fg)),
                )
                .padding([3, 8])
                .class(crate::theme::solid_box(accent_color, 7.0))
                .into()
            } else {
                container(
                    text::body(label)
                        .size(font_px)
                        .class(cosmic::theme::Text::Color(fg)),
                )
                .padding([3, 6])
                .into()
            }
        })
        .collect();

    let candidates: Element<'a, Message> = if page.vertical {
        column::with_children(items)
            .spacing(3)
            .align_x(Alignment::Start)
            .into()
    } else {
        row::with_children(items)
            .spacing(4)
            .align_y(Alignment::Center)
            .into()
    };

    let panel = container(
        column::with_capacity(2)
            .push(preedit)
            .push(candidates)
            .spacing(6),
    )
    .padding([10, 12])
    .class(crate::theme::bordered_box(bg, border, 11.0));

    container(panel)
        .width(Length::Fill)
        .align_x(Alignment::Center)
        .padding([12, 8])
        .into()
}

fn swatch_button<'a>(color: Color, selected: bool, msg: Message) -> Element<'a, Message> {
    button::custom(widget::space().width(22).height(22))
        .padding(0)
        .selected(selected)
        .class(crate::theme::color_swatch(color, selected))
        .on_press(msg)
        .width(Length::Fixed(22.0))
        .height(Length::Fixed(22.0))
        .into()
}

fn appearance_section() -> Section<crate::pages::Message> {
    crate::slab!(descriptions {
        appearance = fl!("im-appearance");
        surface = fl!("im-panel-color");
        highlight = fl!("im-highlight-color");
        layout = fl!("im-layout");
        font_size = fl!("im-font-size");
    });

    Section::default()
        .title(fl!("im-candidate-appearance"))
        .descriptions(descriptions)
        .view::<Page>(move |_binder, page, section| {
            let descriptions = &section.descriptions;
            let dark_preview = match page.appearance {
                AppearanceMode::Dark => true,
                AppearanceMode::Light => false,
                AppearanceMode::Auto => cosmic::theme::is_dark(),
            };

            let surface_swatches: Vec<Element<'_, Message>> = SURFACE_TONES
                .iter()
                .enumerate()
                .map(|(i, t)| {
                    let (r, g, b) = if dark_preview { t.swatch_dark } else { t.swatch_light };
                    swatch_button(
                        Color::from_rgb8(r, g, b),
                        page.surface_idx == i,
                        Message::SurfaceSelected(i),
                    )
                })
                .collect();

            let accent_swatches: Vec<Element<'_, Message>> = ACCENT_PRESETS
                .iter()
                .enumerate()
                .map(|(i, a)| {
                    swatch_button(
                        Color::from_rgb8(a.rgb.0, a.rgb.1, a.rgb.2),
                        page.accent_idx == i,
                        Message::AccentSelected(i),
                    )
                })
                .collect();

            crate::widget::yuos_section()
                .title(&section.title)
                .add(preview_card(page))
                .add(
                    settings::item::builder(&descriptions[appearance]).flex_control(
                        cosmic::widget::segmented_control::horizontal(&page.appearance_model)
                            .minimum_button_width(0)
                            .on_activate(Message::AppearanceSelected),
                    ),
                )
                .add(
                    settings::item::builder(&descriptions[surface]).flex_control(
                        row::with_children(surface_swatches)
                            .spacing(10)
                            .align_y(Alignment::Center),
                    ),
                )
                .add(
                    settings::item::builder(&descriptions[highlight]).flex_control(
                        row::with_children(accent_swatches)
                            .spacing(10)
                            .align_y(Alignment::Center),
                    ),
                )
                .add(
                    settings::item::builder(&descriptions[layout]).flex_control(
                        cosmic::widget::segmented_control::horizontal(&page.layout_model)
                            .minimum_button_width(0)
                            .on_activate(Message::LayoutSelected),
                    ),
                )
                .add(
                    settings::item::builder(&descriptions[font_size]).flex_control({
                        let slider = widget::slider(10..=20, page.font_size, Message::FontSizeChanged)
                            .width(Length::Fill)
                            .apply(container)
                            .max_width(220);

                        row::with_capacity(2)
                            .align_y(Alignment::Center)
                            .spacing(8)
                            .push(
                                text::body(format!("{}", page.font_size))
                                    .width(Length::Fixed(24.0))
                                    .align_x(Alignment::Center),
                            )
                            .push(slider)
                    }),
                )
                .apply(Element::from)
                .map(crate::pages::Message::InputMethod)
        })
}

fn behavior_section() -> Section<crate::pages::Message> {
    crate::slab!(descriptions {
        page_size = fl!("im-page-size");
        share_state = fl!("im-share-state");
        prediction = fl!("im-prediction");
        cloud_pinyin = fl!("im-cloud-pinyin");
        wheel_paging = fl!("im-wheel-paging");
        inline_preedit = fl!("im-inline-preedit");
    });

    Section::default()
        .title(fl!("im-behavior"))
        .descriptions(descriptions)
        .view::<Page>(move |_binder, page, section| {
            let descriptions = &section.descriptions;

            crate::widget::yuos_section()
                .title(&section.title)
                .add(
                    settings::item::builder(&descriptions[page_size]).flex_control({
                        let slider = widget::slider(3..=9, page.page_size, Message::PageSizeChanged)
                            .width(Length::Fill)
                            .apply(container)
                            .max_width(220);

                        row::with_capacity(2)
                            .align_y(Alignment::Center)
                            .spacing(8)
                            .push(
                                text::body(format!("{}", page.page_size))
                                    .width(Length::Fixed(24.0))
                                    .align_x(Alignment::Center),
                            )
                            .push(slider)
                    }),
                )
                .add(
                    settings::item::builder(&descriptions[share_state]).flex_control(
                        cosmic::widget::segmented_control::horizontal(&page.share_state_model)
                            .minimum_button_width(0)
                            .on_activate(Message::ShareStateSelected),
                    ),
                )
                .add(
                    settings::item::builder(&descriptions[prediction])
                        .toggler(page.prediction, Message::Prediction),
                )
                .add(
                    settings::item::builder(&descriptions[cloud_pinyin])
                        .toggler(page.cloud_pinyin, Message::CloudPinyin),
                )
                .add(
                    settings::item::builder(&descriptions[wheel_paging])
                        .toggler(page.wheel_paging, Message::WheelPaging),
                )
                .add(
                    settings::item::builder(&descriptions[inline_preedit])
                        .toggler(page.inline_preedit, Message::InlinePreedit),
                )
                .apply(Element::from)
                .map(crate::pages::Message::InputMethod)
        })
}

fn home_dir() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("/tmp"))
}

fn fcitx_config_dir() -> PathBuf {
    home_dir().join(".config/fcitx5")
}

fn fcitx_themes_dir() -> PathBuf {
    home_dir().join(".local/share/fcitx5/themes")
}

fn rime_user_dir() -> PathBuf {
    home_dir().join(".local/share/fcitx5/rime")
}

fn read_ini_value(content: &str, section: Option<&str>, key: &str) -> Option<String> {
    let mut current_section: Option<&str> = None;
    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            current_section = Some(&line[1..line.len() - 1]);
            continue;
        }
        if section.is_some() && current_section != section {
            continue;
        }
        if section.is_none() && current_section.is_some() {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            if k.trim() == key {
                return Some(v.trim().trim_matches('"').to_string());
            }
        }
    }
    None
}

fn update_ini_file(path: &Path, updates: &[(Option<&str>, &str, String)]) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let existing = fs::read_to_string(path).unwrap_or_default();
    let mut lines: Vec<String> = existing.lines().map(ToOwned::to_owned).collect();

    for (target_section, key, value) in updates {
        let mut current_section: Option<String> = None;
        let mut updated = false;
        let mut section_end_idx: Option<usize> = None;

        for (idx, raw_line) in lines.iter_mut().enumerate() {
            let trimmed = raw_line.trim();
            if trimmed.starts_with('[') && trimmed.ends_with(']') {
                current_section = Some(trimmed[1..trimmed.len() - 1].to_string());
                if target_section.is_some_and(|s| current_section.as_deref() == Some(s)) {
                    section_end_idx = Some(idx + 1);
                }
                continue;
            }
            let in_target = match target_section {
                Some(s) => current_section.as_deref() == Some(*s),
                None => current_section.is_none(),
            };
            if in_target {
                if !trimmed.is_empty() && !trimmed.starts_with('#') {
                    if let Some((k, _)) = trimmed.split_once('=') {
                        if k.trim() == *key {
                            *raw_line = format!("{key}={value}");
                            updated = true;
                            break;
                        }
                    }
                }
                section_end_idx = Some(idx + 1);
            }
        }

        if !updated {
            let new_line = format!("{key}={value}");
            match (target_section, section_end_idx) {
                (None, Some(pos)) => lines.insert(pos, new_line),
                (None, None) => lines.insert(0, new_line),
                (Some(_), Some(pos)) => lines.insert(pos, new_line),
                (Some(sec), None) => {
                    if !lines.is_empty() && !lines.last().is_some_and(|l| l.is_empty()) {
                        lines.push(String::new());
                    }
                    lines.push(format!("[{sec}]"));
                    lines.push(new_line);
                }
            }
        }
    }

    let mut out = lines.join("\n");
    if !out.ends_with('\n') {
        out.push('\n');
    }
    let _ = fs::write(path, out);
}

fn load_current_config() -> LoadedConfig {
    let classicui_raw = fs::read_to_string(fcitx_config_dir().join("conf/classicui.conf"))
        .or_else(|_| fs::read_to_string("/etc/xdg/fcitx5/conf/classicui.conf"))
        .unwrap_or_default();
    let pinyin_raw = fs::read_to_string(fcitx_config_dir().join("conf/pinyin.conf"))
        .or_else(|_| fs::read_to_string("/etc/xdg/fcitx5/conf/pinyin.conf"))
        .unwrap_or_default();
    let global_raw = fs::read_to_string(fcitx_config_dir().join("config"))
        .or_else(|_| fs::read_to_string("/etc/xdg/fcitx5/config"))
        .unwrap_or_default();
    let rime_conf_raw =
        fs::read_to_string(fcitx_config_dir().join("conf/rime.conf")).unwrap_or_default();
    let rime_custom_raw =
        fs::read_to_string(rime_user_dir().join("default.custom.yaml")).unwrap_or_default();

    let use_dark = read_ini_value(&classicui_raw, None, "UseDarkTheme")
        .map(|v| v.eq_ignore_ascii_case("true"))
        .unwrap_or(true);
    let theme_name = read_ini_value(&classicui_raw, None, "Theme").unwrap_or_default();
    let appearance = if use_dark {
        AppearanceMode::Auto
    } else if theme_name.contains("dark") {
        AppearanceMode::Dark
    } else {
        AppearanceMode::Light
    };

    let vertical = read_ini_value(&classicui_raw, None, "Vertical Candidate List")
        .map(|v| v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let wheel_paging = read_ini_value(&classicui_raw, None, "WheelForPaging")
        .map(|v| !v.eq_ignore_ascii_case("false"))
        .unwrap_or(true);
    let font_size = read_ini_value(&classicui_raw, None, "Font")
        .and_then(|v| v.split_whitespace().last().and_then(|n| n.parse::<u16>().ok()))
        .unwrap_or(11)
        .clamp(10, 20);

    let custom_light_conf =
        fs::read_to_string(fcitx_themes_dir().join(THEME_LIGHT_ID).join("theme.conf"))
            .unwrap_or_default();
    let surface_idx = read_ini_value(&custom_light_conf, Some("InputPanel/Background"), "Color")
        .and_then(|c| {
            SURFACE_TONES
                .iter()
                .position(|t| t.light_bg.eq_ignore_ascii_case(&c))
        })
        .unwrap_or(0);
    let accent_idx = read_ini_value(&custom_light_conf, Some("InputPanel"), "HighlightBackgroundColor")
        .and_then(|c| {
            ACCENT_PRESETS
                .iter()
                .position(|a| a.hex.eq_ignore_ascii_case(&c))
        })
        .unwrap_or(0);

    let page_size = read_ini_value(&pinyin_raw, None, "PageSize")
        .and_then(|v| v.parse::<u16>().ok())
        .or_else(|| {
            rime_custom_raw.lines().find_map(|line| {
                let trimmed = line.trim();
                trimmed
                    .strip_prefix("menu/page_size:")
                    .or_else(|| trimmed.strip_prefix("page_size:"))
                    .and_then(|v| v.trim().parse::<u16>().ok())
            })
        })
        .or_else(|| {
            read_ini_value(&global_raw, Some("Behavior"), "DefaultPageSize")
                .and_then(|v| v.parse::<u16>().ok())
        })
        .unwrap_or(5)
        .clamp(3, 9);

    let share_state = read_ini_value(&global_raw, Some("Behavior"), "ShareInputState")
        .map(|v| ShareState::from_fcitx(&v))
        .unwrap_or(ShareState::All);

    let inline_preedit = read_ini_value(&pinyin_raw, None, "PreeditMode")
        .or_else(|| read_ini_value(&rime_conf_raw, None, "PreeditMode"))
        .map(|v| !v.eq_ignore_ascii_case("do not show"))
        .unwrap_or(true);

    let prediction = read_ini_value(&pinyin_raw, None, "Prediction")
        .map(|v| !v.eq_ignore_ascii_case("false"))
        .unwrap_or(true);

    let cloud_pinyin = read_ini_value(&pinyin_raw, None, "CloudPinyinEnabled")
        .map(|v| v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);

    LoadedConfig {
        appearance,
        surface_idx,
        accent_idx,
        vertical,
        font_size,
        page_size,
        share_state,
        wheel_paging,
        inline_preedit,
        prediction,
        cloud_pinyin,
    }
}

fn profile_uses_rime() -> bool {
    fs::read_to_string(fcitx_config_dir().join("profile"))
        .map(|raw| raw.lines().any(|line| line.trim() == "Name=rime"))
        .unwrap_or(false)
}

fn render_panel_svg(fill: &str, stroke: &str) -> String {
    format!(
        r##"<?xml version="1.0" encoding="UTF-8"?>
<svg width="31" height="31" viewBox="0 0 31 31" xmlns="http://www.w3.org/2000/svg">
  <filter id="s" x="-20%" y="-20%" width="147%" height="147%">
    <feDropShadow dx="1.2" dy="1.4" stdDeviation="1.5" flood-color="#000000" flood-opacity="0.32"/>
  </filter>
  <rect x="5.75" y="5.75" width="19.5" height="19.5" rx="7" ry="7" fill="{fill}" stroke="{stroke}" stroke-width="0.6" filter="url(#s)"/>
</svg>
"##
    )
}

fn render_highlight_svg(fill: &str) -> String {
    format!(
        r##"<?xml version="1.0" encoding="UTF-8"?>
<svg width="31" height="31" viewBox="0 0 31 31" xmlns="http://www.w3.org/2000/svg">
  <rect x="5.5" y="5.5" width="20" height="20" rx="6.5" ry="6.5" fill="{fill}"/>
</svg>
"##
    )
}

fn render_theme_conf(name: &str, bg: &str, text_color: &str, accent: &str) -> String {
    format!(
        "[Metadata]\n\
         Name={name}\n\
         Version=1.0\n\
         Author=Yu OS\n\
         \n\
         [InputPanel]\n\
         NormalColor={text_color}\n\
         HighlightCandidateColor=#ffffff\n\
         EnableBlur=False\n\
         FullWidthHighlight=True\n\
         HighlightColor=#ffffff\n\
         HighlightBackgroundColor={accent}\n\
         \n\
         [InputPanel/Background]\n\
         Image=panel.svg\n\
         Color={bg}\n\
         BorderColor=#ffffff00\n\
         BorderWidth=0\n\
         \n\
         [InputPanel/Background/Margin]\n\
         Left=15\n\
         Right=15\n\
         Top=15\n\
         Bottom=15\n\
         \n\
         [InputPanel/Highlight]\n\
         Image=highlight.svg\n\
         Color={accent}\n\
         BorderColor=#ffffff00\n\
         BorderWidth=0\n\
         \n\
         [InputPanel/Highlight/Margin]\n\
         Left=15\n\
         Right=15\n\
         Top=10\n\
         Bottom=10\n\
         \n\
         [InputPanel/ContentMargin]\n\
         Left=9\n\
         Right=9\n\
         Top=7\n\
         Bottom=6\n\
         \n\
         [InputPanel/TextMargin]\n\
         Left=9\n\
         Right=9\n\
         Top=6\n\
         Bottom=7\n\
         \n\
         [Menu]\n\
         NormalColor={text_color}\n\
         HighlightCandidateColor=#ffffff\n\
         Spacing=0\n\
         \n\
         [Menu/Background]\n\
         Image=panel.svg\n\
         Color={bg}\n\
         \n\
         [Menu/Background/Margin]\n\
         Left=11\n\
         Right=11\n\
         Top=11\n\
         Bottom=11\n\
         \n\
         [Menu/Highlight]\n\
         Image=highlight.svg\n\
         Color={accent}\n\
         \n\
         [Menu/Highlight/Margin]\n\
         Left=5\n\
         Right=5\n\
         Top=5\n\
         Bottom=5\n\
         \n\
         [Menu/ContentMargin]\n\
         Left=11\n\
         Right=11\n\
         Top=11\n\
         Bottom=11\n\
         \n\
         [Menu/TextMargin]\n\
         Left=6\n\
         Right=6\n\
         Top=6\n\
         Bottom=6\n"
    )
}

fn write_custom_themes(surface_idx: usize, accent_idx: usize) {
    let tone = SURFACE_TONES[surface_idx.min(SURFACE_TONES.len() - 1)];
    let accent = ACCENT_PRESETS[accent_idx.min(ACCENT_PRESETS.len() - 1)];
    let hl_svg = render_highlight_svg(accent.hex);

    for (dir_name, display_name, bg, border, fg) in [
        (THEME_LIGHT_ID, "Yu OS Light", tone.light_bg, tone.light_border, tone.light_text),
        (THEME_DARK_ID, "Yu OS Dark", tone.dark_bg, tone.dark_border, tone.dark_text),
    ] {
        let dir = fcitx_themes_dir().join(dir_name);
        if fs::create_dir_all(&dir).is_ok() {
            let _ = fs::write(dir.join("panel.svg"), render_panel_svg(bg, border));
            let _ = fs::write(dir.join("highlight.svg"), &hl_svg);
            let _ = fs::write(
                dir.join("theme.conf"),
                render_theme_conf(display_name, bg, fg, accent.hex),
            );
        }
    }
}

fn write_classicui_conf(
    appearance: AppearanceMode,
    vertical: bool,
    font_size: u16,
    wheel_paging: bool,
) {
    let (theme, dark_theme, use_dark) = match appearance {
        AppearanceMode::Auto => (THEME_LIGHT_ID, THEME_DARK_ID, "True"),
        AppearanceMode::Light => (THEME_LIGHT_ID, THEME_LIGHT_ID, "False"),
        AppearanceMode::Dark => (THEME_DARK_ID, THEME_DARK_ID, "False"),
    };
    let path = fcitx_config_dir().join("conf/classicui.conf");
    update_ini_file(
        &path,
        &[
            (None, "Theme", theme.to_string()),
            (None, "DarkTheme", dark_theme.to_string()),
            (None, "UseDarkTheme", use_dark.to_string()),
            (
                None,
                "Vertical Candidate List",
                if vertical { "True" } else { "False" }.to_string(),
            ),
            (
                None,
                "WheelForPaging",
                if wheel_paging { "True" } else { "False" }.to_string(),
            ),
            (None, "Font", format!("Sans {font_size}")),
        ],
    );
}

fn write_global_conf(share_state: ShareState, page_size: u16) {
    let path = fcitx_config_dir().join("config");
    update_ini_file(
        &path,
        &[
            (Some("Behavior"), "ShareInputState", share_state.as_fcitx().to_string()),
            (Some("Behavior"), "DefaultPageSize", page_size.to_string()),
        ],
    );
}

fn write_pinyin_conf(page_size: u16, inline_preedit: bool, prediction: bool, cloud_pinyin: bool) {
    let path = fcitx_config_dir().join("conf/pinyin.conf");
    let mode = if inline_preedit {
        "Composing pinyin"
    } else {
        "Do not show"
    };
    update_ini_file(
        &path,
        &[
            (None, "PageSize", page_size.to_string()),
            (None, "PreeditMode", mode.to_string()),
            (
                None,
                "Prediction",
                if prediction { "True" } else { "False" }.to_string(),
            ),
            (None, "PredictionSize", "10".to_string()),
            (
                None,
                "CloudPinyinEnabled",
                if cloud_pinyin { "True" } else { "False" }.to_string(),
            ),
        ],
    );
}

fn write_rime_conf(inline_preedit: bool) {
    let path = fcitx_config_dir().join("conf/rime.conf");
    let mode = if inline_preedit {
        "Composing text"
    } else {
        "Do not show"
    };
    update_ini_file(&path, &[(None, "PreeditMode", mode.to_string())]);
}

fn write_rime_page_size(page_size: u16) {
    let dir = rime_user_dir();
    let _ = fs::create_dir_all(&dir);
    let path = dir.join("default.custom.yaml");
    let existing = fs::read_to_string(&path).unwrap_or_default();

    let mut lines: Vec<String> = existing.lines().map(ToOwned::to_owned).collect();
    let mut found_patch = false;
    let mut replaced = false;
    let mut has_schema = false;

    for line in &mut lines {
        let trimmed = line.trim();
        if trimmed == "patch:" {
            found_patch = true;
        } else if trimmed.starts_with("schema_list:") {
            has_schema = true;
        } else if trimmed.starts_with("menu/page_size:") {
            *line = format!("  menu/page_size: {page_size}");
            replaced = true;
        }
    }

    if !found_patch {
        lines = vec![
            "patch:".to_string(),
            "  schema_list:".to_string(),
            "    - schema: luna_pinyin_simp".to_string(),
            format!("  menu/page_size: {page_size}"),
        ];
    } else {
        if !has_schema {
            if let Some(pos) = lines.iter().position(|l| l.trim() == "patch:") {
                lines.insert(pos + 1, "    - schema: luna_pinyin_simp".to_string());
                lines.insert(pos + 1, "  schema_list:".to_string());
            }
        }
        if !replaced {
            lines.push(format!("  menu/page_size: {page_size}"));
        }
    }

    let _ = fs::write(&path, lines.join("\n") + "\n");
}

fn reload_fcitx5() {
    std::thread::spawn(|| {
        let _ = Command::new("/usr/bin/fcitx5-remote").arg("-r").status();
    });
}

fn schedule_rime_redeploy() {
    let generation = RIME_DEPLOY_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(160));
        if RIME_DEPLOY_GEN.load(Ordering::SeqCst) != generation {
            return;
        }
        let _guard = RIME_DEPLOY_LOCK.lock().ok();
        let user_dir = rime_user_dir();
        let _ = Command::new("/usr/bin/rime_deployer")
            .args([
                "--build",
                &user_dir.to_string_lossy(),
                "/usr/share/rime-data",
            ])
            .status();
        let status = Command::new("/usr/bin/systemctl")
            .args(["--user", "restart", "yuos-input-method.service"])
            .status();
        if !status.is_ok_and(|s| s.success()) {
            let _ = Command::new("/usr/bin/fcitx5-remote").arg("-r").status();
        }
    });
}
