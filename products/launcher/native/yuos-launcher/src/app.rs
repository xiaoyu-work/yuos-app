use crate::app::iced::event::listen_raw;
use crate::argparse::{self, Args, LauncherTasks};
use crate::search::{self, ContentHit, FileHit, FilePreview, IndexedFile};
use crate::subscriptions::launcher;
use crate::{components, fl};
use cosmic::app::{Core, CosmicFlags, Settings, Task};
use cosmic::cctk::sctk;
use cosmic::cctk::sctk::shell::wlr_layer;
use cosmic::cosmic_theme::palette::WithAlpha;
use cosmic::dbus_activation::Details;
use cosmic::iced::alignment::{Horizontal, Vertical};
use cosmic::iced::core::text::{Ellipsize, EllipsizeHeightLimit};
use cosmic::iced::event::Status;
use cosmic::iced::event::wayland::OverlapNotifyEvent;
use cosmic::iced::id::Id;
use cosmic::iced::keyboard::key::Named;
use cosmic::iced::platform_specific::runtime::wayland::layer_surface::SctkLayerSurfaceSettings;
use cosmic::iced::platform_specific::runtime::wayland::popup::{SctkPopupSettings, SctkPositioner};
use cosmic::iced::platform_specific::shell::commands::activation::request_token;
use cosmic::iced::platform_specific::shell::commands::layer_surface::{
    Anchor, KeyboardInteractivity, destroy_layer_surface, get_layer_surface,
};
use cosmic::iced::platform_specific::shell::commands::{self};
use cosmic::iced::platform_specific::shell::wayland::commands::overlap_notify::overlap_notify;
use cosmic::iced::runtime::core::event::wayland::LayerEvent;
use cosmic::iced::runtime::core::event::{PlatformSpecific, wayland};
use cosmic::iced::runtime::core::layout::Limits;
use cosmic::iced::runtime::core::window::{Event as WindowEvent, Id as SurfaceId};
use cosmic::iced::runtime::platform_specific::wayland::layer_surface::IcedMargin;
use cosmic::iced::widget::scrollable::RelativeOffset;
use cosmic::iced::widget::{Column, column, container, operation, rich_text, row, span};
use cosmic::iced::{
    self, Border, Font, Length, Padding, Point, Rectangle, Shadow, Size, Subscription, Vector,
    font, window,
};
use cosmic::theme::{self, Button, Container};
use cosmic::widget::icon::IconFallback;
use cosmic::widget::space::{horizontal as horizontal_space, vertical as vertical_space};
use cosmic::widget::text_input;
use cosmic::widget::{autosize, button, divider, icon, id_container, mouse_area, scrollable, text};
use cosmic::{Application, Element, keyboard_nav, surface};
use iced::keyboard::Key;
use iced::{Alignment, Color};
use pop_launcher::{ContextOption, GpuPreference, IconSource, SearchResult, SearchResultCategory};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::str::FromStr;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;
use tracing::{debug, error, info};

static AUTOSIZE_ID: LazyLock<Id> = LazyLock::new(|| Id::new("autosize"));
static MAIN_ID: LazyLock<Id> = LazyLock::new(|| Id::new("main"));
static INPUT_ID: LazyLock<Id> = LazyLock::new(|| Id::new("input_id"));
static SCROLLABLE: LazyLock<Id> = LazyLock::new(|| Id::new("scrollable"));

pub(crate) static MENU_ID: LazyLock<SurfaceId> = LazyLock::new(SurfaceId::unique);
const SCROLL_MIN: usize = 8;
const PALETTE_WIDTH: f32 = 560.0;
const SEARCH_BAR_HEIGHT: f32 = 48.0;
const EXPANDED_HEIGHT: f32 = 380.0;
const TOP_OFFSET: f32 = 216.0;
const ALL_APPS_LIMIT: usize = 4;
const ALL_SETTINGS_LIMIT: usize = 3;
const ALL_FILES_LIMIT: usize = 4;
const ALL_CONTENT_LIMIT: usize = 4;

// Official Yu OS brand symbol (three -28 deg strokes + signature #005CFE dot).
const YU_LOGO_LIGHT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64" fill="none">
  <g stroke="#1e1e1e" stroke-linecap="round">
    <line x1="30.873" y1="9.456" x2="7.524" y2="53.369" stroke-width="7.049"/>
    <line x1="39.048" y1="25.016" x2="23.972" y2="53.369" stroke-width="6.657"/>
    <line x1="49.197" y1="35.389" x2="39.636" y2="53.369" stroke-width="6.266"/>
  </g>
  <circle cx="56.084" cy="54.152" r="3.916" fill="#005CFE"/>
</svg>"##;

const YU_LOGO_DARK: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64" fill="none">
  <g stroke="#ffffff" stroke-linecap="round">
    <line x1="30.873" y1="9.456" x2="7.524" y2="53.369" stroke-width="7.049"/>
    <line x1="39.048" y1="25.016" x2="23.972" y2="53.369" stroke-width="6.657"/>
    <line x1="49.197" y1="35.389" x2="39.636" y2="53.369" stroke-width="6.266"/>
  </g>
  <circle cx="56.084" cy="54.152" r="3.916" fill="#005CFE"/>
</svg>"##;

const YU_LOGO_ON_ACCENT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64" fill="none">
  <g stroke="#ffffff" stroke-linecap="round">
    <line x1="30.873" y1="9.456" x2="7.524" y2="53.369" stroke-width="7.049"/>
    <line x1="39.048" y1="25.016" x2="23.972" y2="53.369" stroke-width="6.657"/>
    <line x1="49.197" y1="35.389" x2="39.636" y2="53.369" stroke-width="6.266"/>
  </g>
  <circle cx="56.084" cy="54.152" r="3.916" fill="#ffffff"/>
</svg>"##;

fn yu_logo_icon(size: f32, on_accent: bool) -> Element<'static, Message> {
    let bytes = if on_accent {
        YU_LOGO_ON_ACCENT
    } else if cosmic::theme::active().theme_type.is_dark() {
        YU_LOGO_DARK
    } else {
        YU_LOGO_LIGHT
    };
    icon(icon::from_svg_bytes(bytes))
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .into()
}

fn parse_inline_spans(line: &str, base_bold: bool) -> Vec<iced::widget::text::Span<'static, (), Font>> {
    let bold_font = Font {
        weight: font::Weight::Semibold,
        ..Font::DEFAULT
    };
    let mono_font = Font::MONOSPACE;
    let mut spans = Vec::new();
    let mut rest = line;

    while !rest.is_empty() {
        let next_bold = rest.find("**");
        let next_code = rest.find('`');
        let next = match (next_bold, next_code) {
            (Some(b), Some(c)) => Some((b.min(c), b <= c)),
            (Some(b), None) => Some((b, true)),
            (None, Some(c)) => Some((c, false)),
            (None, None) => None,
        };

        let Some((pos, is_bold_delim)) = next else {
            let mut s = span(rest.to_string());
            if base_bold {
                s = s.font(bold_font);
            }
            spans.push(s);
            break;
        };

        if pos > 0 {
            let mut s = span(rest[..pos].to_string());
            if base_bold {
                s = s.font(bold_font);
            }
            spans.push(s);
        }

        if is_bold_delim {
            let after = &rest[pos + 2..];
            if let Some(end) = after.find("**") {
                spans.push(span(after[..end].to_string()).font(bold_font));
                rest = &after[end + 2..];
            } else {
                spans.push(span(rest[pos..].to_string()));
                break;
            }
        } else {
            let after = &rest[pos + 1..];
            if let Some(end) = after.find('`') {
                spans.push(span(after[..end].to_string()).font(mono_font));
                rest = &after[end + 1..];
            } else {
                spans.push(span(rest[pos..].to_string()));
                break;
            }
        }
    }

    spans
}

fn render_ai_answer(answer: &str) -> Element<'static, Message> {
    let mut col = Column::new().spacing(6).width(Length::Fill);
    let mut in_code_fence = false;

    for raw_line in answer.lines() {
        let trimmed = raw_line.trim();
        if trimmed.starts_with("```") {
            in_code_fence = !in_code_fence;
            continue;
        }
        if trimmed.is_empty() {
            col = col.push(vertical_space().height(Length::Fixed(4.0)));
            continue;
        }
        if in_code_fence {
            col = col.push(
                text::body(raw_line.to_string())
                    .font(Font::MONOSPACE)
                    .size(13.0)
                    .width(Length::Fill),
            );
            continue;
        }

        let (text_line, is_heading) = if let Some(h) = trimmed
            .strip_prefix("### ")
            .or_else(|| trimmed.strip_prefix("## "))
            .or_else(|| trimmed.strip_prefix("# "))
        {
            (h.to_string(), true)
        } else if let Some(item) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            (format!("• {item}"), false)
        } else {
            (trimmed.to_string(), false)
        };

        let spans = parse_inline_spans(&text_line, is_heading);
        let line_widget = rich_text::<(), Message, cosmic::Theme, cosmic::Renderer>(spans)
            .size(if is_heading { 15.0 } else { 14.0 })
            .line_height(1.45)
            .width(Length::Fill);
        col = col.push(line_widget);
    }

    col.into()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ResultFilter {
    #[default]
    All,
    Apps,
    Files,
    Content,
    Commands,
    Recent,
    Settings,
    Ai,
}

impl ResultFilter {
    const TABS: [Self; 6] = [
        Self::All,
        Self::Apps,
        Self::Files,
        Self::Content,
        Self::Settings,
        Self::Ai,
    ];

    fn category(self) -> Option<SearchResultCategory> {
        match self {
            Self::All | Self::Content | Self::Ai => None,
            Self::Apps => Some(SearchResultCategory::Apps),
            Self::Files => Some(SearchResultCategory::Files),
            Self::Commands => Some(SearchResultCategory::Commands),
            Self::Recent => Some(SearchResultCategory::Recent),
            Self::Settings => Some(SearchResultCategory::Settings),
        }
    }

    fn label(self) -> String {
        match self {
            Self::All => fl!("category-all"),
            Self::Apps => fl!("category-apps"),
            Self::Files => fl!("category-files"),
            Self::Content => fl!("category-content"),
            Self::Commands => fl!("category-commands"),
            Self::Recent => fl!("category-recent"),
            Self::Settings => fl!("category-settings"),
            Self::Ai => fl!("category-ai"),
        }
    }

    fn next_tab(self) -> Self {
        let pos = Self::TABS.iter().position(|tab| *tab == self).unwrap_or(0);
        Self::TABS[(pos + 1) % Self::TABS.len()]
    }

    fn prev_tab(self) -> Self {
        let pos = Self::TABS.iter().position(|tab| *tab == self).unwrap_or(0);
        Self::TABS[(pos + Self::TABS.len() - 1) % Self::TABS.len()]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DisplayItem {
    Launcher(usize),
    File(usize),
    Content(usize),
    AskAi,
}

fn result_identity(result: &SearchResult) -> String {
    format!(
        "{}\u{1f}{}",
        result.name.to_ascii_lowercase(),
        result.description.to_ascii_lowercase()
    )
}

fn filtered_result_indices(results: &[SearchResult], filter: ResultFilter) -> Vec<usize> {
    if let Some(category) = filter.category() {
        return results
            .iter()
            .enumerate()
            .filter_map(|(index, result)| (result.category == category).then_some(index))
            .collect();
    }

    let suggestions = results
        .iter()
        .enumerate()
        .filter_map(|(index, result)| {
            (result.category != SearchResultCategory::Recent).then_some(index)
        })
        .collect::<Vec<_>>();
    let suggestion_ids = suggestions
        .iter()
        .map(|index| result_identity(&results[*index]))
        .collect::<HashSet<_>>();
    let recents = results.iter().enumerate().filter_map(|(index, result)| {
        (result.category == SearchResultCategory::Recent
            && !suggestion_ids.contains(&result_identity(result)))
        .then_some(index)
    });

    suggestions.into_iter().chain(recents).collect()
}

fn ctrl_number_index(key: &str) -> Option<usize> {
    if key == "0" {
        Some(9)
    } else {
        key.parse::<usize>()
            .ok()
            .filter(|number| (1..=9).contains(number))
            .map(|number| number - 1)
    }
}

/// Hairline for glass chrome.
fn hairline(cosmic: &cosmic::cosmic_theme::Theme, alpha: f32) -> Color {
    cosmic.on_bg_color().with_alpha(alpha).into()
}

fn surface_card_appearance(theme: &cosmic::Theme) -> container::Style {
    let cosmic = theme.cosmic();
    let is_dark = theme.theme_type.is_dark();
    let background = if is_dark {
        Color::from_rgba(0.115, 0.12, 0.135, 0.94)
    } else {
        Color::from_rgba(0.985, 0.988, 0.996, 0.96)
    };
    let border_color = if is_dark {
        Color::from_rgba(1.0, 1.0, 1.0, 0.14)
    } else {
        Color::from_rgba(0.0, 0.0, 0.0, 0.10)
    };

    container::Style {
        text_color: Some(cosmic.on_bg_color().into()),
        background: Some(background.into()),
        border: Border {
            radius: 16.0.into(),
            width: 1.0,
            color: border_color,
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, if is_dark { 0.42 } else { 0.16 }),
            offset: Vector::new(0.0, 10.0),
            blur_radius: 28.0,
        },
        icon_color: Some(cosmic.on_bg_color().into()),
        snap: true,
    }
}

fn seamless_search_appearance(theme: &cosmic::Theme) -> cosmic::widget::text_input::Appearance {
    let cosmic = theme.cosmic();
    let is_dark = theme.theme_type.is_dark();
    let fg: Color = if is_dark {
        Color::from_rgba(0.96, 0.97, 0.99, 1.0)
    } else {
        Color::from_rgba(0.08, 0.09, 0.11, 1.0)
    };
    let placeholder = Color { a: 0.42, ..fg };
    let icon_color = Color { a: 0.56, ..fg };

    cosmic::widget::text_input::Appearance {
        background: cosmic::iced::Background::Color(Color::TRANSPARENT),
        border_radius: 0.0.into(),
        border_offset: None,
        border_width: 0.0,
        border_color: Color::TRANSPARENT,
        label_color: fg,
        placeholder_color: placeholder,
        selected_text_color: cosmic.on_accent_color().into(),
        icon_color: Some(icon_color),
        text_color: Some(fg),
        selected_fill: cosmic.accent_color().into(),
    }
}

fn snippet_card_appearance(theme: &cosmic::Theme) -> container::Style {
    let cosmic = theme.cosmic();
    let is_dark = theme.theme_type.is_dark();
    container::Style {
        text_color: Some(cosmic.on_bg_color().into()),
        background: Some(
            if is_dark {
                Color::from_rgba(1.0, 1.0, 1.0, 0.05)
            } else {
                Color::from_rgba(0.0, 0.0, 0.0, 0.035)
            }
            .into(),
        ),
        border: Border {
            radius: 10.0.into(),
            width: 1.0,
            color: hairline(cosmic, if is_dark { 0.08 } else { 0.06 }),
        },
        shadow: Shadow::default(),
        icon_color: Some(cosmic.on_bg_color().into()),
        snap: true,
    }
}

fn hairline_rule_appearance(theme: &cosmic::Theme) -> container::Style {
    let cosmic = theme.cosmic();
    let is_dark = theme.theme_type.is_dark();
    container::Style {
        text_color: None,
        background: Some(hairline(cosmic, if is_dark { 0.10 } else { 0.08 }).into()),
        border: Border::default(),
        shadow: Shadow::default(),
        icon_color: None,
        snap: true,
    }
}

fn spotlight_pill_appearance(theme: &cosmic::Theme) -> cosmic::widget::text_input::Appearance {
    let cosmic = theme.cosmic();
    let is_dark = theme.theme_type.is_dark();

    let (base, fill_alpha, border_alpha, fg) = if is_dark {
        (0.16_f32, 0.58_f32, 0.18_f32, 1.0_f32)
    } else {
        (0.99_f32, 0.66_f32, 0.12_f32, 0.06_f32)
    };
    let fill_color = Color::from_rgba(base, base, base, fill_alpha);
    let fg_color = Color::from_rgba(fg, fg, fg, 1.0);
    let placeholder = Color {
        a: 0.55,
        ..fg_color
    };
    let icon_color = Color {
        a: 0.85,
        ..fg_color
    };
    let border_color = if is_dark {
        Color::from_rgba(1.0, 1.0, 1.0, border_alpha)
    } else {
        Color::from_rgba(0.0, 0.0, 0.0, border_alpha)
    };

    cosmic::widget::text_input::Appearance {
        background: cosmic::iced::Background::Color(fill_color),
        border_radius: cosmic.corner_radii.radius_xl.into(),
        border_offset: None,
        border_width: 1.0,
        border_color,
        label_color: fg_color,
        placeholder_color: placeholder,
        selected_text_color: cosmic.on_accent_color().into(),
        icon_color: Some(icon_color),
        text_color: Some(fg_color),
        selected_fill: cosmic.accent_color().into(),
    }
}

impl CosmicFlags for Args {
    type SubCommand = LauncherTasks;
    type Args = Vec<String>;

    fn action(&self) -> Option<&LauncherTasks> {
        self.subcommand.as_ref()
    }
}

pub fn run() -> cosmic::iced::Result {
    let args = argparse::parse();
    let settings = Settings::default()
        .antialiasing(true)
        .client_decorations(true)
        .debug(false)
        .default_text_size(16.0)
        .scale_factor(1.0)
        .no_main_window(true)
        .exit_on_close(false);
    if yuos_sdk::gui::is_gui_launch() {
        cosmic::app::run::<YuOsLauncher>(settings, args)
    } else {
        cosmic::app::run_single_instance::<YuOsLauncher>(settings, args)
    }
}

pub fn menu_button<'a, Message: Clone + 'a>(
    content: impl Into<Element<'a, Message>>,
) -> cosmic::widget::Button<'a, Message> {
    button::custom(content)
        .class(Button::AppletMenu)
        .padding(menu_control_padding())
        .width(Length::Fill)
}

pub fn menu_control_padding() -> Padding {
    let theme = cosmic::theme::active();
    let cosmic = theme.cosmic();
    [cosmic.space_xxs(), cosmic.space_m()].into()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SurfaceState {
    Visible,
    Hidden,
    WaitingToBeShown,
}

#[derive(Clone)]
pub struct YuOsLauncher {
    core: Core,
    input_value: String,
    surface_state: SurfaceState,
    surface_ready: bool,
    launcher_items: Vec<SearchResult>,
    launcher_item_icon_handles: Vec<Option<cosmic::widget::icon::Handle>>,
    home_dir: Option<PathBuf>,
    file_index: Arc<Vec<IndexedFile>>,
    file_results: Vec<FileHit>,
    content_results: Vec<ContentHit>,
    content_token: u64,
    is_content_loading: bool,
    preview_path: Option<PathBuf>,
    focused_preview: Option<FilePreview>,
    tx: Option<mpsc::Sender<launcher::Request>>,
    menu: Option<(u32, Vec<ContextOption>)>,
    cursor_position: Option<Point<f32>>,
    focused: usize,
    last_hide: Instant,
    alt_tab: bool,
    window_id: window::Id,
    queue: VecDeque<Message>,
    result_ids: Vec<Id>,
    overlap: HashMap<String, Rectangle>,
    margin: f32,
    height: f32,
    needs_clear: bool,
    hand_over: String,
    dummy_id: window::Id,
    ai_inline: AiInlineState,
    ai_token: u64,
    selected_filter: ResultFilter,
    is_loading: bool,
    width: f32,
}

#[derive(Debug, Clone)]
pub enum AiInlineState {
    Idle,
    Pending {
        token: u64,
        query: String,
    },
    Running {
        token: u64,
        query: String,
    },
    Done {
        query: String,
        answer: String,
    },
    Error {
        query: String,
        message: String,
    },
}

#[derive(Debug, Clone)]
pub enum Message {
    Noop,
    InputChanged(String),
    ClearInput,
    FilterSelected(ResultFilter),
    Backspace,
    TabPress,
    ShiftTabPress,
    CompleteFocusedId(Id),
    Activate(Option<usize>),
    FocusItem(usize),
    OpenPath(PathBuf),
    AskAi,
    Context(usize),
    MenuButton(u32, u32),
    CloseContextMenu,
    CursorMoved(Point<f32>),
    Hide,
    LauncherEvent(launcher::Event),
    FileIndexReady(Arc<Vec<IndexedFile>>),
    StartContentSearch(u64, String),
    ContentSearchDone(u64, Vec<ContentHit>),
    Layer(LayerEvent),
    KeyboardNav(keyboard_nav::Action),
    ActivationToken(Option<String>, String, String, GpuPreference, bool),
    AltTab,
    ShiftAltTab,
    Opened(Size, window::Id),
    AltRelease,
    Overlap(OverlapNotifyEvent),
    Surface(surface::Action),
    StartAiInline(u64, String),
    AiInlineDone(u64, String),
    AiInlineError(u64, String),
}

/// Extract the AI prompt from a launcher input value when the user has
/// prefixed it with `?` or fullwidth `？`. Returns `None` for non-AI
/// queries and for bare prefixes (`?` with no content).
fn ai_prompt(input: &str) -> Option<&str> {
    let trimmed = input.trim_start();
    let rest = trimmed
        .strip_prefix('?')
        .or_else(|| trimmed.strip_prefix('？'))?;
    let rest = rest.trim();
    if rest.is_empty() { None } else { Some(rest) }
}

fn clean_query_for_ai(input: &str) -> String {
    let trimmed = input.trim();
    trimmed
        .strip_prefix('?')
        .or_else(|| trimmed.strip_prefix('？'))
        .unwrap_or(trimmed)
        .trim()
        .to_string()
}

impl YuOsLauncher {
    fn request(&self, r: launcher::Request) {
        debug!("request: {:?}", r);
        if let Some(tx) = &self.tx {
            if let Err(e) = tx.blocking_send(r) {
                error!("tx: {e}");
            }
        } else {
            info!("tx not found");
        }
    }

    fn request_search(&self, query: String) {
        let request = match self.selected_filter.category() {
            Some(category) => launcher::Request::SearchCategory { query, category },
            None => launcher::Request::Search(query),
        };
        self.request(request);
    }

    fn show(&mut self) -> Task<Message> {
        self.surface_state = SurfaceState::Visible;
        self.surface_ready = false;
        self.needs_clear = true;

        let (anchor, exclusive_zone, size_limits) = if self.alt_tab {
            (
                Anchor::empty(),
                0,
                Limits::NONE
                    .min_width(1.0)
                    .min_height(1.0)
                    .max_width(PALETTE_WIDTH),
            )
        } else {
            // Full-screen transparent overlay so clicking anywhere outside the
            // floating card (desktop, panel, dock, or other windows) dismisses
            // the launcher, while the search bar stays fixed in place.
            (
                Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT,
                -1,
                Limits::NONE,
            )
        };

        Task::batch(vec![
            get_layer_surface(SctkLayerSurfaceSettings {
                id: self.window_id,
                keyboard_interactivity: KeyboardInteractivity::Exclusive,
                anchor,
                namespace: "launcher".into(),
                size: None,
                size_limits,
                exclusive_zone,
                margin: IcedMargin::default(),
                ..Default::default()
            }),
            overlap_notify(self.window_id, true),
        ])
    }

    fn hide(&mut self) -> Task<Message> {
        self.input_value.clear();
        self.focused = 0;
        self.alt_tab = false;
        self.selected_filter = ResultFilter::All;
        self.is_loading = false;
        self.is_content_loading = false;
        self.file_results.clear();
        self.content_results.clear();
        self.preview_path = None;
        self.focused_preview = None;
        self.ai_inline = AiInlineState::Idle;
        self.ai_token = self.ai_token.wrapping_add(1);
        self.content_token = self.content_token.wrapping_add(1);
        self.queue.clear();
        self.hand_over.clear();

        self.request(launcher::Request::Close);

        let mut tasks = Vec::new();

        if self.surface_state == SurfaceState::Visible {
            tasks.push(destroy_layer_surface(self.window_id));
            if self.menu.take().is_some() {
                tasks.push(commands::popup::destroy_popup(*MENU_ID));
            }
        }

        self.surface_state = SurfaceState::Hidden;
        self.surface_ready = false;

        if yuos_sdk::gui::is_gui_launch() {
            tasks.push(cosmic::iced::exit());
        }

        Task::batch(tasks)
    }

    fn activate_task(&mut self, command: LauncherTasks) -> Task<Message> {
        if self.surface_state == SurfaceState::Hidden {
            self.surface_state = SurfaceState::WaitingToBeShown;
        }

        match command {
            LauncherTasks::AltTab | LauncherTasks::ShiftAltTab => {
                let message = if matches!(command, LauncherTasks::AltTab) {
                    Message::AltTab
                } else {
                    Message::ShiftAltTab
                };
                if self.alt_tab {
                    return self.update(message);
                }
                self.alt_tab = true;
                self.is_loading = true;
                self.request(launcher::Request::Search(String::new()));
                self.queue.push_back(message);
            }
            LauncherTasks::Input { input } => {
                self.is_loading = true;
                self.request(launcher::Request::Search(String::new()));
                if let Some(input) = input {
                    self.hand_over.push_str(&input);
                }
            }
            LauncherTasks::Close => return self.update(Message::Hide),
        }
        Task::none()
    }

    fn app_result_indices(&self) -> Vec<usize> {
        let mut seen = HashSet::new();
        self.launcher_items
            .iter()
            .enumerate()
            .filter_map(|(index, item)| {
                if matches!(
                    item.category,
                    SearchResultCategory::Settings | SearchResultCategory::Recent
                ) {
                    return None;
                }
                seen.insert(result_identity(item)).then_some(index)
            })
            .collect()
    }

    fn settings_result_indices(&self) -> Vec<usize> {
        self.launcher_items
            .iter()
            .enumerate()
            .filter_map(|(index, item)| {
                (item.category == SearchResultCategory::Settings).then_some(index)
            })
            .collect()
    }

    fn display_items(&self) -> Vec<DisplayItem> {
        if self.input_value.trim().is_empty() || self.selected_filter == ResultFilter::Ai {
            return Vec::new();
        }
        match self.selected_filter {
            ResultFilter::All => {
                let mut items = Vec::new();
                for idx in self.app_result_indices().into_iter().take(ALL_APPS_LIMIT) {
                    items.push(DisplayItem::Launcher(idx));
                }
                for idx in self
                    .settings_result_indices()
                    .into_iter()
                    .take(ALL_SETTINGS_LIMIT)
                {
                    items.push(DisplayItem::Launcher(idx));
                }
                for idx in 0..self.file_results.len().min(ALL_FILES_LIMIT) {
                    items.push(DisplayItem::File(idx));
                }
                for idx in 0..self.content_results.len().min(ALL_CONTENT_LIMIT) {
                    items.push(DisplayItem::Content(idx));
                }
                items.push(DisplayItem::AskAi);
                items
            }
            ResultFilter::Apps => self
                .app_result_indices()
                .into_iter()
                .map(DisplayItem::Launcher)
                .collect(),
            ResultFilter::Settings => self
                .settings_result_indices()
                .into_iter()
                .map(DisplayItem::Launcher)
                .collect(),
            ResultFilter::Files => (0..self.file_results.len())
                .map(DisplayItem::File)
                .collect(),
            ResultFilter::Content => (0..self.content_results.len())
                .map(DisplayItem::Content)
                .collect(),
            ResultFilter::Commands | ResultFilter::Recent => {
                filtered_result_indices(&self.launcher_items, self.selected_filter)
                    .into_iter()
                    .map(DisplayItem::Launcher)
                    .collect()
            }
            ResultFilter::Ai => Vec::new(),
        }
    }

    fn ensure_result_ids(&mut self, needed: usize) {
        if self.result_ids.len() < needed {
            self.result_ids.extend(
                (self.result_ids.len()..needed)
                    .map(|id| Id::new(id.to_string()))
                    .collect::<Vec<_>>(),
            );
        }
    }

    fn clamp_focus_and_preview(&mut self) {
        let len = if self.alt_tab {
            self.launcher_items.len()
        } else {
            self.display_items().len()
        };
        self.ensure_result_ids(len);
        self.focused = if len == 0 {
            0
        } else {
            self.focused.min(len - 1)
        };
        self.refresh_focused_preview();
    }

    fn refresh_focused_preview(&mut self) {
        let next_path = self.display_items().get(self.focused).and_then(|item| match item {
            DisplayItem::File(idx) => self.file_results.get(*idx).map(|f| f.path.clone()),
            DisplayItem::Content(idx) => self.content_results.get(*idx).map(|c| c.path.clone()),
            _ => None,
        });
        if next_path == self.preview_path {
            return;
        }
        self.focused_preview = next_path
            .as_deref()
            .and_then(search::load_file_preview);
        self.preview_path = next_path;
    }

    fn focus_next(&mut self) {
        let visible_len = if self.alt_tab {
            self.launcher_items.len()
        } else {
            self.display_items().len()
        };
        if visible_len == 0 {
            return;
        }
        self.focused = (self.focused + 1) % visible_len;
        self.refresh_focused_preview();
    }

    fn focus_previous(&mut self) {
        let visible_len = if self.alt_tab {
            self.launcher_items.len()
        } else {
            self.display_items().len()
        };
        if visible_len == 0 {
            return;
        }
        self.focused = (self.focused + visible_len - 1) % visible_len;
        self.refresh_focused_preview();
    }

    fn visible_result_indices(&self) -> Vec<usize> {
        filtered_result_indices(&self.launcher_items, self.selected_filter)
    }

    fn source_index_for_visible(&self, visible_index: usize) -> Option<usize> {
        self.visible_result_indices().get(visible_index).copied()
    }

    fn schedule_ai_query(&mut self, prompt: String, delay_ms: u64) -> Task<Message> {
        let already_same = match &self.ai_inline {
            AiInlineState::Running { query, .. } | AiInlineState::Done { query, .. } => {
                query == &prompt
            }
            _ => false,
        };
        if already_same {
            return Task::none();
        }
        self.ai_token = self.ai_token.wrapping_add(1);
        let token = self.ai_token;
        self.ai_inline = AiInlineState::Pending {
            token,
            query: prompt.clone(),
        };
        if delay_ms == 0 {
            return cosmic::task::message(cosmic::Action::App(Message::StartAiInline(
                token, prompt,
            )));
        }
        cosmic::Task::perform(
            async move {
                tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                (token, prompt)
            },
            |(t, q)| cosmic::action::app(Message::StartAiInline(t, q)),
        )
    }

    fn handle_overlap(&mut self) {
        if matches!(self.surface_state, SurfaceState::Hidden) {
            return;
        }
        let mid_height = self.height / 2.;
        self.margin = 0.;

        for o in self.overlap.values() {
            if self.margin + mid_height < o.y
                || self.margin > o.y + o.height
                || mid_height < o.y + o.height / 2.0
            {
                continue;
            }
            self.margin = o.y + o.height;
        }
    }

    fn ai_inline_card(&self) -> Option<Element<'_, Message>> {
        let (body, is_error, is_loading) = match &self.ai_inline {
            AiInlineState::Idle => return None,
            AiInlineState::Pending { .. } | AiInlineState::Running { .. } => {
                (fl!("ai-card-thinking"), false, true)
            }
            AiInlineState::Done { answer, .. } => (answer.clone(), false, false),
            AiInlineState::Error { message, .. } => (message.clone(), true, false),
        };

        let header = row![
            yu_logo_icon(18.0, false),
            text::body(fl!("ai-card-title"))
                .size(14.5)
                .font(Font {
                    weight: font::Weight::Semibold,
                    ..Font::DEFAULT
                })
                .align_y(Vertical::Center)
                .class(if is_error {
                    theme::Text::Custom(|t| cosmic::iced::widget::text::Style {
                        color: Some(t.cosmic().destructive_color().into()),
                    })
                } else {
                    theme::Text::Custom(|t| cosmic::iced::widget::text::Style {
                        color: Some(t.cosmic().on_bg_color().into()),
                    })
                }),
        ]
        .align_y(Alignment::Center)
        .spacing(8);

        let content: Element<'_, Message> = if is_error || is_loading {
            text::body(body)
                .size(14.0)
                .align_x(Horizontal::Left)
                .align_y(Vertical::Top)
                .class(if is_error {
                    theme::Text::Custom(|t| cosmic::iced::widget::text::Style {
                        color: Some(t.cosmic().destructive_color().into()),
                    })
                } else {
                    theme::Text::Custom(|t| cosmic::iced::widget::text::Style {
                        color: Some(t.cosmic().on_bg_color().with_alpha(0.55).into()),
                    })
                })
                .into()
        } else {
            render_ai_answer(&body)
        };

        let body_area = container(
            scrollable(content)
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill);

        Some(
            container(
                column![header, body_area]
                    .spacing(12)
                    .width(Length::Fill)
                    .height(Length::Fill),
            )
            .padding([16, 18])
            .width(Length::Fill)
            .height(Length::Fill)
            .into(),
        )
    }

    fn filter_chip(&self, filter: ResultFilter) -> Element<'_, Message> {
        let selected = self.selected_filter == filter;
        button::custom(
            text::caption(filter.label())
                .align_y(Vertical::Center)
                .class(if selected {
                    theme::Text::Custom(|theme| cosmic::iced::widget::text::Style {
                        color: Some(theme.cosmic().on_accent_color().into()),
                    })
                } else {
                    theme::Text::Custom(|theme| cosmic::iced::widget::text::Style {
                        color: Some(theme.cosmic().on_bg_color().with_alpha(0.72).into()),
                    })
                }),
        )
        .on_press(Message::FilterSelected(filter))
        .padding([4, 9])
        .class(Button::Custom {
            active: Box::new(move |focused, theme| {
                let cosmic = theme.cosmic();
                let mut style = button::Catalog::active(
                    theme,
                    focused,
                    focused,
                    if selected {
                        &Button::Suggested
                    } else {
                        &Button::Text
                    },
                );
                style.border_radius = 999.0.into();
                style.outline_width = 0.0;
                if selected {
                    style.background = Some(cosmic.accent_color().into());
                } else {
                    style.background = None;
                }
                style
            }),
            hovered: Box::new(move |focused, theme| {
                let cosmic = theme.cosmic();
                let mut style = button::Catalog::hovered(
                    theme,
                    focused,
                    focused,
                    if selected {
                        &Button::Suggested
                    } else {
                        &Button::Text
                    },
                );
                style.border_radius = 999.0.into();
                style.outline_width = 0.0;
                if selected {
                    style.background = Some(cosmic.accent_color().into());
                } else {
                    style.background = Some(cosmic.on_bg_color().with_alpha(0.07).into());
                }
                style
            }),
            pressed: Box::new(move |focused, theme| {
                let cosmic = theme.cosmic();
                let mut style = button::Catalog::pressed(
                    theme,
                    focused,
                    focused,
                    if selected {
                        &Button::Suggested
                    } else {
                        &Button::Text
                    },
                );
                style.border_radius = 999.0.into();
                style.outline_width = 0.0;
                style
            }),
            disabled: Box::new(|theme| {
                let mut style = button::Catalog::disabled(theme, &Button::Text);
                style.border_radius = 999.0.into();
                style.outline_width = 0.0;
                style
            }),
        })
        .into()
    }

    fn section_header<'a>(&self, title: String) -> Element<'a, Message> {
        container(
            text::caption(title).class(theme::Text::Custom(|theme| {
                cosmic::iced::widget::text::Style {
                    color: Some(theme.cosmic().on_bg_color().with_alpha(0.48).into()),
                }
            })),
        )
        .padding(Padding {
            top: 8.0,
            right: 10.0,
            bottom: 3.0,
            left: 10.0,
        })
        .into()
    }

    fn list_row_button<'a>(
        &self,
        visible_index: usize,
        leading: Element<'a, Message>,
        title: String,
        subtitle: String,
        allow_context: bool,
    ) -> Element<'a, Message> {
        let is_focused = visible_index == self.focused;
        let active_theme = cosmic::theme::active();
        let cosmic_theme = active_theme.cosmic();
        let title_color: Color = if is_focused {
            cosmic_theme.on_accent_color().into()
        } else {
            cosmic_theme.on_bg_color().into()
        };
        let subtitle_color: Color = if is_focused {
            cosmic_theme.on_accent_color().with_alpha(0.80).into()
        } else {
            cosmic_theme.on_bg_color().with_alpha(0.56).into()
        };

        let mut text_col = Column::new().width(Length::Fill).spacing(1);
        text_col = text_col.push(
            text::body(title)
                .size(13.5)
                .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)))
                .class(theme::Text::Color(title_color)),
        );
        if !subtitle.trim().is_empty() {
            text_col = text_col.push(
                text::caption(subtitle)
                    .size(11.0)
                    .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)))
                    .class(theme::Text::Color(subtitle_color)),
            );
        }

        let btn_content = row![leading, text_col]
            .spacing(8)
            .align_y(Alignment::Center);

        let mut btn = button::custom(btn_content)
            .width(Length::Fill)
            .on_press(Message::Activate(Some(visible_index)))
            .padding([5, 8])
            .class(Button::Custom {
                active: Box::new(move |focused, theme| {
                    let selected = is_focused || focused;
                    let cosmic = theme.cosmic();
                    let mut style =
                        button::Catalog::active(theme, selected, selected, &Button::Text);
                    if selected {
                        style.background = Some(cosmic.accent_color().into());
                        style.text_color = Some(cosmic.on_accent_color().into());
                    }
                    style.border_radius = 10.0.into();
                    style.outline_width = 0.0;
                    style
                }),
                hovered: Box::new(move |focused, theme| {
                    let selected = is_focused || focused;
                    let cosmic = theme.cosmic();
                    let mut style =
                        button::Catalog::hovered(theme, selected, selected, &Button::Text);
                    style.background = Some(if selected {
                        cosmic.accent_color().into()
                    } else {
                        cosmic.on_bg_color().with_alpha(0.06).into()
                    });
                    if selected {
                        style.text_color = Some(cosmic.on_accent_color().into());
                    }
                    style.border_radius = 10.0.into();
                    style.outline_width = 0.0;
                    style
                }),
                pressed: Box::new(move |focused, theme| {
                    let selected = is_focused || focused;
                    let cosmic = theme.cosmic();
                    let mut style =
                        button::Catalog::pressed(theme, selected, selected, &Button::Text);
                    if selected {
                        style.background = Some(cosmic.accent_color().into());
                        style.text_color = Some(cosmic.on_accent_color().into());
                    }
                    style.border_radius = 10.0.into();
                    style.outline_width = 0.0;
                    style
                }),
                disabled: Box::new(|theme| {
                    let mut style = button::Catalog::disabled(theme, &Button::Text);
                    style.border_radius = 10.0.into();
                    style.outline_width = 0.0;
                    style
                }),
            });

        if let Some(id) = self.result_ids.get(visible_index) {
            btn = btn.id(id.clone());
        }

        let area = mouse_area(btn).on_enter(Message::FocusItem(visible_index));
        if allow_context {
            area.on_right_release(Message::Context(visible_index)).into()
        } else {
            area.into()
        }
    }

    fn render_display_row(&self, item: DisplayItem, visible_index: usize) -> Element<'_, Message> {
        let is_focused = visible_index == self.focused;
        match item {
            DisplayItem::Launcher(source_index) => {
                let entry = &self.launcher_items[source_index];
                let (name, desc) = if entry.window.is_some() {
                    (&entry.description, &entry.name)
                } else {
                    (&entry.name, &entry.description)
                };
                let title = name.lines().next().unwrap_or("").to_string();
                let subtitle = desc.lines().next().unwrap_or("").to_string();
                let leading: Element<'_, Message> =
                    if let Some(Some(handle)) = self.launcher_item_icon_handles.get(source_index) {
                        icon(handle.clone())
                            .width(Length::Fixed(22.0))
                            .height(Length::Fixed(22.0))
                            .into()
                    } else {
                        let name = if entry.category == SearchResultCategory::Settings {
                            "preferences-system-symbolic"
                        } else {
                            "application-x-executable"
                        };
                        icon::from_name(name)
                            .size(18)
                            .icon()
                            .class(cosmic::theme::Svg::Custom(Rc::new(move |theme| {
                                cosmic::iced::widget::svg::Style {
                                    color: Some(if is_focused {
                                        theme.cosmic().on_accent_color().into()
                                    } else {
                                        theme.cosmic().on_bg_color().with_alpha(0.70).into()
                                    }),
                                }
                            })))
                            .into()
                    };
                self.list_row_button(visible_index, leading, title, subtitle, true)
            }
            DisplayItem::File(file_index) => {
                let hit = &self.file_results[file_index];
                let icon_name = if hit.is_dir {
                    "folder-symbolic"
                } else {
                    "text-x-generic-symbolic"
                };
                let leading: Element<'_, Message> = container(
                    icon::from_name(icon_name)
                        .size(18)
                        .icon()
                        .class(cosmic::theme::Svg::Custom(Rc::new(move |theme| {
                            cosmic::iced::widget::svg::Style {
                                color: Some(if is_focused {
                                    theme.cosmic().on_accent_color().into()
                                } else {
                                    theme.cosmic().on_bg_color().with_alpha(0.70).into()
                                }),
                            }
                        }))),
                )
                .width(Length::Fixed(22.0))
                .height(Length::Fixed(22.0))
                .center_x(Length::Fixed(22.0))
                .center_y(Length::Fixed(22.0))
                .into();
                self.list_row_button(
                    visible_index,
                    leading,
                    hit.name.clone(),
                    hit.parent_display.clone(),
                    false,
                )
            }
            DisplayItem::Content(content_index) => {
                let hit = &self.content_results[content_index];
                let leading: Element<'_, Message> = container(
                    icon::from_name("text-x-generic-symbolic")
                        .size(16)
                        .icon()
                        .class(cosmic::theme::Svg::Custom(Rc::new(move |theme| {
                            cosmic::iced::widget::svg::Style {
                                color: Some(if is_focused {
                                    theme.cosmic().on_accent_color().into()
                                } else {
                                    theme.cosmic().accent_color().into()
                                }),
                            }
                        }))),
                )
                .width(Length::Fixed(22.0))
                .height(Length::Fixed(22.0))
                .center_x(Length::Fixed(22.0))
                .center_y(Length::Fixed(22.0))
                .into();
                let subtitle = if !hit.snippet.is_empty() {
                    hit.snippet.clone()
                } else {
                    hit.parent_display.clone()
                };
                self.list_row_button(visible_index, leading, hit.name.clone(), subtitle, false)
            }
            DisplayItem::AskAi => {
                let query = clean_query_for_ai(&self.input_value);
                let leading: Element<'_, Message> = container(yu_logo_icon(17.0, is_focused))
                    .width(Length::Fixed(22.0))
                    .height(Length::Fixed(22.0))
                    .center_x(Length::Fixed(22.0))
                    .center_y(Length::Fixed(22.0))
                    .into();
                self.list_row_button(
                    visible_index,
                    leading,
                    fl!("ask-yu-ai", query = query),
                    String::new(),
                    false,
                )
            }
        }
    }

    fn primary_action_button<'a>(
        &self,
        label: String,
        message: Message,
    ) -> Element<'a, Message> {
        button::custom(
            text::caption(label)
                .align_x(Horizontal::Center)
                .align_y(Vertical::Center)
                .width(Length::Fill)
                .class(theme::Text::Custom(|theme| cosmic::iced::widget::text::Style {
                    color: Some(theme.cosmic().on_accent_color().into()),
                })),
        )
        .width(Length::Fill)
        .on_press(message)
        .padding([8, 12])
        .class(Button::Custom {
            active: Box::new(|focused, theme| {
                let cosmic = theme.cosmic();
                let mut style =
                    button::Catalog::active(theme, focused, focused, &Button::Suggested);
                style.background = Some(cosmic.accent_color().into());
                style.border_radius = 10.0.into();
                style.outline_width = 0.0;
                style
            }),
            hovered: Box::new(|focused, theme| {
                let cosmic = theme.cosmic();
                let mut style =
                    button::Catalog::hovered(theme, focused, focused, &Button::Suggested);
                style.background = Some(cosmic.accent_color().with_alpha(0.90).into());
                style.border_radius = 10.0.into();
                style.outline_width = 0.0;
                style
            }),
            pressed: Box::new(|focused, theme| {
                let mut style =
                    button::Catalog::pressed(theme, focused, focused, &Button::Suggested);
                style.border_radius = 10.0.into();
                style.outline_width = 0.0;
                style
            }),
            disabled: Box::new(|theme| button::Catalog::disabled(theme, &Button::Suggested)),
        })
        .into()
    }

    fn secondary_action_button<'a>(
        &self,
        label: String,
        message: Message,
    ) -> Element<'a, Message> {
        button::custom(
            text::caption(label)
                .align_x(Horizontal::Center)
                .align_y(Vertical::Center)
                .width(Length::Fill),
        )
        .width(Length::Fill)
        .on_press(message)
        .padding([8, 12])
        .class(Button::Custom {
            active: Box::new(|focused, theme| {
                let cosmic = theme.cosmic();
                let mut style = button::Catalog::active(theme, focused, focused, &Button::Text);
                style.background = Some(cosmic.on_bg_color().with_alpha(0.06).into());
                style.border_radius = 10.0.into();
                style.outline_width = 0.0;
                style
            }),
            hovered: Box::new(|focused, theme| {
                let cosmic = theme.cosmic();
                let mut style = button::Catalog::hovered(theme, focused, focused, &Button::Text);
                style.background = Some(cosmic.on_bg_color().with_alpha(0.11).into());
                style.border_radius = 10.0.into();
                style.outline_width = 0.0;
                style
            }),
            pressed: Box::new(|focused, theme| {
                let mut style = button::Catalog::pressed(theme, focused, focused, &Button::Text);
                style.border_radius = 10.0.into();
                style.outline_width = 0.0;
                style
            }),
            disabled: Box::new(|theme| button::Catalog::disabled(theme, &Button::Text)),
        })
        .into()
    }

    fn preview_pane(&self, items: &[DisplayItem]) -> Element<'_, Message> {
        let Some(&selected) = items.get(self.focused) else {
            return container(vertical_space().height(Length::Fill))
                .width(Length::FillPortion(9))
                .height(Length::Fill)
                .into();
        };

        let content: Element<'_, Message> = match selected {
            DisplayItem::Launcher(source_index) => {
                let entry = &self.launcher_items[source_index];
                let (name, desc) = if entry.window.is_some() {
                    (&entry.description, &entry.name)
                } else {
                    (&entry.name, &entry.description)
                };
                let hero_icon: Element<'_, Message> =
                    if let Some(Some(handle)) = self.launcher_item_icon_handles.get(source_index) {
                        icon(handle.clone())
                            .width(Length::Fixed(42.0))
                            .height(Length::Fixed(42.0))
                            .into()
                    } else {
                        let name = if entry.category == SearchResultCategory::Settings {
                            "preferences-system-symbolic"
                        } else {
                            "application-x-executable"
                        };
                        icon::from_name(name)
                            .size(36)
                            .icon()
                            .class(cosmic::theme::Svg::Custom(Rc::new(|theme| {
                                cosmic::iced::widget::svg::Style {
                                    color: Some(theme.cosmic().on_bg_color().with_alpha(0.75).into()),
                                }
                            })))
                            .into()
                    };

                let mut col = column![
                    container(hero_icon).center_x(Length::Fill),
                    text::body(name.lines().next().unwrap_or("").to_string())
                        .size(15.0)
                        .align_x(Horizontal::Center)
                        .width(Length::Fill),
                ]
                .spacing(8)
                .align_x(Alignment::Center)
                .width(Length::Fill);

                let desc_clean = desc.trim();
                if !desc_clean.is_empty() && desc_clean != name.trim() {
                    col = col.push(
                        text::caption(desc_clean.to_string())
                            .align_x(Horizontal::Center)
                            .width(Length::Fill)
                            .class(theme::Text::Custom(|theme| {
                                cosmic::iced::widget::text::Style {
                                    color: Some(
                                        theme.cosmic().on_bg_color().with_alpha(0.62).into(),
                                    ),
                                }
                            })),
                    );
                }

                column![
                    vertical_space().height(Length::Fixed(10.0)),
                    col,
                    vertical_space().height(Length::Fill),
                    self.primary_action_button(fl!("action-open"), Message::Activate(Some(self.focused))),
                ]
                .spacing(10)
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
            }
            DisplayItem::File(file_index) => {
                let hit = &self.file_results[file_index];
                let icon_name = if hit.is_dir {
                    "folder-symbolic"
                } else {
                    "text-x-generic-symbolic"
                };
                let mut col = column![
                    row![
                        icon::from_name(icon_name)
                            .size(28)
                            .icon()
                            .class(cosmic::theme::Svg::Custom(Rc::new(|theme| {
                                cosmic::iced::widget::svg::Style {
                                    color: Some(theme.cosmic().accent_color().into()),
                                }
                            }))),
                        column![
                            text::body(hit.name.clone())
                                .size(15.0)
                                .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(2))),
                            text::caption(hit.parent_display.clone())
                                .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)))
                                .class(theme::Text::Custom(|theme| {
                                    cosmic::iced::widget::text::Style {
                                        color: Some(
                                            theme.cosmic().on_bg_color().with_alpha(0.55).into(),
                                        ),
                                    }
                                })),
                        ]
                        .spacing(2)
                        .width(Length::Fill),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center)
                    .width(Length::Fill),
                ]
                .spacing(10)
                .width(Length::Fill);

                if let Some(preview) = &self.focused_preview {
                    let meta = if preview.modified_label.is_empty() {
                        preview.size_label.clone()
                    } else {
                        format!("{} · {}", preview.size_label, preview.modified_label)
                    };
                    col = col.push(text::caption(meta).class(theme::Text::Custom(|theme| {
                        cosmic::iced::widget::text::Style {
                            color: Some(theme.cosmic().on_bg_color().with_alpha(0.52).into()),
                        }
                    })));

                    if let Some(excerpt) = &preview.excerpt {
                        col = col.push(
                            container(
                                scrollable(text::caption(excerpt.clone()).size(11.5))
                                    .width(Length::Fill)
                                    .height(Length::Fill),
                            )
                            .padding(10)
                            .width(Length::Fill)
                            .height(Length::Fill)
                            .class(Container::custom(snippet_card_appearance)),
                        );
                    } else {
                        col = col.push(vertical_space().height(Length::Fill));
                    }
                } else {
                    col = col.push(vertical_space().height(Length::Fill));
                }

                let mut actions = column![
                    self.primary_action_button(fl!("action-open"), Message::OpenPath(hit.path.clone())),
                ]
                .spacing(6)
                .width(Length::Fill);
                if let Some(parent) = hit.path.parent()
                    && !hit.is_dir
                {
                    actions = actions.push(self.secondary_action_button(
                        fl!("action-open-folder"),
                        Message::OpenPath(parent.to_path_buf()),
                    ));
                }

                col.push(actions).height(Length::Fill).into()
            }
            DisplayItem::Content(content_index) => {
                let hit = &self.content_results[content_index];
                let location = match hit.line_number {
                    Some(line) => format!("{}  :{}", hit.parent_display, line),
                    None => hit.parent_display.clone(),
                };
                let mut col = column![
                    row![
                        icon::from_name("text-x-generic-symbolic")
                            .size(26)
                            .icon()
                            .class(cosmic::theme::Svg::Custom(Rc::new(|theme| {
                                cosmic::iced::widget::svg::Style {
                                    color: Some(theme.cosmic().accent_color().into()),
                                }
                            }))),
                        column![
                            text::body(hit.name.clone())
                                .size(15.0)
                                .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(2))),
                            text::caption(location)
                                .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)))
                                .class(theme::Text::Custom(|theme| {
                                    cosmic::iced::widget::text::Style {
                                        color: Some(
                                            theme.cosmic().on_bg_color().with_alpha(0.55).into(),
                                        ),
                                    }
                                })),
                        ]
                        .spacing(2)
                        .width(Length::Fill),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center)
                    .width(Length::Fill),
                ]
                .spacing(10)
                .width(Length::Fill);

                let snippet_text = if !hit.snippet.is_empty() {
                    Some(hit.snippet.clone())
                } else {
                    self.focused_preview
                        .as_ref()
                        .and_then(|p| p.excerpt.clone())
                };
                if let Some(snippet) = snippet_text {
                    col = col.push(
                        container(
                            scrollable(text::body(snippet).size(12.5))
                                .width(Length::Fill)
                                .height(Length::Fill),
                        )
                        .padding(12)
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .class(Container::custom(snippet_card_appearance)),
                    );
                } else {
                    col = col.push(vertical_space().height(Length::Fill));
                }

                let mut actions = column![
                    self.primary_action_button(fl!("action-open"), Message::OpenPath(hit.path.clone())),
                ]
                .spacing(6)
                .width(Length::Fill);
                if let Some(parent) = hit.path.parent() {
                    actions = actions.push(self.secondary_action_button(
                        fl!("action-open-folder"),
                        Message::OpenPath(parent.to_path_buf()),
                    ));
                }

                col.push(actions).height(Length::Fill).into()
            }
            DisplayItem::AskAi => {
                let query = clean_query_for_ai(&self.input_value);
                column![
                    vertical_space().height(Length::Fixed(20.0)),
                    container(yu_logo_icon(34.0, false)).center_x(Length::Fill),
                    text::body(fl!("ai-card-title"))
                        .size(15.0)
                        .font(Font {
                            weight: font::Weight::Semibold,
                            ..Font::DEFAULT
                        })
                        .align_x(Horizontal::Center)
                        .width(Length::Fill),
                    text::body(query)
                        .align_x(Horizontal::Center)
                        .width(Length::Fill)
                        .class(theme::Text::Custom(|theme| cosmic::iced::widget::text::Style {
                            color: Some(theme.cosmic().on_bg_color().with_alpha(0.66).into()),
                        })),
                    vertical_space().height(Length::Fill),
                    self.primary_action_button(
                        fl!("category-ai"),
                        Message::FilterSelected(ResultFilter::Ai),
                    ),
                ]
                .spacing(10)
                .align_x(Alignment::Center)
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
            }
        };

        container(content)
            .width(Length::FillPortion(9))
            .height(Length::Fill)
            .padding([12, 12])
            .into()
    }

    fn launcher_palette(&self) -> Element<'_, Message> {
        let has_query = !self.input_value.trim().is_empty();

        let search_icon = container(
            icon::from_name("system-search-symbolic")
                .size(17)
                .icon()
                .class(cosmic::theme::Svg::Custom(Rc::new(|theme| {
                    cosmic::iced::widget::svg::Style {
                        color: Some(theme.cosmic().on_bg_color().with_alpha(0.55).into()),
                    }
                }))),
        )
        .padding(Padding {
            top: 0.0,
            right: 2.0,
            bottom: 0.0,
            left: 14.0,
        });

        let mut search = text_input::text_input(fl!("type-to-search"), &self.input_value)
            .on_input(Message::InputChanged)
            .on_paste(Message::InputChanged)
            .on_submit(|_| Message::Activate(None))
            .on_tab(Message::Noop)
            .size(16.0)
            .padding(Padding {
                top: 11.0,
                right: 10.0,
                bottom: 11.0,
                left: 6.0,
            })
            .leading_icon(search_icon.into())
            .style(cosmic::theme::TextInput::Custom {
                active: Box::new(seamless_search_appearance),
                error: Box::new(seamless_search_appearance),
                hovered: Box::new(seamless_search_appearance),
                focused: Box::new(seamless_search_appearance),
                disabled: Box::new(seamless_search_appearance),
            })
            .width(Length::Fill)
            .id(INPUT_ID.clone())
            .always_active();

        if has_query {
            let clear_btn = container(
                button::custom(
                    icon::from_name("window-close-symbolic")
                        .size(13)
                        .icon()
                        .class(cosmic::theme::Svg::Custom(Rc::new(|theme| {
                            cosmic::iced::widget::svg::Style {
                                color: Some(theme.cosmic().on_bg_color().with_alpha(0.50).into()),
                            }
                        }))),
                )
                .on_press(Message::ClearInput)
                .padding(5)
                .class(Button::Custom {
                    active: Box::new(|focused, theme| {
                        let mut style =
                            button::Catalog::active(theme, focused, focused, &Button::Text);
                        style.border_radius = 999.0.into();
                        style.outline_width = 0.0;
                        style
                    }),
                    hovered: Box::new(|focused, theme| {
                        let cosmic = theme.cosmic();
                        let mut style =
                            button::Catalog::hovered(theme, focused, focused, &Button::Text);
                        style.background = Some(cosmic.on_bg_color().with_alpha(0.08).into());
                        style.border_radius = 999.0.into();
                        style.outline_width = 0.0;
                        style
                    }),
                    pressed: Box::new(|focused, theme| {
                        let mut style =
                            button::Catalog::pressed(theme, focused, focused, &Button::Text);
                        style.border_radius = 999.0.into();
                        style.outline_width = 0.0;
                        style
                    }),
                    disabled: Box::new(|theme| button::Catalog::disabled(theme, &Button::Text)),
                }),
            )
            .padding(Padding {
                top: 0.0,
                right: 8.0,
                bottom: 0.0,
                left: 0.0,
            });

            search = search.trailing_icon(clear_btn.into());
        }

        let search_row = container(search)
            .width(Length::Fill)
            .height(Length::Fixed(SEARCH_BAR_HEIGHT))
            .center_y(Length::Fixed(SEARCH_BAR_HEIGHT));

        let top_offset = if self.height < 640.0 {
            (self.height * 0.22).clamp(64.0, TOP_OFFSET)
        } else {
            TOP_OFFSET
        };
        let expanded_height = EXPANDED_HEIGHT.min((self.height - top_offset - 24.0).max(200.0));
        let card_height = if has_query {
            expanded_height
        } else {
            SEARCH_BAR_HEIGHT
        };

        let card: Element<'_, Message> = if !has_query {
            container(id_container(search_row, MAIN_ID.clone()))
                .width(Length::Fixed(PALETTE_WIDTH))
                .height(Length::Fixed(SEARCH_BAR_HEIGHT))
                .class(Container::custom(surface_card_appearance))
                .into()
        } else {
            let tabs = container(
                row(ResultFilter::TABS.map(|filter| self.filter_chip(filter)))
                    .spacing(3)
                    .align_y(Alignment::Center),
            )
            .padding([6, 12])
            .width(Length::Fill);

            let h_rule = || {
                container(horizontal_space().width(Length::Fill))
                    .width(Length::Fill)
                    .height(Length::Fixed(1.0))
                    .class(Container::custom(hairline_rule_appearance))
            };

            let body: Element<'_, Message> = if self.selected_filter == ResultFilter::Ai {
                self.ai_inline_card().unwrap_or_else(|| {
                    container(vertical_space().height(Length::Fill))
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .into()
                })
            } else {
                let items = self.display_items();
                let mut list_col = Column::new().spacing(2).width(Length::Fill);

                if self.selected_filter == ResultFilter::All {
                    let mut idx = 0usize;
                    let apps = self.app_result_indices();
                    let apps_take = apps.len().min(ALL_APPS_LIMIT);
                    if apps_take > 0 {
                        list_col = list_col.push(self.section_header(fl!("section-apps")));
                        for _ in 0..apps_take {
                            list_col = list_col.push(self.render_display_row(items[idx], idx));
                            idx += 1;
                        }
                    }

                    let settings = self.settings_result_indices();
                    let settings_take = settings.len().min(ALL_SETTINGS_LIMIT);
                    if settings_take > 0 {
                        list_col = list_col.push(self.section_header(fl!("section-settings")));
                        for _ in 0..settings_take {
                            list_col = list_col.push(self.render_display_row(items[idx], idx));
                            idx += 1;
                        }
                    }

                    let files_take = self.file_results.len().min(ALL_FILES_LIMIT);
                    if files_take > 0 {
                        list_col = list_col.push(self.section_header(fl!("section-files")));
                        for _ in 0..files_take {
                            list_col = list_col.push(self.render_display_row(items[idx], idx));
                            idx += 1;
                        }
                    }

                    let content_take = self.content_results.len().min(ALL_CONTENT_LIMIT);
                    if content_take > 0 {
                        list_col = list_col.push(self.section_header(fl!("section-content")));
                        for _ in 0..content_take {
                            list_col = list_col.push(self.render_display_row(items[idx], idx));
                            idx += 1;
                        }
                    }

                    if idx == 0 && (self.is_loading || self.is_content_loading) {
                        list_col = list_col.push(
                            container(text::caption(fl!("state-searching")).class(
                                theme::Text::Custom(|theme| cosmic::iced::widget::text::Style {
                                    color: Some(
                                        theme.cosmic().on_bg_color().with_alpha(0.50).into(),
                                    ),
                                }),
                            ))
                            .padding([10, 10]),
                        );
                    }

                    if idx < items.len() {
                        if idx > 0 {
                            list_col = list_col.push(vertical_space().height(Length::Fixed(4.0)));
                        }
                        list_col = list_col.push(self.render_display_row(items[idx], idx));
                    }
                } else if items.is_empty() {
                    let msg = if (self.selected_filter == ResultFilter::Content
                        && self.is_content_loading)
                        || (matches!(
                            self.selected_filter,
                            ResultFilter::Apps | ResultFilter::Settings
                        ) && self.is_loading)
                    {
                        fl!("state-searching")
                    } else {
                        fl!("state-no-results")
                    };
                    list_col = list_col.push(
                        container(text::caption(msg).class(theme::Text::Custom(|theme| {
                            cosmic::iced::widget::text::Style {
                                color: Some(theme.cosmic().on_bg_color().with_alpha(0.50).into()),
                            }
                        })))
                        .padding([20, 10])
                        .center_x(Length::Fill),
                    );
                } else {
                    for (idx, item) in items.iter().copied().enumerate() {
                        list_col = list_col.push(self.render_display_row(item, idx));
                    }
                }

                let left_pane = container(
                    scrollable(container(list_col).padding([4, 6]).width(Length::Fill))
                        .id(SCROLLABLE.clone())
                        .width(Length::Fill)
                        .height(Length::Fill),
                )
                .width(Length::FillPortion(12))
                .height(Length::Fill);

                let v_rule = container(vertical_space().height(Length::Fill))
                    .width(Length::Fixed(1.0))
                    .height(Length::Fill)
                    .class(Container::custom(hairline_rule_appearance));

                let right_pane = self.preview_pane(&items);

                row![left_pane, v_rule, right_pane]
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into()
            };

            let expanded = column![search_row, h_rule(), tabs, h_rule(), body]
                .width(Length::Fill)
                .height(Length::Fill);

            container(id_container(expanded, MAIN_ID.clone()))
                .width(Length::Fixed(PALETTE_WIDTH))
                .height(Length::Fixed(expanded_height))
                .class(Container::custom(surface_card_appearance))
                .into()
        };

        let dismiss_zone = || {
            mouse_area(
                vertical_space()
                    .width(Length::Fill)
                    .height(Length::Fill),
            )
            .on_press(Message::Hide)
            .on_right_press(Message::Hide)
        };

        let top_backdrop = container(dismiss_zone())
            .width(Length::Fill)
            .height(Length::Fixed(top_offset));
        let left_backdrop = container(dismiss_zone())
            .width(Length::Fill)
            .height(Length::Fixed(card_height));
        let right_backdrop = container(dismiss_zone())
            .width(Length::Fill)
            .height(Length::Fixed(card_height));
        let middle_row = row![left_backdrop, card, right_backdrop]
            .width(Length::Fill)
            .height(Length::Fixed(card_height));
        let bottom_backdrop = container(dismiss_zone())
            .width(Length::Fill)
            .height(Length::Fill);

        let overlay = column![top_backdrop, middle_row, bottom_backdrop]
            .width(Length::Fill)
            .height(Length::Fill);

        if self.menu.is_some() {
            Element::from(
                mouse_area(overlay)
                    .on_release(Message::CloseContextMenu)
                    .on_right_release(Message::CloseContextMenu),
            )
        } else {
            overlay.into()
        }
    }
}

async fn launch(
    token: Option<String>,
    app_id: String,
    exec: String,
    gpu: GpuPreference,
    terminal: bool,
) {
    let mut envs = Vec::new();
    if let Some(token) = token {
        envs.push(("XDG_ACTIVATION_TOKEN".to_string(), token.clone()));
        envs.push(("DESKTOP_STARTUP_ID".to_string(), token));
    }

    if let Some(gpu_envs) = try_get_gpu_envs(gpu).await {
        envs.extend(gpu_envs);
    }

    cosmic::desktop::spawn_desktop_exec(exec, envs, Some(&app_id), terminal).await;
}

async fn try_get_gpu_envs(gpu: GpuPreference) -> Option<HashMap<String, String>> {
    let connection = zbus::Connection::system().await.ok()?;
    let proxy = switcheroo_control::SwitcherooControlProxy::new(&connection)
        .await
        .ok()?;
    let gpus = proxy.get_gpus().await.ok()?;
    match gpu {
        GpuPreference::Default => gpus.into_iter().find(|gpu| gpu.default),
        GpuPreference::NonDefault => gpus.into_iter().find(|gpu| !gpu.default),
        GpuPreference::SpecificIdx(idx) => gpus.into_iter().nth(idx as usize),
    }
    .map(|gpu| gpu.environment)
}

impl cosmic::Application for YuOsLauncher {
    type Message = Message;
    type Executor = cosmic::executor::single::Executor;
    type Flags = Args;
    const APP_ID: &'static str = "com.yuos.Launcher";

    fn init(mut core: Core, flags: Args) -> (Self, Task<Message>) {
        let dummy_id = window::Id::unique();

        core.set_keyboard_nav(false);
        let home_dir = search::owner_home();
        let index_task = match home_dir.clone() {
            Some(home) => cosmic::Task::perform(
                async move {
                    let entries = tokio::task::spawn_blocking(move || search::build_file_index(&home))
                        .await
                        .unwrap_or_default();
                    Arc::new(entries)
                },
                |index| cosmic::action::app(Message::FileIndexReady(index)),
            ),
            None => Task::none(),
        };

        let mut app = YuOsLauncher {
            core,
            input_value: String::new(),
            surface_state: SurfaceState::Hidden,
            surface_ready: false,
            launcher_items: Vec::new(),
            launcher_item_icon_handles: Vec::new(),
            home_dir,
            file_index: Arc::new(Vec::new()),
            file_results: Vec::new(),
            content_results: Vec::new(),
            content_token: 0,
            is_content_loading: false,
            preview_path: None,
            focused_preview: None,
            tx: None,
            menu: None,
            cursor_position: None,
            focused: 0,
            last_hide: Instant::now(),
            alt_tab: false,
            window_id: SurfaceId::unique(),
            queue: VecDeque::new(),
            result_ids: (0..24)
                .map(|id| Id::new(id.to_string()))
                .collect::<Vec<_>>(),
            margin: 0.,
            overlap: HashMap::new(),
            height: 900.,
            needs_clear: false,
            hand_over: String::default(),
            dummy_id,
            ai_inline: AiInlineState::Idle,
            ai_token: 0,
            selected_filter: ResultFilter::All,
            is_loading: false,
            width: 1440.,
        };
        let task = if yuos_sdk::gui::is_gui_launch() {
            if matches!(flags.subcommand, Some(LauncherTasks::Close)) {
                return (app, cosmic::iced::exit());
            }
            let activation = flags.subcommand.map(|command| app.activate_task(command));
            let show = app.show();
            Task::batch(
                activation
                    .into_iter()
                    .chain([show, index_task]),
            )
        } else {
            Task::batch([
                get_layer_surface(SctkLayerSurfaceSettings {
                    id: dummy_id,
                    layer: wlr_layer::Layer::Bottom,
                    keyboard_interactivity: wlr_layer::KeyboardInteractivity::None,
                    input_zone: Some(Vec::new()),
                    anchor: wlr_layer::Anchor::empty(),
                    output: cosmic::iced::runtime::platform_specific::wayland::layer_surface::IcedOutput::Active,
                    namespace: "yuos_launcher_dummy".into(),
                    margin: IcedMargin::default(),
                    size: Some((Some(6), Some(6))),
                    exclusive_zone: -1,
                    size_limits: Limits::NONE,
                }),
                index_task,
            ])
        };
        (app, task)
    }

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    #[allow(clippy::too_many_lines)]
    fn update(&mut self, message: Message) -> Task<Self::Message> {
        match message {
            Message::Noop => {}
            Message::ClearInput => {
                return self.update(Message::InputChanged(String::new()));
            }
            Message::InputChanged(value) => {
                self.input_value.clone_from(&value);
                let trimmed = self.input_value.trim().to_string();

                if trimmed.is_empty() {
                    self.selected_filter = ResultFilter::All;
                    self.file_results.clear();
                    self.content_results.clear();
                    self.focused = 0;
                    self.preview_path = None;
                    self.focused_preview = None;
                    self.is_loading = false;
                    self.is_content_loading = false;
                    self.content_token = self.content_token.wrapping_add(1);
                    self.ai_token = self.ai_token.wrapping_add(1);
                    self.ai_inline = AiInlineState::Idle;
                    return Task::none();
                }

                if trimmed == "?" || trimmed == "？" {
                    self.selected_filter = ResultFilter::Ai;
                    self.is_loading = false;
                    self.is_content_loading = false;
                    self.content_token = self.content_token.wrapping_add(1);
                    self.ai_token = self.ai_token.wrapping_add(1);
                    self.ai_inline = AiInlineState::Idle;
                    self.file_results.clear();
                    self.content_results.clear();
                    self.focused = 0;
                    return Task::none();
                }

                if let Some(prompt) = ai_prompt(&value) {
                    let prompt = prompt.to_string();
                    self.selected_filter = ResultFilter::Ai;
                    self.is_loading = false;
                    self.is_content_loading = false;
                    self.content_token = self.content_token.wrapping_add(1);
                    self.file_results.clear();
                    self.content_results.clear();
                    self.focused = 0;
                    return self.schedule_ai_query(prompt, 500);
                }

                if self.selected_filter == ResultFilter::Ai {
                    self.file_results = search::search_files(
                        &self.file_index,
                        self.home_dir.as_deref(),
                        &trimmed,
                        20,
                    );
                    self.request(launcher::Request::Search(trimmed.clone()));
                    return self.schedule_ai_query(trimmed, 500);
                }

                if !matches!(self.ai_inline, AiInlineState::Idle) {
                    self.ai_inline = AiInlineState::Idle;
                    self.ai_token = self.ai_token.wrapping_add(1);
                }

                // Instant in-memory filename search.
                self.file_results = search::search_files(
                    &self.file_index,
                    self.home_dir.as_deref(),
                    &trimmed,
                    20,
                );

                // Keep prior app/settings results until pop-launcher responds.
                self.is_loading = true;
                self.request(launcher::Request::Search(trimmed.clone()));

                // Debounced async file-content search (Recoll + text grep).
                self.content_token = self.content_token.wrapping_add(1);
                let content_task = if trimmed.chars().count() >= 2 {
                    let token = self.content_token;
                    let query = trimmed;
                    self.is_content_loading = true;
                    cosmic::Task::perform(
                        async move {
                            tokio::time::sleep(Duration::from_millis(140)).await;
                            (token, query)
                        },
                        |(t, q)| cosmic::action::app(Message::StartContentSearch(t, q)),
                    )
                } else {
                    self.content_results.clear();
                    self.is_content_loading = false;
                    Task::none()
                };

                self.focused = 0;
                self.clamp_focus_and_preview();
                return content_task;
            }
            Message::FileIndexReady(index) => {
                self.file_index = index;
                let trimmed = self.input_value.trim().to_string();
                if !trimmed.is_empty() && ai_prompt(&self.input_value).is_none() {
                    self.file_results = search::search_files(
                        &self.file_index,
                        self.home_dir.as_deref(),
                        &trimmed,
                        20,
                    );
                    self.clamp_focus_and_preview();
                    if self.content_results.is_empty() && trimmed.chars().count() >= 2 {
                        self.content_token = self.content_token.wrapping_add(1);
                        let token = self.content_token;
                        self.is_content_loading = true;
                        return cosmic::task::message(cosmic::Action::App(
                            Message::StartContentSearch(token, trimmed),
                        ));
                    }
                }
            }
            Message::StartContentSearch(token, query) => {
                if token != self.content_token {
                    return Task::none();
                }
                let home = self.home_dir.clone();
                let index = self.file_index.clone();
                return cosmic::Task::perform(
                    async move {
                        let hits = search::search_file_contents(home, index, query, 15).await;
                        (token, hits)
                    },
                    |(t, hits)| cosmic::action::app(Message::ContentSearchDone(t, hits)),
                );
            }
            Message::ContentSearchDone(token, hits) => {
                if token != self.content_token {
                    return Task::none();
                }
                self.content_results = hits;
                self.is_content_loading = false;
                self.clamp_focus_and_preview();
            }
            Message::FilterSelected(filter) => {
                self.selected_filter = filter;
                self.focused = 0;
                self.clamp_focus_and_preview();
                if filter == ResultFilter::Ai {
                    let query = clean_query_for_ai(&self.input_value);
                    if !query.is_empty() {
                        return self.schedule_ai_query(query, 0);
                    }
                }
            }
            Message::Backspace => {
                let mut next = self.input_value.clone();
                next.pop();
                return self.update(Message::InputChanged(next));
            }
            Message::TabPress if !self.alt_tab => {
                if !self.input_value.trim().is_empty() {
                    let next = self.selected_filter.next_tab();
                    return self.update(Message::FilterSelected(next));
                }
            }
            Message::ShiftTabPress if !self.alt_tab => {
                if !self.input_value.trim().is_empty() {
                    let prev = self.selected_filter.prev_tab();
                    return self.update(Message::FilterSelected(prev));
                }
            }
            Message::TabPress | Message::ShiftTabPress => {}
            Message::CompleteFocusedId(id) => {
                let i = self
                    .result_ids
                    .iter()
                    .position(|res_id| res_id == &id)
                    .unwrap_or_default();

                if let Some(id) = self
                    .source_index_for_visible(i)
                    .and_then(|index| self.launcher_items.get(index))
                    .map(|result| result.id)
                {
                    self.request(launcher::Request::Complete(id));
                }
            }
            Message::FocusItem(index) => {
                if self.focused != index {
                    self.focused = index;
                    self.clamp_focus_and_preview();
                }
            }
            Message::OpenPath(path) => {
                search::open_path(&path);
                return self.hide();
            }
            Message::Activate(i) => {
                let visible_index = i.unwrap_or(self.focused);
                if self.alt_tab {
                    if let Some(item) = self.launcher_items.get(visible_index) {
                        self.request(launcher::Request::Activate(item.id));
                    } else if i.is_none() {
                        return self.hide();
                    }
                    return Task::none();
                }

                if self.input_value.trim().is_empty() {
                    return Task::none();
                }

                if self.selected_filter == ResultFilter::Ai {
                    match self.ai_inline.clone() {
                        AiInlineState::Pending { token, query } => {
                            return self.update(Message::StartAiInline(token, query));
                        }
                        AiInlineState::Error { .. } | AiInlineState::Idle => {
                            let query = clean_query_for_ai(&self.input_value);
                            if !query.is_empty() {
                                return self.schedule_ai_query(query, 0);
                            }
                        }
                        AiInlineState::Running { .. } | AiInlineState::Done { .. } => {}
                    }
                    return Task::none();
                }

                let items = self.display_items();
                match items.get(visible_index).copied() {
                    Some(DisplayItem::Launcher(src)) => {
                        if let Some(item) = self.launcher_items.get(src) {
                            self.request(launcher::Request::Activate(item.id));
                        }
                    }
                    Some(DisplayItem::File(idx)) => {
                        if let Some(hit) = self.file_results.get(idx) {
                            search::open_path(&hit.path);
                            return self.hide();
                        }
                    }
                    Some(DisplayItem::Content(idx)) => {
                        if let Some(hit) = self.content_results.get(idx) {
                            search::open_path(&hit.path);
                            return self.hide();
                        }
                    }
                    Some(DisplayItem::AskAi) => {
                        return self.update(Message::FilterSelected(ResultFilter::Ai));
                    }
                    None => {
                        if i.is_none() {
                            return self.update(Message::FilterSelected(ResultFilter::Ai));
                        }
                    }
                }
            }
            Message::AskAi => {
                let query = clean_query_for_ai(&self.input_value);
                if !query.is_empty()
                    && let Err(err) = crate::yuos_glue::ask_yu(&query)
                {
                    error!("failed to launch Ask Yu OS overlay: {err}");
                }
                return self.hide();
            }
            Message::Context(i) => {
                if self.menu.take().is_some() {
                    return commands::popup::destroy_popup(*MENU_ID);
                }

                let src = if self.alt_tab {
                    Some(i)
                } else {
                    match self.display_items().get(i).copied() {
                        Some(DisplayItem::Launcher(src)) => Some(src),
                        _ => None,
                    }
                };
                if let Some(item) = src.and_then(|index| self.launcher_items.get(index)) {
                    self.request(launcher::Request::Context(item.id));
                }
            }
            Message::CursorMoved(pos) => {
                self.cursor_position = Some(pos);
            }
            Message::MenuButton(i, context) => {
                self.request(launcher::Request::ActivateContext(i, context));

                if self.menu.take().is_some() {
                    return commands::popup::destroy_popup(*MENU_ID);
                }
            }
            Message::Opened(size, window_id) => {
                if window_id == self.window_id {
                    self.height = size.height;
                    self.width = size.width;
                    self.handle_overlap();
                }
                if !self.hand_over.is_empty() {
                    let input = self.hand_over.clone();
                    self.hand_over.clear();
                    return self.update(Message::InputChanged(input));
                }
            }
            Message::LauncherEvent(e) => match e {
                launcher::Event::Started(tx) => {
                    self.tx.replace(tx);
                    if !self.input_value.trim().is_empty() || self.alt_tab {
                        self.is_loading = true;
                        self.request_search(self.input_value.clone());
                    } else {
                        // Warm up pop-launcher plugins silently in the background.
                        self.request(launcher::Request::Search(String::new()));
                    }
                }
                launcher::Event::ServiceIsClosed => {
                    self.request(launcher::Request::ServiceIsClosed);
                }
                launcher::Event::Response(response) => match response {
                    pop_launcher::Response::Close => {
                        return self.hide();
                    }
                    #[allow(clippy::cast_possible_truncation)]
                    pop_launcher::Response::Context { id, options } => {
                        if options.is_empty() {
                            return Task::none();
                        }

                        self.menu = Some((id, options));
                        let Some(pos) = self.cursor_position.as_ref() else {
                            return Task::none();
                        };
                        let rect = Rectangle {
                            x: pos.x.round() as i32,
                            y: pos.y.round() as i32,
                            width: 1,
                            height: 1,
                        };
                        return commands::popup::get_popup(SctkPopupSettings {
                                    parent: self.window_id,
                                    id: *MENU_ID,
                                    positioner: SctkPositioner {
                                        size: None,
                                        size_limits: Limits::NONE.min_width(1.0).min_height(1.0).max_width(300.0).max_height(800.0),
                                        anchor_rect: rect,
                                        anchor:
                                            sctk::reexports::protocols::xdg::shell::client::xdg_positioner::Anchor::Right,
                                        gravity: sctk::reexports::protocols::xdg::shell::client::xdg_positioner::Gravity::Right,
                                        reactive: true,
                                        ..Default::default()
                                    },
                                    grab: true,
                                    parent_size: None,
                                    close_with_children: false,
                                    input_zone: None,
                                });
                    }
                    pop_launcher::Response::DesktopEntry {
                        path,
                        gpu_preference,
                        action_name,
                    } => {
                        if let Some(entry) = cosmic::desktop::load_desktop_file(&[], path) {
                            let exec = if let Some(action_name) = action_name {
                                entry
                                    .desktop_actions
                                    .into_iter()
                                    .find(|action| action.name == action_name)
                                    .map(|action| action.exec)
                            } else {
                                entry.exec
                            };

                            let Some(exec) = exec else {
                                return Task::none();
                            };
                            return request_token(
                                Some(String::from(Self::APP_ID)),
                                Some(self.window_id),
                            )
                            .map(move |token| {
                                cosmic::Action::App(Message::ActivationToken(
                                    token,
                                    entry.id.to_string(),
                                    exec.clone(),
                                    gpu_preference,
                                    entry.terminal,
                                ))
                            });
                        }
                    }
                    pop_launcher::Response::Update(mut list) => {
                        self.is_loading = false;
                        if self.alt_tab {
                            list.retain(|item| item.window.is_some());
                            if list.is_empty() {
                                return self.hide();
                            }
                            list.reverse();
                        }
                        list.sort_by(|a, b| {
                            let a = i32::from(a.window.is_none());
                            let b = i32::from(b.window.is_none());
                            a.cmp(&b)
                        });
                        self.launcher_items.splice(.., list);
                        self.clamp_focus_and_preview();

                        self.launcher_item_icon_handles.clear();
                        self.launcher_item_icon_handles = self
                            .launcher_items
                            .iter()
                            .map(|item| {
                                item.icon.as_ref().map(|icon_source| match icon_source {
                                    // Check if the name is actually a path
                                    IconSource::Name(name) if name.contains('/') => {
                                        let path = Path::new(&**name);
                                        if path.exists() {
                                            icon::from_path(path.into())
                                        } else {
                                            icon::from_name("application-default")
                                                .prefer_svg(true)
                                                .size(64)
                                                .fallback(Some(IconFallback::Names(vec![
                                                    "application-x-executable".into(),
                                                ])))
                                                .handle()
                                        }
                                    }
                                    // Fetch icon by name
                                    IconSource::Name(name) => icon::from_name(&**name)
                                        .prefer_svg(true)
                                        .size(64)
                                        .fallback(Some(IconFallback::Names(vec![
                                            "application-default".into(),
                                            "application-x-executable".into(),
                                        ])))
                                        .handle(),
                                    // By mime
                                    IconSource::Mime(mime) => {
                                        icon::from_name(mime.as_ref().replace('/', "-"))
                                            .prefer_svg(true)
                                            .size(64)
                                            .fallback(Some(IconFallback::Names(vec![
                                                "application-default".into(),
                                                "application-x-executable".into(),
                                            ])))
                                            .handle()
                                    }
                                })
                            })
                            .collect();

                        let mut cmds = Vec::new();

                        while let Some(element) = self.queue.pop_front() {
                            let updated = self.update(element);
                            cmds.push(updated);
                        }

                        if self.surface_state == SurfaceState::WaitingToBeShown {
                            cmds.push(self.show());
                        }
                        return Task::batch(cmds);
                    }
                    pop_launcher::Response::Fill(s) => {
                        return self.update(Message::InputChanged(s));
                    }
                },
            },
            Message::Layer(e) => match e {
                LayerEvent::Focused => {
                    self.surface_ready = true;
                    return text_input::focus(INPUT_ID.clone());
                }
                LayerEvent::Done => {}
                LayerEvent::Unfocused => {
                    self.last_hide = Instant::now();
                    return self.hide();
                }
            },
            Message::Overlap(overlap_notify_event) => match overlap_notify_event {
                OverlapNotifyEvent::OverlapLayerAdd {
                    identifier,
                    namespace,
                    logical_rect,
                    exclusive,
                    ..
                } => {
                    if self.needs_clear {
                        self.needs_clear = false;
                        self.overlap.clear();
                    }
                    if exclusive > 0 || namespace == "Dock" || namespace == "Panel" {
                        self.overlap.insert(identifier, logical_rect);
                    }
                    self.handle_overlap();
                }
                OverlapNotifyEvent::OverlapLayerRemove { identifier } => {
                    self.overlap.remove(&identifier);
                    self.handle_overlap();
                }
                _ => {}
            },
            Message::CloseContextMenu => {
                if self.menu.take().is_some() {
                    return commands::popup::destroy_popup(*MENU_ID);
                }
            }
            Message::Hide => {
                if self.menu.take().is_some() {
                    return commands::popup::destroy_popup(*MENU_ID);
                }
                return self.hide();
            }
            Message::KeyboardNav(e) => {
                let visible_len = if self.alt_tab {
                    self.launcher_items.len()
                } else {
                    self.display_items().len()
                };
                match e {
                    keyboard_nav::Action::FocusNext => {
                        self.focus_next();
                        return operation::snap_to(
                            SCROLLABLE.clone(),
                            RelativeOffset {
                                x: None,
                                y: Some(
                                    (self.focused as f32 / (visible_len as f32 - 1.).max(1.))
                                        .max(0.0),
                                ),
                            },
                        );
                    }
                    keyboard_nav::Action::FocusPrevious => {
                        self.focus_previous();
                        return operation::snap_to(
                            SCROLLABLE.clone(),
                            RelativeOffset {
                                x: None,
                                y: Some(
                                    (self.focused as f32 / (visible_len as f32 - 1.).max(1.))
                                        .max(0.0),
                                ),
                            },
                        );
                    }
                    keyboard_nav::Action::Escape => {
                        return self.update(Message::InputChanged(String::new()));
                    }
                    _ => {}
                };
            }
            Message::ActivationToken(token, app_id, exec, dgpu, terminal) => {
                return Task::perform(launch(token, app_id, exec, dgpu, terminal), |()| {
                    cosmic::action::app(Message::Hide)
                });
            }
            Message::AltTab => {
                self.focus_next();
                return operation::snap_to(
                    SCROLLABLE.clone(),
                    RelativeOffset {
                        x: None,
                        y: Some(
                            (self.focused as f32
                                / (self.launcher_items.len() as f32 - 1.).max(1.))
                            .max(0.0),
                        ),
                    },
                );
            }
            Message::ShiftAltTab => {
                self.focus_previous();
                return operation::snap_to(
                    SCROLLABLE.clone(),
                    RelativeOffset {
                        x: None,
                        y: Some(
                            (self.focused as f32
                                / (self.launcher_items.len() as f32 - 1.).max(1.))
                            .max(0.0),
                        ),
                    },
                );
            }
            Message::AltRelease => {
                if self.alt_tab {
                    return self.update(Message::Activate(None));
                }
            }
            Message::Surface(a) => {
                return cosmic::task::message(cosmic::Action::Cosmic(
                    cosmic::app::Action::Surface(a),
                ));
            }
            Message::StartAiInline(token, prompt) => {
                if token != self.ai_token {
                    return Task::none();
                }
                if !matches!(&self.ai_inline, AiInlineState::Pending { token: t, .. } if *t == token)
                {
                    return Task::none();
                }
                self.ai_inline = AiInlineState::Running {
                    token,
                    query: prompt.clone(),
                };
                return cosmic::Task::perform(
                    async move { (token, search::ask_yu_inline(prompt).await) },
                    |(t, result)| match result {
                        Ok(answer) => cosmic::action::app(Message::AiInlineDone(t, answer)),
                        Err(err) => cosmic::action::app(Message::AiInlineError(t, err)),
                    },
                );
            }
            Message::AiInlineDone(token, answer) => {
                if token != self.ai_token {
                    return Task::none();
                }
                let query = match &self.ai_inline {
                    AiInlineState::Running { query, .. }
                    | AiInlineState::Pending { query, .. } => query.clone(),
                    _ => String::new(),
                };
                self.ai_inline = AiInlineState::Done { query, answer };
            }
            Message::AiInlineError(token, message) => {
                if token != self.ai_token {
                    return Task::none();
                }
                let query = match &self.ai_inline {
                    AiInlineState::Running { query, .. }
                    | AiInlineState::Pending { query, .. } => query.clone(),
                    _ => String::new(),
                };
                self.ai_inline = AiInlineState::Error { query, message };
            }
        }
        Task::none()
    }

    fn dbus_activation(
        &mut self,
        msg: cosmic::dbus_activation::Message,
    ) -> iced::Task<cosmic::Action<Self::Message>> {
        match msg.msg {
            Details::Activate => {
                if self.surface_state != SurfaceState::Hidden {
                    return self.hide();
                }
                // hack: allow to close the launcher from the panel button
                if self.last_hide.elapsed().as_millis() > 100 {
                    self.request_search(String::new());
                    self.is_loading = true;

                    self.surface_state = SurfaceState::WaitingToBeShown;
                    return Task::none();
                }
            }
            Details::ActivateAction { action, .. } => {
                debug!("ActivateAction {}", action);

                let Ok(cmd) = LauncherTasks::from_str(&action) else {
                    return Task::none();
                };

                return self.activate_task(cmd);
            }
            Details::Open { .. } => {}
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Self::Message> {
        unreachable!("No main window")
    }

    #[allow(clippy::too_many_lines)]
    fn view_window(&self, id: SurfaceId) -> Element<'_, Self::Message> {
        if id == self.window_id && !self.alt_tab {
            if !self.surface_ready {
                return vertical_space()
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into();
            }
            return self.launcher_palette();
        }
        if id == self.window_id {
            let launcher_entry = text_input::search_input(fl!("type-to-search"), &self.input_value)
                .on_input(Message::InputChanged)
                .on_paste(Message::InputChanged)
                .on_submit(|val| {
                    let trimmed = val.trim_start();
                    if trimmed.starts_with('?') || trimmed.starts_with('？') {
                        Message::AskAi
                    } else {
                        Message::Activate(None)
                    }
                })
                .on_tab(Message::TabPress)
                .style(cosmic::theme::TextInput::Custom {
                    active: Box::new(spotlight_pill_appearance),
                    error: Box::new(spotlight_pill_appearance),
                    hovered: Box::new(spotlight_pill_appearance),
                    focused: Box::new(spotlight_pill_appearance),
                    disabled: Box::new(spotlight_pill_appearance),
                })
                .width(Length::Fixed(660.))
                .id(INPUT_ID.clone())
                .always_active();

            let buttons: Vec<_> = self
                .launcher_items
                .iter()
                .enumerate()
                .flat_map(|(i, item)| {
                    let (name, desc) = if item.window.is_some() {
                        (&item.description, &item.name)
                    } else {
                        (&item.name, &item.description)
                    };

                    let name = Column::with_children(name.lines().map(|line| {
                        text::body(line.to_string())
                            .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)))
                            .align_x(Horizontal::Left)
                            .align_y(Vertical::Center)
                            .class(cosmic::theme::Text::Custom(|t| {
                                cosmic::iced::widget::text::Style {
                                    color: Some(t.cosmic().on_bg_color().into()),
                                }
                            }))
                            .into()
                    }));

                    let desc = Column::with_children(desc.lines().map(|line| {
                        text::caption(line.to_string())
                            .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)))
                            .align_x(Horizontal::Left)
                            .align_y(Vertical::Center)
                            .class(theme::Text::Custom(|t| cosmic::iced::widget::text::Style {
                                color: Some(t.cosmic().on_bg_color().into()),
                            }))
                            .into()
                    }));

                    let mut button_content = Vec::new();
                    if !self.alt_tab
                        && let Some(source) = item.category_icon.as_ref()
                    {
                        let icon_handle = match source {
                            IconSource::Name(name) => {
                                if Path::new(name.as_ref()).exists() {
                                    icon::from_path(Path::new(name.as_ref()).into())
                                } else {
                                    icon::from_name(name.as_ref()).handle()
                                }
                            }

                            IconSource::Mime(mime) => {
                                icon::from_name(mime.as_ref().replace('/', "-")).handle()
                            }
                        };

                        button_content.push(
                            icon(icon_handle)
                                .width(Length::Fixed(16.0))
                                .height(Length::Fixed(16.0))
                                .class(cosmic::theme::Svg::Custom(Rc::new(|theme| {
                                    cosmic::iced::widget::svg::Style {
                                        color: Some(theme.cosmic().on_bg_color().into()),
                                    }
                                })))
                                .into(),
                        );
                    }
                    if let Some(Some(icon_handle)) = self.launcher_item_icon_handles.get(i) {
                        button_content.push(
                            icon(icon_handle.clone())
                                .width(Length::Fixed(32.0))
                                .height(Length::Fixed(32.0))
                                .into(),
                        );
                    }

                    button_content.push(column![name, desc].width(Length::FillPortion(5)).into());
                    if i < 10 {
                        button_content.push(
                            container(
                                text::body(format!("Ctrl + {}", (i + 1) % 10))
                                    .align_y(Vertical::Center)
                                    .align_x(Horizontal::Right)
                                    .class(theme::Text::Custom(|t| {
                                        cosmic::iced::widget::text::Style {
                                            color: Some(t.cosmic().on_bg_color().into()),
                                        }
                                    })),
                            )
                            .width(Length::FillPortion(1))
                            .center_y(Length::Shrink)
                            .align_y(Vertical::Center)
                            .align_x(Horizontal::Right)
                            .into(),
                        );
                    }
                    let is_focused = i == self.focused;
                    let btn = mouse_area(
                        cosmic::widget::button::custom(
                            row(button_content).spacing(8).align_y(Alignment::Center),
                        )
                        .id(self.result_ids[i].clone())
                        .width(Length::Fill)
                        .on_press(Message::Activate(Some(i)))
                        .padding([8, 24])
                        .class(Button::Custom {
                            active: Box::new(move |focused, theme| {
                                let focused = is_focused || focused;
                                let cosmic = theme.cosmic();
                                let rad_s = cosmic.corner_radii.radius_s;
                                let mut a = if focused {
                                    button::Catalog::hovered(theme, focused, focused, &Button::Text)
                                } else {
                                    button::Catalog::active(theme, focused, focused, &Button::Text)
                                };
                                if focused {
                                    // Brand-blue translucent selection highlight
                                    // (Yu OS Glass selection is accent, never gray).
                                    a.background = Some(cosmic::iced::Background::Color(
                                        cosmic.accent_color().with_alpha(0.20).into(),
                                    ));
                                }
                                button::Style {
                                    border_radius: rad_s.into(),
                                    outline_width: 0.0,
                                    ..a
                                }
                            }),
                            hovered: Box::new(move |focused, theme| {
                                let focused = is_focused || focused;
                                let cosmic = theme.cosmic();
                                let rad_s = cosmic.corner_radii.radius_s;

                                let mut text = button::Catalog::hovered(
                                    theme,
                                    focused,
                                    focused,
                                    &Button::Text,
                                );
                                // The focused row carries the accent; the rest
                                // take a neutral hover fill, so the brand colour
                                // marks one row rather than washing the list.
                                text.background = Some(cosmic::iced::Background::Color(
                                    if focused {
                                        cosmic.accent_color().with_alpha(0.24).into()
                                    } else {
                                        cosmic.on_bg_color().with_alpha(0.07).into()
                                    },
                                ));
                                button::Style {
                                    border_radius: rad_s.into(),
                                    outline_width: 0.0,
                                    ..text
                                }
                            }),
                            disabled: Box::new(|theme| {
                                let rad_s = theme.cosmic().corner_radii.radius_s;

                                let text = button::Catalog::disabled(theme, &Button::Text);
                                button::Style {
                                    border_radius: rad_s.into(),
                                    outline_width: 0.0,
                                    ..text
                                }
                            }),
                            pressed: Box::new(move |focused, theme| {
                                let focused = is_focused || focused;
                                let rad_s = theme.cosmic().corner_radii.radius_s;

                                let text = button::Catalog::pressed(
                                    theme,
                                    focused,
                                    focused,
                                    &Button::Text,
                                );
                                button::Style {
                                    border_radius: rad_s.into(),
                                    outline_width: 0.0,
                                    ..text
                                }
                            }),
                        }),
                    )
                    .on_right_release(Message::Context(i));
                    if i == self.launcher_items.len() - 1 {
                        vec![btn.into()]
                    } else {
                        vec![btn.into(), divider::horizontal::light().into()]
                    }
                })
                .collect();

            let mut content = if self.alt_tab {
                Column::new()
                    .max_width(660)
                    .spacing(16)
                    .width(Length::Fixed(660.))
                    .height(Length::Shrink)
            } else {
                column![launcher_entry]
                    .max_width(660)
                    .width(Length::Shrink)
                    .height(Length::Shrink)
                    .spacing(16)
            };

            if buttons.len() > SCROLL_MIN {
                content = content.push(
                    container(scrollable(components::list::column(buttons)).id(SCROLLABLE.clone()))
                        .max_height(504),
                );
            } else if !buttons.is_empty() {
                content = content.push(components::list::column(buttons));
            }

            // Inline AI answer card. Rendered above the regular "Ask Yu OS AI"
            // footer when the user has prefixed their query with `?` (or
            // fullwidth `？`). Tokens stream into `partial`; pressing Enter
            // continues the conversation in the full overlay via
            // Message::AskAi.
            if !self.alt_tab {
                if let Some(card) = self.ai_inline_card() {
                    content = content.push(divider::horizontal::light());
                    content = content.push(card);
                }
            }

            // "Ask Yu OS AI" footer — offered when the user has typed
            // something AND is not already in inline-AI mode (the card
            // above takes over for `?`-prefixed queries). Routes the
            // raw query into the private Ask Yu OS activation channel.
            if !self.alt_tab
                && !self.input_value.trim().is_empty()
                && matches!(self.ai_inline, AiInlineState::Idle)
            {
                let q = self.input_value.trim().to_string();
                let ai_row = row![
                    container(
                        text::body(fl!("ask-yu-ai", query = q.clone()))
                            .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)))
                            .align_x(Horizontal::Left)
                            .align_y(Vertical::Center),
                    )
                    .width(Length::FillPortion(5)),
                    container(
                        text::caption(fl!("ask-yu-ai-hint"))
                            .align_x(Horizontal::Right)
                            .align_y(Vertical::Center),
                    )
                    .width(Length::FillPortion(2)),
                ]
                .spacing(8)
                .align_y(Alignment::Center);
                let ai_button = cosmic::widget::button::custom(ai_row)
                    .width(Length::Fill)
                    .on_press(Message::AskAi)
                    .padding([8, 24])
                    .class(Button::Suggested);
                content = content.push(divider::horizontal::light());
                content = content.push(ai_button);
            }

            let window = Column::new()
                .push(
                    // Use the built-in `Container::Transparent` variant
                    // (the default of `theme::Container`) so the launcher
                    // surface has no background / border / padding of its
                    // own. The `search_input` widget renders the macOS
                    // Spotlight-style translucent pill via
                    // `spotlight_pill_appearance`; result rows below it
                    // carry their own visuals. Together this floats on
                    // the wallpaper like macOS Spotlight.
                    container(id_container(content, MAIN_ID.clone()))
                        .width(Length::Shrink)
                        .height(Length::Shrink)
                        .class(Container::Transparent),
                );

            let autosize = autosize::autosize(
                if self.menu.is_some() {
                    Element::from(
                        mouse_area(window)
                            .on_release(Message::CloseContextMenu)
                            .on_right_release(Message::CloseContextMenu),
                    )
                } else {
                    window.into()
                },
                AUTOSIZE_ID.clone(),
            );
            return Element::from(autosize);
        }
        if id == *MENU_ID {
            let Some((i, options)) = self.menu.as_ref() else {
                return container(horizontal_space().width(Length::Fixed(1.0)))
                    .width(Length::Fixed(1.0))
                    .height(Length::Fixed(1.0))
                    .into();
            };
            let list_column = Column::with_children(options.iter().map(|option| {
                menu_button(text::body(&option.name))
                    .on_press(Message::MenuButton(*i, option.id))
                    .into()
            }))
            .padding([8, 0]);

            return container(
                container(scrollable(list_column)).class(theme::Container::custom(|theme| {
                    let cosmic = theme.cosmic();
                    let corners = cosmic.corner_radii;
                    container::Style {
                        text_color: Some(cosmic.background.on.into()),
                        background: Some(Color::from(cosmic.background.base).into()),
                        border: Border {
                            radius: corners.radius_m.into(),
                            width: 1.0,
                            color: cosmic.background.divider.into(),
                        },
                        shadow: Shadow::default(),
                        icon_color: Some(cosmic.background.on.into()),
                        snap: true,
                    }
                })),
            )
            .width(Length::Shrink)
            .height(Length::Shrink)
            .align_x(Horizontal::Center)
            .align_y(Vertical::Top)
            .into();
        }

        vertical_space().height(Length::Fixed(1.0)).into()
    }

    fn subscription(&self) -> Subscription<Self::Message> {
        Subscription::batch(vec![
            launcher::subscription(0).map(Message::LauncherEvent),
            listen_raw(|e, status, id| match e {
                cosmic::iced::Event::PlatformSpecific(PlatformSpecific::Wayland(
                    wayland::Event::Layer(e, ..),
                )) => Some(Message::Layer(e)),
                cosmic::iced::Event::PlatformSpecific(PlatformSpecific::Wayland(
                    wayland::Event::OverlapNotify(event, ..),
                )) => Some(Message::Overlap(event)),
                cosmic::iced::Event::Keyboard(iced::keyboard::Event::KeyReleased {
                    key: Key::Named(Named::Alt | Named::Super),
                    ..
                }) => Some(Message::AltRelease),
                cosmic::iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                    key,
                    text: _,
                    modifiers,
                    ..
                }) => match key {
                    Key::Character(c) if modifiers.control() && (c == "p" || c == "k") => {
                        Some(Message::KeyboardNav(keyboard_nav::Action::FocusPrevious))
                    }
                    Key::Character(c) if modifiers.control() && (c == "n" || c == "j") => {
                        Some(Message::KeyboardNav(keyboard_nav::Action::FocusNext))
                    }
                    Key::Character(c) if modifiers.control() => {
                        ctrl_number_index(&c).map(|index| Message::Activate(Some(index)))
                    }
                    Key::Named(Named::ArrowUp) => {
                        Some(Message::KeyboardNav(keyboard_nav::Action::FocusPrevious))
                    }
                    Key::Named(Named::ArrowDown) => {
                        Some(Message::KeyboardNav(keyboard_nav::Action::FocusNext))
                    }
                    Key::Named(Named::Escape) => Some(Message::Hide),
                    Key::Named(Named::Tab) => {
                        if modifiers.shift() {
                            Some(Message::ShiftTabPress)
                        } else {
                            Some(Message::TabPress)
                        }
                    }
                    Key::Named(Named::Backspace)
                        if matches!(status, Status::Ignored) && modifiers.is_empty() =>
                    {
                        Some(Message::Backspace)
                    }
                    _ => None,
                },
                cosmic::iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => {
                    Some(Message::CursorMoved(position))
                }
                cosmic::iced::Event::Window(WindowEvent::Opened { position: _, size }) => {
                    Some(Message::Opened(size, id))
                }
                cosmic::iced::Event::Window(WindowEvent::Resized(s)) => {
                    Some(Message::Opened(s, id))
                }
                _ => None,
            }),
        ])
    }
}

#[cfg(test)]
mod tests {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/test/unit/app.rs"
    ));
}
