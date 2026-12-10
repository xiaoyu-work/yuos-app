// Copyright 2023 System76 <info@system76.com>
// SPDX-License-Identifier: GPL-3.0-only

use cosmic::app::{self, Core, Task, context_drawer};
use cosmic::cosmic_config::{self, ConfigSet};
use cosmic::iced::clipboard::dnd::DndAction;
use cosmic::iced::core::SmolStr;
use cosmic::iced::core::widget::operation::focusable::unfocus;
use cosmic::iced::futures::{self, SinkExt};
use cosmic::iced::keyboard::{Event as KeyEvent, Key, Modifiers};
#[cfg(all(feature = "wayland", feature = "desktop-applet"))]
use cosmic::iced::platform_specific::shell::wayland::commands::overlap_notify::overlap_notify;
use cosmic::iced::runtime::{clipboard, task};
use cosmic::iced::widget::button::focus;
use cosmic::iced::widget::markdown;
use cosmic::iced::widget::scrollable;
use cosmic::iced::widget::scrollable::AbsoluteOffset;
use cosmic::iced::window::{self, Event as WindowEvent, Id as WindowId};
use cosmic::iced::{
    self, Alignment, Event, Length, Rectangle, Size, Subscription, event, mouse, stream,
};
#[cfg(all(feature = "wayland", feature = "desktop-applet"))]
use cosmic::iced::{
    Limits, Point,
    event::wayland::{Event as WaylandEvent, OutputEvent, OverlapNotifyEvent},
    platform_specific::runtime::wayland::layer_surface::{
        IcedMargin, IcedOutput, SctkLayerSurfaceSettings,
    },
    platform_specific::shell::wayland::commands::layer_surface::{
        Anchor, KeyboardInteractivity, Layer, destroy_layer_surface, get_layer_surface,
    },
};
use cosmic::widget::about::About;
use cosmic::widget::dnd_destination::DragId;
use cosmic::widget::menu::action::MenuAction;
use cosmic::widget::menu::key_bind::KeyBind;
use cosmic::widget::segmented_button::{self, Entity, ReorderEvent};
use cosmic::widget::{self, icon, settings, space};
use cosmic::{Application, ApplicationExt, Element, cosmic_theme, executor, surface, theme};
use mime_guess::Mime;
use notify_debouncer_full::notify::{self, RecommendedWatcher};
use notify_debouncer_full::{DebouncedEvent, Debouncer, RecommendedCache, new_debouncer};
use rustc_hash::{FxHashMap, FxHashSet};
use slotmap::Key as SlotMapKey;
use std::any::TypeId;
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::future::Future;
use std::num::NonZeroU16;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{self, Duration, Instant};
use std::{env, fmt, fs, io, process};
use tokio::sync::mpsc;
use trash::TrashItem;
#[cfg(all(feature = "wayland", feature = "desktop-applet"))]
use wayland_client::{Proxy, protocol::wl_output::WlOutput};

use crate::clipboard::{
    ClipboardCache, ClipboardCopy, ClipboardKind, ClipboardPaste, ClipboardPasteImage,
    ClipboardPasteText, ClipboardPasteVideo,
};
use crate::config::{
    AppTheme, Config, DesktopConfig, Favorite, IconSizes, State, TIME_CONFIG_ID, TabConfig,
    TimeConfig, TypeToSearch,
};
use crate::dialog::{Dialog, DialogKind, DialogMessage, DialogResult, DialogSettings};
use crate::key_bind::key_binds;
use crate::localize::LANGUAGE_SORTER;
use crate::mime_app::{self, MimeApp, MimeAppCache};
use crate::mounter::{
    MOUNTERS, MounterAuth, MounterItem, MounterItems, MounterKey, MounterMessage,
};
use crate::operation::{
    Controller, Operation, OperationError, OperationErrorType, OperationSelection, ReplaceResult,
    copy_unique_path,
};
use crate::spawn_detached::spawn_detached;
use crate::tab::{
    self, HOVER_DURATION, HeadingOptions, ItemMetadata, Location, SORT_OPTION_FALLBACK,
    SearchLocation, Tab,
};
use crate::trash::{Trash, TrashExt};
use crate::zoom::{zoom_in_view, zoom_out_view, zoom_to_default};
use crate::{FxOrderMap, context_action, fl, home_dir, menu, mime_icon};

static PERMANENT_DELETE_BUTTON_ID: LazyLock<widget::Id> =
    LazyLock::new(|| widget::Id::new("permanent-delete-button"));

static DELETE_TRASH_BUTTON_ID: LazyLock<widget::Id> =
    LazyLock::new(|| widget::Id::new("delete-trash-button"));

static CONFIRM_OPEN_WITH_BUTTON_ID: LazyLock<widget::Id> =
    LazyLock::new(|| widget::Id::new("confirm-open-with-button"));

static CONFIRM_CONTEXT_ACTION_BUTTON_ID: LazyLock<widget::Id> =
    LazyLock::new(|| widget::Id::new("confirm-context-action-button"));

static EMPTY_TRASH_BUTTON_ID: LazyLock<widget::Id> =
    LazyLock::new(|| widget::Id::new("empty-trash-button"));

static SET_EXECUTABLE_AND_LAUNCH_CONFIRM_BUTTON_ID: LazyLock<widget::Id> =
    LazyLock::new(|| widget::Id::new("set-executable-and-launch-confirm-button"));

static FAVORITE_PATH_ERROR_REMOVE_BUTTON_ID: LazyLock<widget::Id> =
    LazyLock::new(|| widget::Id::new("favorite-path-error-remove-button"));

static MOUNT_ERROR_TRY_AGAIN_BUTTON_ID: LazyLock<widget::Id> =
    LazyLock::new(|| widget::Id::new("mount-error-try-again-button"));

pub(crate) static REPLACE_BUTTON_ID: LazyLock<widget::Id> =
    LazyLock::new(|| widget::Id::new("replace-button"));

#[derive(Clone, Debug)]
pub enum Mode {
    App,
    Desktop,
}

#[derive(Clone, Debug)]
pub struct Flags {
    pub config_handler: Option<cosmic_config::Config>,
    pub config: Config,
    pub state_handler: Option<cosmic_config::Config>,
    pub state: State,
    pub mode: Mode,
    pub locations: Vec<Location>,
    pub uris: Vec<url::Url>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    About,
    AddToSidebar,
    AddToWorkspace,
    AiSummarize,
    AiExplain,
    AiAssist,
    AiRewrite,
    AiFindSimilar,
    Compress,
    Copy,
    CopyPath,
    CopyTo,
    Cut,
    YuOsSettingsDesktop,
    YuOsSettingsDisplays,
    YuOsSettingsWallpaper,
    SetWallpaper,
    DesktopViewOptions,
    Delete,
    EditHistory,
    EditLocation,
    Eject,
    EmptyTrash,
    #[cfg(feature = "desktop")]
    ExecEntryAction(usize),
    ExtractHere,
    ExtractTo,
    Gallery,
    HistoryNext,
    HistoryPrevious,
    ItemDown,
    ItemLeft,
    ItemRight,
    ItemUp,
    LocationUp,
    MoveTo,
    NewFile,
    NewFolder,
    Open,
    OpenInNewTab,
    OpenInNewWindow,
    OpenItemLocation,
    OpenTerminal,
    OpenWith,
    RunContextAction(usize),
    Paste,
    PermanentlyDelete,
    Preview,
    Reload,
    RemoveFromRecents,
    Rename,
    RestoreFromTrash,
    SearchActivate,
    SelectFirst,
    SelectLast,
    SelectAll,
    SetSort(HeadingOptions, bool),
    Settings,
    TabClose,
    TabNew,
    TabNext,
    TabPrev,
    TabViewGrid,
    TabViewList,
    ToggleFoldersFirst,
    ToggleShowHidden,
    ToggleShowPathBar,
    ToggleShowStatusBar,
    ToggleSort(HeadingOptions),
    Quit,
    WindowClose,
    WindowNew,
    ZoomDefault,
    ZoomIn,
    ZoomOut,
    Recents,
}

impl Action {
    const fn message(&self, entity_opt: Option<Entity>) -> Message {
        match self {
            Self::About => Message::ToggleContextPage(ContextPage::About),
            Self::AddToSidebar => Message::AddToSidebar(entity_opt),
            Self::AddToWorkspace => Message::AddToWorkspace(entity_opt),
            Self::AiSummarize => Message::AiSummarize(entity_opt),
            Self::AiExplain => Message::AiExplain(entity_opt),
            Self::AiAssist => Message::ToggleContextPage(ContextPage::AiAssist),
            Self::AiRewrite => Message::AiRewrite(entity_opt),
            Self::AiFindSimilar => Message::AiFindSimilar(entity_opt),
            Self::Compress => Message::Compress(entity_opt),
            Self::Copy => Message::Copy(entity_opt),
            Self::CopyPath => Message::CopyPath(entity_opt),
            Self::CopyTo => Message::CopyTo(entity_opt),
            Self::Cut => Message::Cut(entity_opt),
            Self::YuOsSettingsDesktop => Message::YuOsSettings("desktop"),
            Self::YuOsSettingsDisplays => Message::YuOsSettings("displays"),
            Self::YuOsSettingsWallpaper => Message::YuOsSettings("wallpaper"),
            Self::SetWallpaper => Message::SetWallpaper(entity_opt),
            Self::Delete => Message::Delete(entity_opt),
            Self::DesktopViewOptions => Message::DesktopViewOptions,
            Self::EditHistory => Message::ToggleContextPage(ContextPage::EditHistory),
            Self::EditLocation => Message::TabMessage(entity_opt, tab::Message::EditLocationEnable),
            Self::Eject => Message::Eject,
            Self::EmptyTrash => Message::TabMessage(None, tab::Message::EmptyTrash),
            Self::ExtractHere => Message::ExtractHere(entity_opt),
            Self::ExtractTo => Message::ExtractTo(entity_opt),
            #[cfg(feature = "desktop")]
            Self::ExecEntryAction(action) => {
                Message::TabMessage(entity_opt, tab::Message::ExecEntryAction(None, *action))
            }
            Self::Gallery => Message::TabMessage(entity_opt, tab::Message::GalleryToggle),
            Self::HistoryNext => Message::TabMessage(entity_opt, tab::Message::GoNext),
            Self::HistoryPrevious => Message::TabMessage(entity_opt, tab::Message::GoPrevious),
            Self::ItemDown => Message::TabMessage(entity_opt, tab::Message::ItemDown),
            Self::ItemLeft => Message::TabMessage(entity_opt, tab::Message::ItemLeft),
            Self::ItemRight => Message::TabMessage(entity_opt, tab::Message::ItemRight),
            Self::ItemUp => Message::TabMessage(entity_opt, tab::Message::ItemUp),
            Self::LocationUp => Message::TabMessage(entity_opt, tab::Message::LocationUp),
            Self::MoveTo => Message::MoveTo(entity_opt),
            Self::NewFile => Message::NewItem(entity_opt, false),
            Self::NewFolder => Message::NewItem(entity_opt, true),
            Self::Open => Message::TabMessage(entity_opt, tab::Message::Open(None)),
            Self::OpenInNewTab => Message::OpenInNewTab(entity_opt),
            Self::OpenInNewWindow => Message::OpenInNewWindow(entity_opt),
            Self::OpenItemLocation => Message::OpenItemLocation(entity_opt),
            Self::OpenTerminal => Message::OpenTerminal(entity_opt),
            Self::OpenWith => Message::OpenWithDialog(entity_opt),
            Self::RunContextAction(action) => {
                Message::TabMessage(entity_opt, tab::Message::RunContextAction(*action))
            }
            Self::Paste => Message::Paste(entity_opt),
            Self::PermanentlyDelete => Message::PermanentlyDelete(entity_opt),
            Self::Preview => Message::Preview(entity_opt),
            Self::Reload => Message::TabMessage(entity_opt, tab::Message::Reload),
            Self::RemoveFromRecents => Message::RemoveFromRecents(entity_opt),
            Self::Rename => Message::Rename(entity_opt),
            Self::RestoreFromTrash => Message::RestoreFromTrash(entity_opt),
            Self::SearchActivate => Message::SearchActivate,
            Self::SelectAll => Message::TabMessage(entity_opt, tab::Message::SelectAll),
            Self::SelectFirst => Message::TabMessage(entity_opt, tab::Message::SelectFirst),
            Self::SelectLast => Message::TabMessage(entity_opt, tab::Message::SelectLast),
            Self::SetSort(sort, dir) => {
                Message::TabMessage(entity_opt, tab::Message::SetSort(*sort, *dir))
            }
            Self::Settings => Message::ToggleContextPage(ContextPage::Settings),
            Self::TabClose => Message::TabClose(entity_opt),
            Self::TabNew => Message::TabNew,
            Self::TabNext => Message::TabNext,
            Self::TabPrev => Message::TabPrev,
            Self::TabViewGrid => Message::TabView(entity_opt, tab::View::Grid),
            Self::TabViewList => Message::TabView(entity_opt, tab::View::List),
            Self::ToggleFoldersFirst => Message::ToggleFoldersFirst,
            Self::ToggleShowHidden => Message::ToggleShowHidden,
            Self::ToggleShowPathBar => Message::ToggleShowPathBar,
            Self::ToggleShowStatusBar => Message::ToggleShowStatusBar,
            Self::ToggleSort(sort) => {
                Message::TabMessage(entity_opt, tab::Message::ToggleSort(*sort))
            }
            Self::WindowClose => Message::WindowClose,
            Self::Quit => Message::Quit,
            Self::WindowNew => Message::WindowNew,
            Self::ZoomDefault => Message::ZoomDefault(entity_opt),
            Self::ZoomIn => Message::ZoomIn(entity_opt),
            Self::ZoomOut => Message::ZoomOut(entity_opt),
            Self::Recents => Message::Recents,
        }
    }
}

impl MenuAction for Action {
    type Message = Message;

    fn message(&self) -> Message {
        self.message(None)
    }
}

#[derive(Clone, Debug)]
pub struct PreviewItem(pub Box<tab::Item>);

impl PartialEq for PreviewItem {
    fn eq(&self, other: &Self) -> bool {
        self.0.location_opt == other.0.location_opt
    }
}

impl Eq for PreviewItem {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PreviewKind {
    Custom(PreviewItem),
    Location(Location),
    Selected,
}

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum NavMenuAction {
    ClearRecents,
    EmptyTrash,
    Open(segmented_button::Entity),
    OpenWith(segmented_button::Entity),
    OpenInNewTab(segmented_button::Entity),
    OpenInNewWindow(segmented_button::Entity),
    Preview(segmented_button::Entity),
    RunContextAction(segmented_button::Entity, usize),
    RemoveFromSidebar(segmented_button::Entity),
}

impl MenuAction for NavMenuAction {
    type Message = cosmic::Action<Message>;

    fn message(&self) -> Self::Message {
        cosmic::Action::App(Message::NavMenuAction(*self))
    }
}

#[derive(Clone, Copy, Debug)]
enum FinderSidebarActionKind {
    Open,
    OpenWith,
    OpenInNewTab,
    OpenInNewWindow,
    RunContextAction(usize),
    Preview,
    RemoveFromSidebar,
    RemoveFromRecents,
    ClearRecents,
    EmptyTrash,
}

#[derive(Clone, Debug)]
struct FinderSidebarAction {
    location: Location,
    kind: FinderSidebarActionKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SplitterKind {
    Sidebar,
    AiDrawer,
}

/// Messages that are used specifically by our [`App`].
#[derive(Clone, Debug)]
pub enum Message {
    AddToSidebar(Option<Entity>),
    AddToWorkspace(Option<Entity>),
    AiSummarize(Option<Entity>),
    AiExplain(Option<Entity>),
    AgentReply {
        run: u64,
        outcome: Result<yuos_sdk::ai::ChatOutput, String>,
    },
    AgentStepDone {
        run: u64,
        turn: yuos_sdk::ai::AiToolTurn,
        steps: Vec<(String, bool)>,
    },
    AgentStop,
    AiAssistInput(String),
    AiAssistSubmit,
    AiAssistSearchResult(Result<Vec<crate::yuos_glue::ai::SearchHit>, String>),
    AiAssistFindSimilar,
    AskYu,
    ToggleAiDrawer,
    SplitterStart(SplitterKind),
    SplitterMove(f32),
    SplitterRelease,
    SidebarToggleMenu,
    SidebarToggleExpand(PathBuf),
    SidebarToggleRecents,
    WindowDrag,
    WindowMinimize,
    WindowToggleMaximize,
    AiRewrite(Option<Entity>),
    AiRewriteInput(String),
    AiRewriteSubmit,
    AiRewriteResult {
        path: PathBuf,
        outcome: Result<String, String>,
    },
    AiRewriteCopy,
    AiFindSimilar(Option<Entity>),
    AppTheme(AppTheme),
    CloseToast(widget::ToastId),
    Compress(Option<Entity>),
    Config(Config),
    Copy(Option<Entity>),
    CopyPath(Option<Entity>),
    CopyTo(Option<Entity>),
    CopyToResult(DialogResult),
    YuOsSettings(&'static str),
    SetWallpaper(Option<Entity>),
    WallpaperResult(Result<(), String>),
    Cut(Option<Entity>),
    Delete(Option<Entity>),
    DesktopConfig(DesktopConfig),
    DesktopViewOptions,
    DesktopDialogs(bool),
    DialogCancel,
    DialogComplete,
    Eject,
    FileDialogMessage(DialogMessage),
    DialogPush(DialogPage, Option<widget::Id>),
    DialogUpdate(DialogPage),
    DialogUpdateComplete(DialogPage),
    HomeDashboardLoaded(HomeDashboardData),
    HomeDashboardRefresh,
    HomeDashboardShow(bool),
    ExtractHere(Option<Entity>),
    ExtractTo(Option<Entity>),
    ExtractToResult(DialogResult),
    #[cfg(all(feature = "wayland", feature = "desktop-applet"))]
    Focused(window::Id),
    Key(window::Id, Modifiers, Key, Option<SmolStr>),
    LaunchUrl(String),
    MaybeExit,
    ModifiersChanged(window::Id, Modifiers),
    MounterItems(MounterKey, MounterItems),
    MounterActivate(MounterKey, MounterItem),
    MounterUnmount(MounterKey, MounterItem),
    MountResult(MounterKey, MounterItem, Result<bool, String>),
    Mouse(window::Id, mouse::Button),
    MoveTo(Option<Entity>),
    MoveToResult(DialogResult),
    NavBarClose(Entity),
    NavBarContext(Entity),
    NavMenuAction(NavMenuAction),
    FinderSidebarAction(FinderSidebarAction),
    NetworkAuth(MounterKey, String, MounterAuth, mpsc::Sender<MounterAuth>),
    NetworkDriveInput(String),
    NetworkDriveOpenEntityAfterMount {
        entity: Entity,
    },
    NetworkDriveOpenTabAfterMount {
        location: Location,
    },
    NetworkDriveSubmit,
    NetworkResult(MounterKey, String, Result<bool, String>),
    NewItem(Option<Entity>, bool),
    #[cfg(feature = "notify")]
    Notification(Arc<Mutex<notify_rust::NotificationHandle>>),
    NotifyEvents(Vec<DebouncedEvent>),
    NotifyWatcher(WatcherWrapper),
    OpenTerminal(Option<Entity>),
    OpenInNewTab(Option<Entity>),
    OpenInNewWindow(Option<Entity>),
    OpenItemLocation(Option<Entity>),
    OpenWithBrowse,
    OpenWithDialog(Option<Entity>),
    OpenWithSelection(usize),
    #[cfg(all(feature = "wayland", feature = "desktop-applet"))]
    Overlap(window::Id, OverlapNotifyEvent),
    Paste(Option<Entity>),
    PasteContents(PathBuf, ClipboardPaste),
    PasteImage(PathBuf),
    PasteImageContents(PathBuf, ClipboardPasteImage),
    PasteText(PathBuf),
    PasteTextContents(PathBuf, ClipboardPasteText),
    PasteVideo(PathBuf),
    PasteVideoContents(PathBuf, ClipboardPasteVideo),
    CheckClipboard,
    CheckClipboardImage,
    CheckClipboardVideo,
    CheckClipboardText,
    RetryCheckClipboard(ClipboardCache),
    ClipboardCached(ClipboardCache),
    PendingCancel(u64),
    PendingCancelAll,
    PendingComplete(u64, OperationSelection),
    PendingDismiss,
    PendingError(u64, OperationError),
    PendingResults(Vec<(u64, OperationSelection)>, Vec<(u64, OperationError)>),
    PendingPause(u64, bool),
    PendingPauseAll(bool),
    PermanentlyDelete(Option<Entity>),
    AppUninstalled(String, Result<(), String>),
    Preview(Option<Entity>),
    ReorderTab(ReorderEvent),
    RescanRecents,
    RescanTrash,
    RemoveFromRecents(Option<Entity>),
    Rename(Option<Entity>),
    ReplaceResult(ReplaceResult),
    RestoreFromTrash(Option<Entity>),
    SaveSortNames,
    ScrollTab(i16),
    SearchActivate,
    SearchClear,
    SearchInput(String),
    SetShowDetails(bool),
    SetShowRecents(bool),
    SetTypeToSearch(TypeToSearch),
    SystemThemeModeChange,
    Size(window::Id, Size),
    TabActivate(Entity),
    TabNext,
    TabPrev,
    TabClose(Option<Entity>),
    TabConfig(TabConfig),
    TabMessage(Option<Entity>, tab::Message),
    TabNew,
    TabRescan(
        Entity,
        Location,
        Option<Box<tab::Item>>,
        Vec<tab::Item>,
        Option<io::ErrorKind>,
        Option<Vec<PathBuf>>,
    ),
    TabView(Option<Entity>, tab::View),
    TimeConfigChange(TimeConfig),
    ToggleContextPage(ContextPage),
    ToggleFoldersFirst,
    ToggleShowHidden,
    ToggleShowPathBar,
    ToggleShowStatusBar,
    Undo(usize),
    UndoTrash(widget::ToastId, Arc<[PathBuf]>),
    UndoTrashStart(Vec<TrashItem>),
    Quit,
    WindowClose,
    WindowCloseRequested(window::Id),
    WindowMaximize(window::Id, bool),
    WindowNew,
    ZoomDefault(Option<Entity>),
    ZoomIn(Option<Entity>),
    ZoomOut(Option<Entity>),
    DndHoverLocTimeout(Location),
    DndHoverTabTimeout(Entity),
    DndEnterNav(Entity),
    DndExitNav,
    DndEnterTab(Entity, Vec<String>),
    DndExitTab,
    DndDropTab(Entity, Option<ClipboardPaste>, DndAction),
    DndDropNav(Entity, Option<ClipboardPaste>, DndAction),
    Recents,
    SidebarToggleTags,
    SidebarTagMenu(String, Option<cosmic::iced::Point>),
    SidebarPromptNewTag,
    SidebarPromptRenameTag(String),
    SidebarSetTagColor(String, crate::yuos_glue::tags::TagColor),
    SidebarDeleteTag(String),
    DialogDeleteTag(String),
    WorkspacesRefresh,
    WorkspacesLoaded(Vec<crate::yuos_glue::workspace::WorkspaceEntry>),
    #[cfg(all(feature = "wayland", feature = "desktop-applet"))]
    OutputEvent(OutputEvent, WlOutput),
    Cosmic(app::Action),
    None,
    Surface(surface::Action),
    CutPaths(Vec<PathBuf>),
}

impl Message {
    fn uses_hidden_home_items(&self) -> bool {
        matches!(
            self,
            Self::Compress(_)
                | Self::Copy(_)
                | Self::CopyPath(_)
                | Self::CopyTo(_)
                | Self::Cut(_)
                | Self::SetWallpaper(_)
                | Self::Delete(_)
                | Self::ExtractHere(_)
                | Self::ExtractTo(_)
                | Self::MoveTo(_)
                | Self::OpenInNewTab(_)
                | Self::OpenInNewWindow(_)
                | Self::OpenItemLocation(_)
                | Self::OpenWithDialog(_)
                | Self::PermanentlyDelete(_)
                | Self::Preview(_)
                | Self::RemoveFromRecents(_)
                | Self::Rename(_)
                | Self::RestoreFromTrash(_)
                | Self::TabMessage(
                    _,
                    tab::Message::Click(_)
                        | tab::Message::DoubleClick(_)
                        | tab::Message::ClickRelease(_)
                        | tab::Message::ContextAction(_)
                        | tab::Message::ContextToggleTag(_)
                        | tab::Message::ContextNewTag
                        | tab::Message::ContextEditTag(_)
                        | tab::Message::ContextToggleWorkspace(_)
                        | tab::Message::ContextNewWorkspace
                        | tab::Message::ContextOpenWorkspace
                        | tab::Message::ContextMenu(_, _)
                        | tab::Message::Drag(_)
                        | tab::Message::DragEnd
                        | tab::Message::Gallery(_)
                        | tab::Message::GalleryPrevious
                        | tab::Message::GalleryNext
                        | tab::Message::GalleryToggle
                        | tab::Message::ItemDown
                        | tab::Message::ItemLeft
                        | tab::Message::ItemRight
                        | tab::Message::ItemUp
                        | tab::Message::Open(None)
                        | tab::Message::RightClick(_, _)
                        | tab::Message::MiddleClick(_)
                        | tab::Message::RunContextAction(_)
                        | tab::Message::SelectAll
                        | tab::Message::SelectFirst
                        | tab::Message::SelectLast
                )
        )
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ContextPage {
    About,
    AiAssist,
    EditHistory,
    NetworkDrive,
    Preview(Option<Entity>, PreviewKind),
    Settings,
}

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum ArchiveType {
    Tgz,
    #[default]
    Zip,
}

impl ArchiveType {
    pub const fn all() -> &'static [Self] {
        &[Self::Tgz, Self::Zip]
    }

    pub const fn extension(&self) -> &str {
        match self {
            Self::Tgz => ".tgz",
            Self::Zip => ".zip",
        }
    }
}

impl AsRef<str> for ArchiveType {
    fn as_ref(&self) -> &str {
        self.extension()
    }
}

#[derive(Clone, Debug)]
pub enum AiSummaryStatus {
    Loading,
    Ready(String),
    Error(String),
}

enum AgentEntry {
    User(String),
    Reply(String, Vec<markdown::Item>),
    Step(String, bool),
    Note(String),
}

#[derive(serde::Serialize, serde::Deserialize)]
enum SavedEntry {
    User(String),
    Reply(String),
    Step(String, bool),
    Note(String),
}

#[derive(serde::Serialize, serde::Deserialize)]
struct SavedChat {
    entries: Vec<SavedEntry>,
    history: Vec<(bool, String)>,
}

fn agent_chat_path() -> Option<PathBuf> {
    Some(dirs::state_dir()?.join("yuos-files").join("agent-chat.json"))
}

impl AgentChat {
    fn load() -> Self {
        let Some(saved) = agent_chat_path()
            .and_then(|path| fs::read(path).ok())
            .and_then(|data| serde_json::from_slice::<SavedChat>(&data).ok())
        else {
            return Self::default();
        };
        let entries = saved
            .entries
            .into_iter()
            .map(|entry| match entry {
                SavedEntry::User(text) => AgentEntry::User(text),
                SavedEntry::Reply(text) => {
                    let items = markdown::parse(&text).collect();
                    AgentEntry::Reply(text, items)
                }
                SavedEntry::Step(label, ok) => AgentEntry::Step(label, ok),
                SavedEntry::Note(text) => AgentEntry::Note(text),
            })
            .collect();
        let history = saved
            .history
            .into_iter()
            .map(|(user, text)| {
                let role = if user {
                    crate::yuos_glue::agent::Role::User
                } else {
                    crate::yuos_glue::agent::Role::Assistant
                };
                (role, text)
            })
            .collect();
        Self {
            entries,
            history,
            ..Self::default()
        }
    }

    fn save(&self) {
        let Some(path) = agent_chat_path() else {
            return;
        };
        let saved = SavedChat {
            entries: self
                .entries
                .iter()
                .map(|entry| match entry {
                    AgentEntry::User(text) => SavedEntry::User(text.clone()),
                    AgentEntry::Reply(text, _) => SavedEntry::Reply(text.clone()),
                    AgentEntry::Step(label, ok) => SavedEntry::Step(label.clone(), *ok),
                    AgentEntry::Note(text) => SavedEntry::Note(text.clone()),
                })
                .collect(),
            history: self
                .history
                .iter()
                .map(|(role, text)| (*role == crate::yuos_glue::agent::Role::User, text.clone()))
                .collect(),
        };
        let result = path
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| {
                let tmp = path.with_extension("json.tmp");
                fs::write(&tmp, serde_json::to_vec(&saved).unwrap_or_default())?;
                fs::rename(tmp, &path)
            });
        if let Err(err) = result {
            log::warn!("failed to save agent chat: {err}");
        }
    }
}

#[derive(Default)]
struct AgentChat {
    entries: Vec<AgentEntry>,
    history: Vec<(crate::yuos_glue::agent::Role, String)>,
    prompt: String,
    cwd: PathBuf,
    turns: Vec<yuos_sdk::ai::AiToolTurn>,
    run: u64,
    busy: bool,
}

#[derive(Clone, Debug, Default)]
pub enum AiAssistStatus {
    #[default]
    Idle,
    Loading,
    Ready(Vec<crate::yuos_glue::ai::SearchHit>),
    Error(String),
}

#[derive(Clone, Debug)]
pub enum AiRewriteStage {
    Editing,
    Loading,
    Ready(String),
    Error(String),
}

#[derive(Clone, Debug)]
pub enum DialogPage {
    AiSummary {
        path: PathBuf,
        status: AiSummaryStatus,
    },
    AiExplain {
        path: PathBuf,
        status: AiSummaryStatus,
    },
    AiRewrite {
        path: PathBuf,
        instruction: String,
        stage: AiRewriteStage,
    },
    Compress {
        paths: Box<[PathBuf]>,
        to: PathBuf,
        name: String,
        archive_type: ArchiveType,
        password: Option<String>,
    },
    EmptyTrash,
    FailedOperation(u64),
    FailedOperations(Vec<u64>),
    ExtractPassword {
        id: u64,
        password: String,
    },
    MountError {
        mounter_key: MounterKey,
        item: MounterItem,
        error: String,
    },
    NetworkAuth {
        mounter_key: MounterKey,
        uri: String,
        auth: MounterAuth,
        auth_tx: mpsc::Sender<MounterAuth>,
    },
    NetworkError {
        mounter_key: MounterKey,
        uri: String,
        error: String,
    },
    NewItem {
        parent: PathBuf,
        name: String,
        dir: bool,
    },
    NewTag {
        name: String,
        color: crate::yuos_glue::tags::TagColor,
        apply_to: Vec<PathBuf>,
    },
    RenameTag {
        old_name: String,
        name: String,
        color: crate::yuos_glue::tags::TagColor,
    },
    NewWorkspace {
        name: String,
        paths: Vec<PathBuf>,
    },
    RunContextAction {
        action: usize,
        paths: Box<[PathBuf]>,
    },
    OpenWith {
        path: PathBuf,
        mime: mime_guess::Mime,
        selected: usize,
        store_opt: Option<MimeApp>,
    },
    PermanentlyDelete {
        paths: Box<[PathBuf]>,
    },
    UninstallApp {
        path: PathBuf,
        name: String,
        error: Option<String>,
    },
    DeleteTrash {
        items: Vec<TrashItem>,
    },
    RenameItem {
        from: PathBuf,
        parent: PathBuf,
        name: String,
        dir: bool,
    },
    Replace {
        from: Box<tab::Item>,
        to: Box<tab::Item>,
        multiple: bool,
        apply_to_all: bool,
        conflict_count: usize,
        tx: mpsc::Sender<ReplaceResult>,
    },
    SetExecutableAndLaunch {
        path: PathBuf,
    },
    FavoritePathError {
        path: PathBuf,
        entity: Entity,
    },
}

pub struct DialogPages {
    pages: VecDeque<DialogPage>,
}

impl Default for DialogPages {
    fn default() -> Self {
        Self::new()
    }
}

impl DialogPages {
    pub const fn new() -> Self {
        Self {
            pages: VecDeque::new(),
        }
    }

    pub fn front(&self) -> Option<&DialogPage> {
        self.pages.front()
    }

    pub fn front_mut(&mut self) -> Option<&mut DialogPage> {
        self.pages.front_mut()
    }

    pub fn push_back(&mut self, page: DialogPage) -> Task<Message> {
        let task = if self.pages.is_empty() {
            Task::done(cosmic::Action::App(Message::DesktopDialogs(true)))
        } else {
            Task::none()
        };
        self.pages.push_back(page);
        task
    }

    pub fn push_front(&mut self, page: DialogPage) -> Task<Message> {
        let task = if self.pages.is_empty() {
            Task::done(cosmic::Action::App(Message::DesktopDialogs(true)))
        } else {
            Task::none()
        };
        self.pages.push_front(page);
        task
    }

    #[must_use]
    pub fn pop_front(&mut self) -> Option<(DialogPage, Task<Message>)> {
        let page = self.pages.pop_front()?;
        let task = if self.pages.is_empty() {
            Task::done(cosmic::Action::App(Message::DesktopDialogs(false)))
        } else {
            Task::none()
        };
        Some((page, task))
    }

    pub fn update_front(&mut self, page: DialogPage) {
        if !self.pages.is_empty() {
            self.pages[0] = page;
        }
    }
}

pub struct FavoriteIndex(usize);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum MimeAppMatch {
    Exact,
    Related,
    Other,
}

pub struct MounterData(MounterKey, MounterItem);

#[derive(Clone, Debug)]
pub enum WindowKind {
    ContextMenu(Entity, widget::Id),
    Desktop(Entity),
    DesktopViewOptions,
    Dialogs(widget::Id),
    FileDialog(Option<Box<[PathBuf]>>),
    Preview(Option<Entity>, PreviewKind),
}

pub struct WatcherWrapper {
    watcher_opt: Option<Debouncer<RecommendedWatcher, RecommendedCache>>,
}

impl Clone for WatcherWrapper {
    fn clone(&self) -> Self {
        Self { watcher_opt: None }
    }
}

impl fmt::Debug for WatcherWrapper {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WatcherWrapper").finish()
    }
}

impl PartialEq for WatcherWrapper {
    fn eq(&self, _other: &Self) -> bool {
        false
    }
}

struct Window {
    kind: WindowKind,
    modifiers: Modifiers,
}

impl Window {
    fn new(kind: WindowKind) -> Self {
        Self {
            kind,
            modifiers: Modifiers::empty(),
        }
    }
}

// The [`App`] stores application-specific state.
pub struct App {
    core: Core,
    about: About,
    applications_dir: Option<PathBuf>,
    nav_bar_context_id: segmented_button::Entity,
    nav_model: segmented_button::SingleSelectModel,
    tab_model: segmented_button::Model<segmented_button::SingleSelect>,
    config_handler: Option<cosmic_config::Config>,
    state_handler: Option<cosmic_config::Config>,
    config: Config,
    state: State,
    mode: Mode,
    app_themes: Vec<String>,
    compio_tx: mpsc::Sender<Pin<Box<dyn Future<Output = ()> + Send>>>,
    context_page: ContextPage,
    dialog_pages: DialogPages,
    dialog_text_input: widget::Id,
    key_binds: HashMap<KeyBind, Action>,
    margin: FxHashMap<window::Id, (f32, f32, f32, f32)>,
    mime_app_cache: MimeAppCache,
    modifiers: Modifiers,
    mounter_items: FxHashMap<MounterKey, MounterItems>,
    must_save_sort_names: bool,
    network_drive_connecting: Option<(MounterKey, String)>,
    network_drive_input: String,
    ai_assist_input: String,
    ai_assist_status: AiAssistStatus,
    ai_drawer_open: bool,
    sidebar_width: f32,
    ai_drawer_width: f32,
    active_splitter: Option<SplitterKind>,
    agent: AgentChat,
    sidebar_expanded: FxHashSet<PathBuf>,
    sidebar_recents_expanded: bool,
    sidebar_tags_expanded: bool,
    sidebar_tag_menu: Option<(String, cosmic::iced::Point)>,
    workspaces_cache: Vec<crate::yuos_glue::workspace::WorkspaceEntry>,
    #[cfg(feature = "notify")]
    notification_opt: Option<Arc<Mutex<notify_rust::NotificationHandle>>>,
    #[cfg(all(feature = "wayland", feature = "desktop-applet"))]
    overlap: FxHashMap<String, (window::Id, Rectangle)>,
    pending_operation_id: u64,
    pending_operations: BTreeMap<u64, (Operation, Controller)>,
    progress_operations: BTreeSet<u64>,
    complete_operations: BTreeMap<u64, Operation>,
    failed_operations: BTreeMap<u64, (Operation, Controller, String)>,
    home_dashboard: Option<HomeDashboardData>,
    home_dashboard_tabs: FxHashSet<Entity>,
    scrollable_id: widget::Id,
    search_id: widget::Id,
    size: Option<Size>,
    #[cfg(all(feature = "wayland", feature = "desktop-applet"))]
    layer_sizes: FxHashMap<window::Id, Size>,
    #[cfg(all(feature = "wayland", feature = "desktop-applet"))]
    surface_ids: FxHashMap<WlOutput, WindowId>,
    #[cfg(all(feature = "wayland", feature = "desktop-applet"))]
    surface_names: FxHashMap<WindowId, String>,
    toasts: widget::toaster::Toasts<Message>,
    watcher_opt: Option<(
        Debouncer<RecommendedWatcher, RecommendedCache>,
        FxHashSet<PathBuf>,
    )>,
    windows: FxHashMap<window::Id, Window>,
    nav_dnd_hover: Option<(Location, Instant)>,
    tab_dnd_hover: Option<(Entity, Instant)>,
    type_select_prefix: String,
    type_select_last_key: Option<Instant>,
    nav_drag_id: DragId,
    tab_drag_id: DragId,
    auto_scroll_speed: Option<i16>,
    file_dialog_opt: Option<Dialog<Message>>,
    clipboard_cache: ClipboardCache,
}

#[derive(Clone, Debug)]
struct DashboardRecent {
    path: PathBuf,
    display_name: String,
    icon: widget::icon::Handle,
    is_dir: bool,
}

#[derive(Clone, Copy, Debug)]
struct DashboardStorage {
    total: u64,
    free: u64,
    available: u64,
}

#[derive(Clone, Debug)]
pub struct HomeDashboardData {
    recents: Vec<DashboardRecent>,
    storage: Option<DashboardStorage>,
}

impl HomeDashboardData {
    fn recent_files(&self) -> impl Iterator<Item = &DashboardRecent> {
        self.recents.iter().filter(|recent| !recent.is_dir).take(5)
    }
}

impl App {
    /// Returns true if the clipboard cache contains pasteable content
    fn clipboard_has_content(&self) -> bool {
        !matches!(self.clipboard_cache, ClipboardCache::Empty)
    }

    fn push_dialog(&mut self, page: DialogPage, focus_id: Option<widget::Id>) -> Task<Message> {
        let t = self.dialog_pages.push_back(page);
        if let Some(focus_id) = focus_id {
            Task::batch([t, focus(focus_id)])
        } else {
            t
        }
    }

    fn open_file(&mut self, paths: &[impl AsRef<Path>]) -> Task<Message> {
        let mut tasks = Vec::new();

        // Associate all paths to its MIME type
        // This allows handling paths as groups if possible, such as launching a single video
        // player that is passed every path.
        let mut groups: FxHashMap<Mime, Vec<PathBuf>> = FxHashMap::default();
        let mut all_archives = true;
        let supported_archive_types = crate::archive::SUPPORTED_ARCHIVE_TYPES;
        for (mime, path) in paths.iter().map(|path| {
            (
                mime_icon::mime_for_path(path, None, false),
                path.as_ref().to_owned(),
            )
        }) {
            if all_archives && !supported_archive_types.iter().copied().any(|t| mime == t) {
                all_archives = false;
            }
            groups.entry(mime).or_default().push(path);
        }

        if all_archives {
            // Use extract to dialog if all selected paths are supported archives
            return self.extract_to(paths);
        }

        'outer: for (mime, paths) in groups {
            log::debug!("Attempting to launch app\n\tfor: {mime}\n\twith: {paths:?}");

            // First launch apps that can be launched directly
            if mime == "application/x-desktop" {
                #[cfg(feature = "desktop")]
                {
                    // Try opening desktop application
                    Self::launch_desktop_entries(&paths);
                    continue;
                }
            } else if mime == "application/x-executable" || mime == "application/vnd.appimage" {
                // Try opening executable
                for path in paths {
                    let mut command = std::process::Command::new(&path);
                    match spawn_detached(&mut command) {
                        Ok(()) => {}
                        Err(err) => match err.kind() {
                            io::ErrorKind::PermissionDenied => {
                                // If permission is denied, try marking as executable, then running
                                tasks.push(self.push_dialog(
                                    DialogPage::SetExecutableAndLaunch { path },
                                    Some(SET_EXECUTABLE_AND_LAUNCH_CONFIRM_BUTTON_ID.clone()),
                                ));
                            }
                            _ => {
                                log::warn!("failed to execute {}: {}", path.display(), err);
                            }
                        },
                    }
                }
                continue;
            }

            // Try mime apps, which should be faster than xdg-open
            if self.launch_from_mime_cache(&mime, &paths) {
                continue;
            }

            // loop through subclasses if available
            if let Some(mime_sub_classes) = mime_icon::parent_mime_types(&mime) {
                for sub_class in mime_sub_classes {
                    if self.launch_from_mime_cache(&sub_class, &paths) {
                        continue 'outer;
                    }
                }
            }

            // Fall back to using open crate
            for path in paths {
                match open::that_detached(&path) {
                    Ok(()) => {
                        if self.config.show_recents {
                            let _ = recently_used_xbel::update_recently_used(
                                &path,
                                Self::APP_ID.to_string(),
                                "yuos-files".to_string(),
                                None,
                            );
                        }
                    }
                    Err(err) => {
                        log::warn!("failed to open {}: {}", path.display(), err);
                    }
                }
            }
        }

        Task::batch(tasks)
    }

    #[cfg(feature = "desktop")]
    fn launch_desktop_entries(paths: &[impl AsRef<Path>]) {
        use cosmic::desktop::fde::DesktopEntry;
        let locales = cosmic::desktop::fde::get_languages_from_env();

        for path in paths.iter().map(AsRef::as_ref) {
            match DesktopEntry::from_path::<&str>(path, None) {
                Ok(entry) => match entry.exec() {
                    Some(exec) => {
                        match mime_app::exec_to_command(
                            exec,
                            entry.name(&locales).as_deref().unwrap_or_default(),
                            Some(path),
                            &[] as &[&str; 0],
                        ) {
                            Some(commands) => {
                                let cwd_opt = entry.desktop_entry("Path");

                                for mut command in commands {
                                    if let Some(cwd) = cwd_opt {
                                        command.current_dir(cwd);
                                    }

                                    if let Err(err) = spawn_detached(&mut command) {
                                        log::warn!("failed to execute {}: {}", path.display(), err);
                                    }
                                }
                            }
                            None => {
                                log::warn!(
                                    "failed to parse {}: invalid Desktop Entry/Exec",
                                    path.display()
                                );
                            }
                        }
                    }
                    None => {
                        log::warn!(
                            "failed to parse {}: missing Desktop Entry/Exec",
                            path.display()
                        );
                    }
                },
                Err(err) => {
                    log::warn!("failed to parse {}: {}", path.display(), err);
                }
            }
        }
    }

    fn launch_from_mime_cache<P>(&self, mime: &Mime, paths: &[P]) -> bool
    where
        P: std::fmt::Debug + AsRef<Path> + AsRef<std::ffi::OsStr>,
    {
        for app in self.mime_app_cache.get(mime) {
            let Some(commands) = app.command(paths) else {
                continue;
            };
            let len = commands.len();

            for (i, mut command) in commands.into_iter().enumerate() {
                match spawn_detached(&mut command) {
                    Ok(()) => {
                        if self.config.show_recents {
                            for path in paths {
                                let _ = recently_used_xbel::update_recently_used(
                                    &path.into(),
                                    Self::APP_ID.to_string(),
                                    "yuos-files".to_string(),
                                    None,
                                );
                            }
                        }

                        return true;
                    }
                    Err(err) => {
                        // More than one command: The app doesn't support lists of paths so each command
                        // is associated with one instance
                        //
                        // One command: Attempted to launch one app with multiple paths
                        let path = if len > 1 {
                            format!("{:?}", paths.get(i))
                        } else {
                            format!("{paths:?}")
                        };
                        log::warn!("failed to open {:?} with {:?}: {}", path, app.id, err);
                    }
                }
            }
        }

        // No app matched for mimes and paths
        false
    }

    #[cfg(feature = "desktop")]
    fn exec_entry_action(entry: &cosmic::desktop::DesktopEntryData, action: usize) {
        if let Some(action) = entry.desktop_actions.get(action) {
            // Largely copied from COSMIC app library
            let mut exec = shlex::Shlex::new(&action.exec);
            match exec.next() {
                Some(cmd) if !cmd.contains('=') => {
                    let mut proc = tokio::process::Command::new(cmd);
                    proc.args(exec.filter(|arg| !arg.starts_with('%')));
                    let _ = proc.spawn();
                }
                _ => (),
            }
        } else {
            log::warn!(
                "Invalid actions index `{action}` for desktop entry {}",
                entry.name
            );
        }
    }

    fn destination_selection_dialog(
        &mut self,
        paths: &[impl AsRef<Path>],
        on_result: impl Fn(DialogResult) -> Message + 'static,
        title: impl Into<String>,
        accept_label: impl AsRef<str>,
    ) -> Task<Message> {
        if let Some(destination) = paths
            .first()
            .and_then(|first| first.as_ref().parent())
            .map(Path::to_path_buf)
        {
            let (mut dialog, dialog_task) = Dialog::new(
                DialogSettings::new()
                    .kind(DialogKind::OpenFolder)
                    .path(destination),
                Message::FileDialogMessage,
                on_result,
            );
            let set_title_task = dialog.set_title(title);
            dialog.set_accept_label(accept_label);
            self.windows.insert(
                dialog.window_id(),
                Window::new(WindowKind::FileDialog(Some(
                    paths.iter().map(|x| x.as_ref().to_path_buf()).collect(),
                ))),
            );
            self.file_dialog_opt = Some(dialog);
            Task::batch([set_title_task, dialog_task])
        } else {
            Task::none()
        }
    }

    fn extract_to(&mut self, paths: &[impl AsRef<Path>]) -> Task<Message> {
        self.destination_selection_dialog(
            paths,
            Message::ExtractToResult,
            fl!("extract-to-title"),
            fl!("extract-here"),
        )
    }

    fn move_to(&mut self, paths: &[impl AsRef<Path>]) -> Task<Message> {
        self.destination_selection_dialog(
            paths,
            Message::MoveToResult,
            fl!("move-to-title"),
            fl!("move-to-button-label"),
        )
    }

    fn copy_to(&mut self, paths: &[impl AsRef<Path>]) -> Task<Message> {
        self.destination_selection_dialog(
            paths,
            Message::CopyToResult,
            fl!("copy-to-title"),
            fl!("copy-to-button-label"),
        )
    }

    #[cfg(all(feature = "wayland", feature = "desktop-applet"))]
    fn handle_overlap(&mut self) {
        let mut overlaps: FxHashMap<_, _> = self
            .windows
            .keys()
            .map(|k| (*k, (0., 0., 0., 0.)))
            .collect();
        let mut sorted_overlaps: Box<[_]> = self.overlap.values().collect();
        sorted_overlaps
            .sort_by(|a, b| (b.1.width * b.1.height).total_cmp(&(a.1.width * b.1.height)));

        for (w_id, overlap) in sorted_overlaps {
            let Some((bl, br, tl, tr, mut size)) = self.layer_sizes.get(w_id).map(|s| {
                (
                    Rectangle::new(
                        Point::new(0., s.height / 2.),
                        Size::new(s.width / 2., s.height / 2.),
                    ),
                    Rectangle::new(
                        Point::new(s.width / 2., s.height / 2.),
                        Size::new(s.width / 2., s.height / 2.),
                    ),
                    Rectangle::new(Point::new(0., 0.), Size::new(s.width / 2., s.height / 2.)),
                    Rectangle::new(
                        Point::new(s.width / 2., 0.),
                        Size::new(s.width / 2., s.height / 2.),
                    ),
                    *s,
                )
            }) else {
                continue;
            };
            let tl = tl.intersects(overlap);
            let tr = tr.intersects(overlap);
            let bl = bl.intersects(overlap);
            let br = br.intersects(overlap);
            let Some((top, left, bottom, right)) = overlaps.get_mut(w_id) else {
                continue;
            };
            if tl && tr {
                *top += overlap.height;
            }
            if tl && bl {
                *left += overlap.width;
            }
            if bl && br {
                *bottom += overlap.height;
            }
            if tr && br {
                *right += overlap.width;
            }

            let min_dim =
                if overlap.width / size.width.max(1.) > overlap.height / size.height.max(1.) {
                    (0., overlap.height)
                } else {
                    (overlap.width, 0.)
                };
            // just one quadrant with overlap
            if tl && !(tr || bl) {
                *top += min_dim.1;
                *left += min_dim.0;

                size.height -= min_dim.1;
                size.width -= min_dim.0;
            }
            if tr && !(tl || br) {
                *top += min_dim.1;
                *right += min_dim.0;

                size.height -= min_dim.1;
                size.width -= min_dim.0;
            }
            if bl && !(br || tl) {
                *bottom += min_dim.1;
                *left += min_dim.0;

                size.height -= min_dim.1;
                size.width -= min_dim.0;
            }
            if br && !(bl || tr) {
                *bottom += min_dim.1;
                *right += min_dim.0;

                size.height -= min_dim.1;
                size.width -= min_dim.0;
            }
        }
        self.margin = overlaps;
    }

    fn open_tab_entity(
        &mut self,
        location: Location,
        activate: bool,
        selection_paths: Option<Vec<PathBuf>>,
        scrollable_id: widget::Id,
        window_id: Option<window::Id>,
    ) -> (Entity, Task<Message>) {
        let show_home_dashboard = is_home_location(&location)
            && !has_direct_selection(&location, selection_paths.as_deref());
        let mut tab = Tab::new(
            location.clone(),
            self.config.tab,
            self.config.thumb_cfg,
            Some(&self.state.sort_names),
            scrollable_id,
            window_id,
        );
        tab.workspaces_cache = self.workspaces_cache.clone();
        tab.mode = match self.mode {
            Mode::App => tab::Mode::App,
            Mode::Desktop => {
                tab.config.view = tab::View::Grid;
                tab::Mode::Desktop
            }
        };

        let entity = self
            .tab_model
            .insert()
            .text(tab.title())
            .data(tab)
            .closable();

        let entity = if activate {
            entity.activate().id()
        } else {
            entity.id()
        };
        let _ = show_home_dashboard;

        let mut tasks = Vec::with_capacity(4);
        if activate {
            tasks.push(task::widget(unfocus()));
        }
        tasks.push(self.update_title());
        tasks.push(self.update_watcher());
        tasks.push(self.update_tab(entity, location, selection_paths));
        (entity, Task::batch(tasks))
    }

    fn open_tab(
        &mut self,
        location: Location,
        activate: bool,
        selection_paths: Option<Vec<PathBuf>>,
    ) -> Task<Message> {
        self.open_tab_entity(
            location,
            activate,
            selection_paths,
            self.scrollable_id.clone(),
            None,
        )
        .1
    }

    // This wrapper ensures that local folders use trash and remote folders permanently delete with a dialog
    fn delete(&mut self, paths: impl IntoIterator<Item = PathBuf>) -> Task<Message> {
        let mut dialog_paths = Vec::new();
        let mut trash_paths = Vec::new();
        let mut tasks = Vec::new();

        for path in paths {
            // Like macOS, moving an App out of Applications uninstalls it.
            if self.applications_dir.is_some() && path.parent() == self.applications_dir.as_deref() {
                let locales = cosmic::desktop::fde::get_languages_from_env();
                let name = cosmic::desktop::fde::DesktopEntry::from_path(&path, Some(&locales))
                    .ok()
                    .and_then(|entry| entry.name(&locales).map(|name| name.into_owned()))
                    .unwrap_or_else(|| path.file_stem().unwrap_or_default().to_string_lossy().into_owned());
                tasks.push(self.update(Message::DialogPush(
                    DialogPage::UninstallApp { path, name, error: None },
                    None,
                )));
                continue;
            }
            //TODO: is there a smarter way to check this? (like checking for trash folders)
            let can_trash = match path.metadata() {
                Ok(metadata) => matches!(tab::fs_kind(&metadata), tab::FsKind::Local),
                Err(err) => {
                    log::warn!("failed to get metadata for {}: {}", path.display(), err);
                    false
                }
            };
            if can_trash {
                trash_paths.push(path);
            } else {
                dialog_paths.push(path);
            }
        }

        if !dialog_paths.is_empty() {
            tasks.push(self.update(Message::DialogPush(
                DialogPage::PermanentlyDelete {
                    paths: dialog_paths.into_boxed_slice(),
                },
                Some(PERMANENT_DELETE_BUTTON_ID.clone()),
            )));
        }
        if !trash_paths.is_empty() {
            tasks.push(self.operation(Operation::Delete { paths: trash_paths }));
        }
        Task::batch(tasks)
    }

    fn operation(&mut self, operation: Operation) -> Task<Message> {
        let id = self.pending_operation_id;
        let controller = Controller::default();
        let compio_tx = self.compio_tx.clone();

        self.pending_operation_id += 1;
        if operation.show_progress_notification() {
            self.progress_operations.insert(id);
        }
        self.pending_operations
            .insert(id, (operation.clone(), controller.clone()));

        // Use a task to send operations to the compio runtime thread.
        cosmic::Task::stream(cosmic::iced::stream::channel(4, move |msg_tx| async move {
            let (tx, rx) = tokio::sync::oneshot::channel();

            let msg_tx = Arc::new(tokio::sync::Mutex::new(msg_tx));

            let msg_tx_clone = msg_tx.clone();

            _ = compio_tx
                .send(Box::pin(async move {
                    let msg = match operation.perform(&msg_tx_clone, controller).await {
                        Ok(result_paths) => Message::PendingComplete(id, result_paths),
                        Err(err) => Message::PendingError(id, err),
                    };

                    _ = tx.send(msg);
                }))
                .await;

            if let Ok(msg) = rx.await {
                let _ = msg_tx.lock().await.send(msg).await;
            }
        }))
        .map(cosmic::Action::App)
    }

    /// Will join operations together into a single task that will return a single
    /// Message::PendingResults message when all operations are complete.
    fn join_operations(&mut self, operations: Vec<Operation>) -> Task<Message> {
        Task::batch(
            operations
                .into_iter()
                .map(|operation| self.operation(operation)),
        )
        .collect()
        .map(|messages| {
            let results = messages.into_iter().fold(
                Message::PendingResults(Vec::new(), Vec::new()),
                |mut acc, message| {
                    if let Message::PendingResults(completed, errors) = &mut acc {
                        match message {
                            cosmic::Action::App(Message::PendingComplete(id, selection)) => {
                                completed.push((id, selection));
                            }
                            cosmic::Action::App(Message::PendingError(id, err)) => {
                                errors.push((id, err));
                            }
                            _ => {}
                        }
                    }
                    acc
                },
            );
            cosmic::Action::App(results)
        })
    }

    fn handle_completed_operations(
        &mut self,
        completed: Vec<(u64, OperationSelection)>,
    ) -> Task<Message> {
        let mut commands = Vec::with_capacity(4 * completed.len());
        let mut op_sel = OperationSelection::default();
        for (id, op_sel_pending) in completed {
            op_sel.ignored.extend(op_sel_pending.ignored);
            op_sel.selected.extend(op_sel_pending.selected);
            if let Some((op, _)) = self.pending_operations.remove(&id) {
                // Show toast for some operations
                if let Some(description) = op.toast() {
                    if let Operation::Delete { ref paths } = op {
                        let paths: Arc<[PathBuf]> = Arc::from(paths.as_slice());
                        commands.push(
                            self.toasts
                                .push(
                                    widget::toaster::Toast::new(description)
                                        .action(fl!("undo"), move |tid| {
                                            Message::UndoTrash(tid, paths.clone())
                                        }),
                                )
                                .map(cosmic::Action::App),
                        );
                    } else {
                        commands.push(
                            self.toasts
                                .push(widget::toaster::Toast::new(description))
                                .map(cosmic::Action::App),
                        );
                    }
                }

                // If a favorite for a path has been renamed or moved, update it.
                if let Operation::Rename { ref from, ref to } = op {
                    if self.update_favorites([(from, to)].as_slice()) {
                        commands.push(self.update_config());
                    }
                } else if let Operation::Move {
                    ref paths, ref to, ..
                } = op
                {
                    let path_changes: Box<[_]> = paths
                        .iter()
                        .filter_map(|from| from.file_name().map(|name| (from, to.join(name))))
                        .collect();
                    if self.update_favorites(&path_changes) {
                        commands.push(self.update_config());
                    }
                }

                if matches!(op, Operation::RemoveFromRecents { .. }) {
                    commands.push(self.rescan_recents());
                }

                self.complete_operations.insert(id, op);
            }
        }
        // Close progress notification if all relevant operations are finished
        if !self
            .pending_operations
            .values()
            .any(|(op, _)| op.show_progress_notification())
        {
            self.progress_operations.clear();
        }
        // Potentially show a notification
        commands.push(self.update_notification());
        // Rescan and select based on operation
        commands.push(self.rescan_operation_selection(op_sel));
        // Manually rescan any trash tabs after any operation is completed
        commands.push(self.rescan_trash());

        Task::batch(commands)
    }

    fn handle_operation_errors(&mut self, errors: Vec<(u64, OperationError)>) -> Task<Message> {
        let mut tasks = Vec::new();
        let mut failed = Vec::new();
        for (id, err) in errors.into_iter() {
            if let Some((op, controller)) = self.pending_operations.remove(&id) {
                // Only show dialog if not cancelled
                if !controller.is_cancelled() {
                    match err.kind {
                        OperationErrorType::Generic(_) => failed.push(id),
                        OperationErrorType::PasswordRequired => {
                            tasks.push(self.dialog_pages.push_back(DialogPage::ExtractPassword {
                                id,
                                password: String::new(),
                            }));
                        }
                    }
                }

                // Remove from progress
                self.progress_operations.remove(&id);
                self.failed_operations
                    .insert(id, (op, controller, err.to_string()));
            }
        }
        if !failed.is_empty() {
            tasks.push(
                self.dialog_pages
                    .push_back(DialogPage::FailedOperations(failed)),
            );
            tasks.push(widget::text_input::focus(self.dialog_text_input.clone()));
        }

        // Close progress notification if all relevant operations are finished
        if !self
            .pending_operations
            .values()
            .any(|(op, _)| op.show_progress_notification())
        {
            self.progress_operations.clear();
        }
        // Manually rescan any trash tabs after any operation is completed
        tasks.push(self.rescan_trash());
        Task::batch(tasks)
    }

    fn remove_window(&mut self, id: &window::Id) {
        if let Some(window) = self.windows.remove(id) {
            match window.kind {
                WindowKind::ContextMenu(entity, _) => {
                    // Close context menu
                    if let Some(tab) = self.tab_model.data_mut::<Tab>(entity) {
                        tab.context_menu = None;
                    }
                }
                WindowKind::Desktop(entity) => {
                    // Remove the tab from the tab model
                    self.tab_model.remove(entity);
                }
                _ => {}
            }
        }
    }

    fn rescan_operation_selection(&mut self, op_sel: OperationSelection) -> Task<Message> {
        log::info!("rescan_operation_selection {op_sel:?}");
        let entity = self.tab_model.active();
        let Some(tab) = self.tab_model.data::<Tab>(entity) else {
            return Task::none();
        };
        let Some(items) = tab.items_opt() else {
            return Task::none();
        };
        for item in items {
            if item.selected {
                if let Some(path) = item.path_opt()
                    && (op_sel.selected.contains(path) || op_sel.ignored.contains(path))
                {
                    // Ignore if path in selected or ignored paths
                    continue;
                }

                // Return if there is a previous selection not matching
                return Task::none();
            }
        }
        self.update_tab(entity, tab.location.clone(), Some(op_sel.selected))
    }

    fn update_tab(
        &mut self,
        entity: Entity,
        location: Location,
        selection_paths: Option<Vec<PathBuf>>,
    ) -> Task<Message> {
        if let Location::Search(_, term, ..) = location {
            self.search_set(entity, Some(term), selection_paths)
        } else {
            self.rescan_tab(entity, location, selection_paths)
        }
    }

    fn rescan_tab(
        &mut self,
        entity: Entity,
        location: Location,
        selection_paths: Option<Vec<PathBuf>>,
    ) -> Task<Message> {
        log::info!("rescan_tab {entity:?} {location:?} {selection_paths:?}");
        let icon_sizes = self.config.tab.icon_sizes;
        let mounter_items = self.mounter_items.clone();

        Task::future(async move {
            let location2 = location.clone();
            match tokio::task::spawn_blocking(move || location2.scan(icon_sizes)).await {
                Ok((parent_item_opt, mut items, scan_error_opt)) => {
                    #[cfg(feature = "gvfs")]
                    {
                        let mounter_paths: Box<[_]> = mounter_items
                            .values()
                            .flatten()
                            .filter_map(MounterItem::path)
                            .collect();
                        if !mounter_paths.is_empty() {
                            for item in &mut items {
                                item.is_mount_point =
                                    item.path_opt().is_some_and(|p| mounter_paths.contains(p));
                            }
                        }
                    }

                    cosmic::action::app(Message::TabRescan(
                        entity,
                        location,
                        parent_item_opt,
                        items,
                        scan_error_opt,
                        selection_paths,
                    ))
                }
                Err(err) => {
                    log::warn!("failed to rescan: {err}");
                    cosmic::action::none()
                }
            }
        })
    }

    fn rescan_trash(&mut self) -> Task<Message> {
        let needs_reload: Box<[_]> = self
            .tab_model
            .iter()
            .filter_map(|entity| {
                let tab = self.tab_model.data::<Tab>(entity)?;
                tab.location
                    .is_trash()
                    .then_some((entity, tab.location.clone()))
            })
            .collect();

        let commands = needs_reload
            .into_iter()
            .map(|(entity, location)| self.update_tab(entity, location, None));

        Task::batch(commands)
    }

    fn rescan_recents(&mut self) -> Task<Message> {
        let needs_reload: Box<[_]> = self
            .tab_model
            .iter()
            .filter_map(|entity| {
                let tab = self.tab_model.data::<Tab>(entity)?;
                tab.location
                    .is_recents()
                    .then_some((entity, tab.location.clone()))
            })
            .collect();

        let mut commands: Vec<_> = needs_reload
            .into_iter()
            .map(|(entity, location)| self.update_tab(entity, location, None))
            .collect();
        commands.push(self.refresh_home_dashboard());

        Task::batch(commands)
    }

    fn rescan_tag_tabs(&mut self) -> Task<Message> {
        let needs_reload: Box<[_]> = self
            .tab_model
            .iter()
            .filter_map(|entity| {
                let tab = self.tab_model.data::<Tab>(entity)?;
                tab.location
                    .is_tag()
                    .then_some((entity, tab.location.clone()))
            })
            .collect();

        Task::batch(
            needs_reload
                .into_iter()
                .map(|(entity, location)| self.update_tab(entity, location, None)),
        )
    }

    fn apply_workspaces_cache(
        &mut self,
        entries: Vec<crate::yuos_glue::workspace::WorkspaceEntry>,
    ) {
        self.workspaces_cache = entries;
        let entities: Vec<Entity> = self.tab_model.iter().collect();
        for entity in entities {
            if let Some(tab) = self.tab_model.data_mut::<Tab>(entity) {
                tab.workspaces_cache = self.workspaces_cache.clone();
            }
        }
    }

    fn sidebar_tag_popover(&self, tag_name: &str) -> Element<'_, Message> {
        use crate::yuos_glue::tags::{self, TagColor};

        let current_color = tags::all_tags()
            .into_iter()
            .find(|t| t.name == tag_name)
            .map(|t| t.color)
            .unwrap_or(TagColor::Blue);

        let mut swatches: Vec<Element<'_, Message>> = Vec::with_capacity(TagColor::ALL.len());
        for color in TagColor::ALL {
            let is_current = current_color == color;
            let mark = if is_current { "✓" } else { "" };
            let target_name = tag_name.to_string();
            swatches.push(
                widget::button::custom(
                    widget::container(widget::text::text(mark).size(9.5))
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center),
                )
                .width(Length::Fixed(18.0))
                .height(Length::Fixed(18.0))
                .padding(0)
                .class(crate::glass::tag_swatch_button(color.rgb(), is_current))
                .on_press(Message::SidebarSetTagColor(target_name, color))
                .into(),
            );
        }
        let color_row = widget::container(
            widget::row::with_children(swatches)
                .align_y(Alignment::Center)
                .spacing(6),
        )
        .padding([6, 8, 4, 8]);

        let divider = || -> Element<'_, Message> {
            widget::container(
                cosmic::iced::widget::rule::horizontal(1).class(crate::glass::divider_rule()),
            )
            .padding([3, 6])
            .into()
        };

        let make_btn = |label: String, msg: Message| -> Element<'_, Message> {
            widget::button::custom(
                widget::text::text(label)
                    .size(13)
                    .line_height(cosmic::iced::widget::text::LineHeight::Absolute(18.0.into())),
            )
            .width(Length::Fill)
            .padding([4, 8])
            .class(crate::glass::menu_item_button())
            .on_press(msg)
            .into()
        };

        let panel = widget::container(widget::column::with_children([
            color_row.into(),
            divider(),
            make_btn(
                format!("Rename \"{tag_name}\"…"),
                Message::SidebarPromptRenameTag(tag_name.to_string()),
            ),
            make_btn(
                format!("Delete Tag \"{tag_name}\""),
                Message::SidebarDeleteTag(tag_name.to_string()),
            ),
            divider(),
            make_btn(
                fl!("open-in-new-tab"),
                Message::FinderSidebarAction(FinderSidebarAction {
                    location: Location::Tag(tag_name.to_string()),
                    kind: FinderSidebarActionKind::OpenInNewTab,
                }),
            ),
            make_btn("New Tag…".to_string(), Message::SidebarPromptNewTag),
        ]))
        .padding(5)
        .style(crate::glass::menu)
        .width(Length::Fixed(228.0));

        crate::mouse_area::MouseArea::new(panel)
            .on_press(|_| Message::None)
            .on_right_press(|_| Message::None)
            .into()
    }

    fn refresh_home_dashboard(&self) -> Task<Message> {
        let icon_sizes = self.config.tab.icon_sizes;
        let show_recents = self.config.show_recents;
        Task::future(async move {
            match tokio::task::spawn_blocking(move || {
                let recents = if show_recents {
                    tab::scan_recents(icon_sizes)
                        .into_iter()
                        .filter_map(|item| {
                            Some(DashboardRecent {
                                path: item.path_opt()?.clone(),
                                display_name: item.display_name,
                                icon: item.icon_handle_list_condensed,
                                is_dir: item.metadata.is_dir(),
                            })
                        })
                        .collect()
                } else {
                    Vec::new()
                };
                let storage = crate::gui_user_path(dirs::home_dir())
                    .as_deref()
                    .and_then(finder_storage_usage);
                HomeDashboardData { recents, storage }
            })
            .await
            {
                Ok(data) => cosmic::action::app(Message::HomeDashboardLoaded(data)),
                Err(err) => {
                    log::warn!("failed to load Home dashboard data: {err}");
                    cosmic::action::none()
                }
            }
        })
    }

    fn home_dashboard_active(&self) -> bool {
        let entity = self.tab_model.active();
        self.home_dashboard_tabs.contains(&entity)
            && self
                .tab_model
                .data::<Tab>(entity)
                .is_some_and(|tab| is_home_location(&tab.location))
    }

    fn search_get(&self) -> Option<&str> {
        let entity = self.tab_model.active();
        let tab = self.tab_model.data::<Tab>(entity)?;
        match &tab.location {
            Location::Search(_, term, ..) => Some(term),
            _ => None,
        }
    }

    fn search_set_active(&mut self, term_opt: Option<String>) -> Task<Message> {
        let entity = self.tab_model.active();
        self.search_set(entity, term_opt, None)
    }

    fn search_set(
        &mut self,
        tab: Entity,
        term_opt: Option<String>,
        selection_paths: Option<Vec<PathBuf>>,
    ) -> Task<Message> {
        let mut title_location_opt = None;
        if let Some(tab) = self.tab_model.data_mut::<Tab>(tab) {
            let location_opt = match term_opt {
                Some(term) => {
                    let search_location = if let Some(path) = tab.location.path_opt() {
                        Some(SearchLocation::Path(path.clone()))
                    } else if tab.location.is_recents() {
                        Some(SearchLocation::Recents)
                    } else if tab.location.is_trash() {
                        Some(SearchLocation::Trash)
                    } else {
                        None
                    };

                    search_location.map(|search_location| {
                        (
                            Location::Search(
                                search_location,
                                term,
                                tab.config.show_hidden,
                                Instant::now(),
                            ),
                            true,
                        )
                    })
                }
                None => match &tab.location {
                    Location::Search(search_location, ..) => match search_location {
                        SearchLocation::Path(path) => Some((Location::Path(path.clone()), false)),
                        SearchLocation::Recents => Some((Location::Recents, false)),
                        SearchLocation::Trash => Some((Location::Trash, false)),
                    },
                    _ => None,
                },
            };
            if let Some((location, focus_search)) = location_opt {
                tab.change_location(&location, None);
                title_location_opt = Some((tab.title(), tab.location.clone(), focus_search));
            }
        }
        if let Some((title, location, focus_search)) = title_location_opt {
            self.tab_model.text_set(tab, title);
            return Task::batch([
                self.update_title(),
                self.update_watcher(),
                self.rescan_tab(tab, location, selection_paths),
                if focus_search {
                    widget::text_input::focus(self.search_id.clone())
                } else {
                    Task::none()
                },
            ]);
        }
        Task::none()
    }

    fn selected_paths(
        &self,
        entity_opt: Option<Entity>,
    ) -> impl Iterator<Item = PathBuf> + use<'_> {
        let entity = entity_opt.unwrap_or_else(|| self.tab_model.active());
        let hide_selection = self.home_dashboard_tabs.contains(&entity)
            && self
                .tab_model
                .data::<Tab>(entity)
                .is_some_and(|tab| is_home_location(&tab.location));
        self.tab_model
            .data::<Tab>(entity)
            .into_iter()
            .flat_map(|tab| {
                tab.selected_locations()
                    .into_iter()
                    .filter_map(Location::into_path_opt)
            })
            .filter(move |_| !hide_selection)
    }

    fn set_cut(&mut self, entity_opt: Option<Entity>) {
        let entity = entity_opt.unwrap_or_else(|| self.tab_model.active());
        if let Some(tab) = self.tab_model.data_mut::<Tab>(entity) {
            tab.cut_selected();
        }
    }

    fn update_config(&mut self) -> Task<Message> {
        self.update_nav_model();
        // Tabs are collected first to placate the borrowck
        let tabs: Box<[_]> = self.tab_model.iter().collect();
        // Update main conf and each tab with the new config
        let commands = std::iter::once(cosmic::command::set_theme(self.config.app_theme.theme()))
            .chain(tabs.into_iter().map(|entity| {
                self.update(Message::TabMessage(
                    Some(entity),
                    tab::Message::Config(self.config.tab),
                ))
            }));
        Task::batch(commands)
    }

    fn update_desktop(&mut self) -> Task<Message> {
        let needs_reload: Box<[_]> = (self.tab_model.iter())
            .filter_map(|entity| {
                let tab = self.tab_model.data::<Tab>(entity)?;
                if let Location::Desktop(path, output, _) = &tab.location {
                    Some((
                        entity,
                        Location::Desktop(path.clone(), output.clone(), self.config.desktop),
                    ))
                } else {
                    None
                }
            })
            .collect();

        let mut commands = Vec::with_capacity(needs_reload.len());
        for (entity, location) in needs_reload {
            if let Some(tab) = self.tab_model.data_mut::<Tab>(entity) {
                tab.location = location.clone();
            }
            commands.push(self.update_tab(entity, location, None));
        }
        Task::batch(commands)
    }

    fn activate_nav_model_location(&mut self, location: &Location) {
        let nav_bar_id = self.nav_model.iter().find(|&id| {
            self.nav_model
                .data::<Location>(id)
                .is_some_and(|l| l == location)
        });

        if let Some(id) = nav_bar_id {
            self.nav_model.activate(id);
        } else {
            let active = self.nav_model.active();
            segmented_button::Selectable::deactivate(&mut self.nav_model, active);
        }
    }

    fn close_context_menus(&mut self) -> Task<Message> {
        self.sidebar_tag_menu = None;
        let active = self.tab_model.active();
        if let Some(tab) = self.tab_model.data_mut::<Tab>(active) {
            tab.location_context_menu_index = None;
            if tab.context_menu.is_some() {
                return self.update(Message::TabMessage(
                    Some(active),
                    tab::Message::ContextMenu(None, None),
                ));
            }
        }

        Task::none()
    }

    fn update_nav_model(&mut self) {
        let mut nav_model = segmented_button::ModelBuilder::default();

        if self.config.show_recents {
            nav_model = nav_model.insert(|b| {
                b.text(fl!("recents"))
                    .icon(icon::from_name("document-open-recent-symbolic"))
                    .data(Location::Recents)
            });
        }

        for (favorite_i, favorite) in self.config.favorites.iter().enumerate() {
            if let Some(path) = favorite.path_opt() {
                let name = if matches!(favorite, Favorite::Home) {
                    fl!("home")
                } else if let Favorite::Network { name, .. } = favorite {
                    name.clone()
                } else if let Some(file_name) = path.file_name().and_then(|x| x.to_str()) {
                    file_name.to_string()
                } else {
                    fl!("filesystem")
                };
                nav_model = nav_model.insert(move |b| {
                    b.text(name.clone())
                        .icon(
                            icon::icon(if path.is_dir() {
                                tab::folder_icon_symbolic(&path, 16)
                            } else {
                                icon::from_name("text-x-generic-symbolic").size(16).handle()
                            })
                            .size(16),
                        )
                        .data(match favorite {
                            Favorite::Network { uri, name, path } => {
                                Location::Network(uri.clone(), name.clone(), Some(path.to_owned()))
                            }
                            _ => Location::Path(path.clone()),
                        })
                        .data(FavoriteIndex(favorite_i))
                });
            }
        }

        nav_model = nav_model.insert(|b| {
            b.text(fl!("trash"))
                .icon(icon::icon(Trash::icon_symbolic(16)))
                .data(Location::Trash)
                .divider_above()
        });

        if !MOUNTERS.is_empty() {
            nav_model = nav_model.insert(|b| {
                b.text(fl!("networks"))
                    .icon(icon::icon(
                        icon::from_name("network-workgroup-symbolic")
                            .size(16)
                            .handle(),
                    ))
                    .data(Location::Network(
                        "network:///".to_string(),
                        fl!("networks"),
                        None,
                    ))
                    .divider_above()
            });
        }

        // Collect all mounter items
        let mut nav_items = Vec::new();
        for (key, items) in &self.mounter_items {
            nav_items.extend(items.iter().map(|item| (*key, item)));
        }
        // Sort by name lexically
        nav_items.sort_by(|a, b| LANGUAGE_SORTER.compare(&a.1.name(), &b.1.name()));
        // Add items to nav model
        for (i, (key, item)) in nav_items.into_iter().enumerate() {
            nav_model = nav_model.insert(|mut b| {
                b = b.text(item.name()).data(MounterData(key, item.clone()));
                let uri = item.uri();
                if let Some(path) = item.path() {
                    if item.is_remote() {
                        b = b.data(Location::Network(uri, item.name(), Some(path)));
                    } else {
                        b = b.data(Location::Path(path));
                    }
                } else if !uri.is_empty() {
                    b = b.data(Location::Network(uri, item.name(), None));
                }
                if let Some(icon) = item.icon(true) {
                    b = b.icon(icon::icon(icon).size(16));
                }
                if item.is_mounted() {
                    b = b.closable();
                }
                if i == 0 {
                    b = b.divider_above();
                }
                b
            });
        }

        self.nav_model = nav_model.build();

        let tab_entity = self.tab_model.active();
        if let Some(tab) = self.tab_model.data::<Tab>(tab_entity) {
            self.activate_nav_model_location(&tab.location.clone());
        }
    }

    fn update_notification(&mut self) -> Task<Message> {
        // Handle closing notification if there are no operations
        if self.pending_operations.is_empty() {
            #[cfg(feature = "notify")]
            if let Some(notification_arc) = self.notification_opt.take() {
                return Task::future(async move {
                    tokio::task::spawn_blocking(move || {
                        //TODO: this is nasty
                        let notification_mutex = Arc::try_unwrap(notification_arc).unwrap();
                        let notification = notification_mutex.into_inner().unwrap();
                        notification.close();
                    })
                    .await
                    .unwrap();
                    cosmic::action::app(Message::MaybeExit)
                });
            }
        }

        Task::none()
    }

    fn update_title(&mut self) -> Task<Message> {
        let window_title = match self.tab_model.text(self.tab_model.active()) {
            Some(tab_title) => format!("{tab_title} — {}", fl!("yuos-files")),
            None => fl!("yuos-files"),
        };
        if let Some(window_id) = self.core.main_window_id() {
            self.set_window_title(window_title, window_id)
        } else {
            Task::none()
        }
    }

    fn update_watcher(&mut self) -> Task<Message> {
        if let Some((mut watcher, old_paths)) = self.watcher_opt.take() {
            let new_paths: FxHashSet<_> = self
                .tab_model
                .iter()
                .filter_map(|entity| {
                    let tab = self.tab_model.data::<Tab>(entity)?;
                    tab.location.path_opt().cloned()
                })
                .collect();

            // Unwatch paths no longer used
            for path in &old_paths {
                if !new_paths.contains(path) {
                    match watcher.unwatch(path) {
                        Ok(()) => {
                            log::debug!("unwatching {}", path.display());
                        }
                        Err(err) => {
                            log::debug!("failed to unwatch {}: {}", path.display(), err);
                        }
                    }
                }
            }

            // Watch new paths
            for path in &new_paths {
                if !old_paths.contains(path) {
                    match watcher.watch(path, notify::RecursiveMode::NonRecursive) {
                        Ok(()) => {
                            log::debug!("watching {}", path.display());
                        }
                        Err(err) => {
                            log::debug!("failed to watch {}: {}", path.display(), err);
                        }
                    }
                }
            }

            self.watcher_opt = Some((watcher, new_paths));
        }

        //TODO: should any of this run in a command?
        Task::none()
    }

    fn ai_assist(&self) -> Element<'_, Message> {
        let cosmic_theme::Spacing {
            space_xxs,
            space_xs,
            space_s,
            ..
        } = theme::spacing();

        let selection_count = self.selected_paths(None).count();
        let mut actions = widget::row::with_capacity(4)
            .spacing(space_xs)
            .align_y(Alignment::Center);

        let summarize_btn = widget::button::standard(fl!("ai-assist-action-summarize"));
        let explain_btn = widget::button::standard(fl!("ai-assist-action-explain"));
        let similar_btn = widget::button::standard(fl!("ai-assist-action-find-similar"));
        actions = if selection_count >= 1 {
            actions
                .push(summarize_btn.on_press(Message::AiSummarize(None)))
                .push(explain_btn.on_press(Message::AiExplain(None)))
                .push(similar_btn.on_press(Message::AiAssistFindSimilar))
        } else {
            actions
                .push(summarize_btn)
                .push(explain_btn)
                .push(similar_btn)
        };

        let hint: Option<Element<'_, Message>> = if selection_count == 0 {
            Some(widget::text::caption(fl!("ai-assist-no-selection")).into())
        } else {
            None
        };

        let body: Element<'_, Message> = match &self.ai_assist_status {
            AiAssistStatus::Idle => widget::text::body(fl!("ai-assist-empty")).into(),
            AiAssistStatus::Loading => widget::text::body(fl!("ai-assist-loading")).into(),
            AiAssistStatus::Error(err) => widget::column::with_children(vec![
                widget::text::body(fl!("ai-assist-error")).into(),
                widget::text::caption(err.clone()).into(),
            ])
            .spacing(space_xxs)
            .into(),
            AiAssistStatus::Ready(hits) if hits.is_empty() => {
                widget::text::body(fl!("ai-assist-empty-results")).into()
            }
            AiAssistStatus::Ready(hits) => {
                let mut list = widget::column::with_capacity(hits.len()).spacing(space_xs);
                for hit in hits {
                    let name = hit
                        .path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| hit.path.to_string_lossy().into_owned());
                    let parent_dir = hit.path.parent().map(|p| p.to_path_buf());
                    let mut col = widget::column::with_capacity(3).spacing(space_xxs);
                    let header: Element<'_, Message> = if let Some(parent) = parent_dir {
                        widget::button::link(name)
                            .on_press(Message::TabMessage(
                                None,
                                tab::Message::Location(Location::Path(parent)),
                            ))
                            .padding(0)
                            .trailing_icon(true)
                            .into()
                    } else {
                        widget::text::body(name).into()
                    };
                    col = col.push(header);
                    let snippet = hit.snippet.trim();
                    if !snippet.is_empty() {
                        col = col.push(widget::text::caption(snippet.to_string()));
                    }
                    col = col.push(widget::text::caption(hit.path.display().to_string()));
                    list = list.push(col);
                }
                widget::scrollable(list).height(Length::Fill).into()
            }
        };

        let mut children: Vec<Element<'_, Message>> = Vec::with_capacity(5);
        children.push(widget::text::caption(fl!("ai-assist-description")).into());
        children.push(actions.into());
        if let Some(hint) = hint {
            children.push(hint);
        }
        children.push(widget::divider::horizontal::light().into());
        children.push(body);

        widget::column::with_children(children)
            .spacing(space_s)
            .into()
    }

    fn network_drive(&self) -> Element<'_, Message> {
        let cosmic_theme::Spacing {
            space_xxs, space_m, ..
        } = theme::spacing();
        let mut table = widget::column::with_capacity(8);
        for (i, line) in fl!("network-drive-schemes").lines().enumerate() {
            let mut row = widget::row::with_capacity(2);
            for part in line.split(',') {
                row = row.push(
                    widget::container(if i == 0 {
                        widget::text::heading(part.to_string())
                    } else {
                        widget::text::body(part.to_string())
                    })
                    .width(Length::Fill)
                    .padding(space_xxs),
                );
            }
            table = table.push(row);
            if i == 0 {
                table = table.push(widget::divider::horizontal::light());
            }
        }
        widget::column::with_children([
            widget::text::body(fl!("network-drive-description")).into(),
            table.into(),
        ])
        .spacing(space_m)
        .into()
    }

    fn desktop_view_options(&self) -> Element<'_, Message> {
        let cosmic_theme::Spacing {
            space_m, space_l, ..
        } = theme::spacing();
        let config = self.config.desktop;

        let show_on_desktop = settings::section()
            .title(fl!("show-on-desktop"))
            .add(
                settings::item::builder(fl!("desktop-folder-content")).toggler(
                    config.show_content,
                    move |show_content| {
                        Message::DesktopConfig(DesktopConfig {
                            show_content,
                            ..config
                        })
                    },
                ),
            )
            .add(settings::item::builder(fl!("mounted-drives")).toggler(
                config.show_mounted_drives,
                move |show_mounted_drives| {
                    Message::DesktopConfig(DesktopConfig {
                        show_mounted_drives,
                        ..config
                    })
                },
            ))
            .add(settings::item::builder(fl!("trash-folder-icon")).toggler(
                config.show_trash,
                move |show_trash| {
                    Message::DesktopConfig(DesktopConfig {
                        show_trash,
                        ..config
                    })
                },
            ));

        let icon_size = config.icon_size;
        let grid_spacing = config.grid_spacing;
        let icon_size_and_spacing = settings::section()
            .title(fl!("icon-size-and-spacing"))
            .add(
                settings::item::builder(fl!("icon-size"))
                    .description(format!("{icon_size}%"))
                    .control(
                        widget::slider(50..=500, icon_size.get(), move |new_value| {
                            Message::DesktopConfig(DesktopConfig {
                                icon_size: NonZeroU16::new(new_value).unwrap_or(icon_size),
                                ..config
                            })
                        })
                        .step(25u16),
                    ),
            )
            .add(
                settings::item::builder(fl!("grid-spacing"))
                    .description(format!("{grid_spacing}%"))
                    .control(
                        widget::slider(50..=500, grid_spacing.get(), move |new_value| {
                            Message::DesktopConfig(DesktopConfig {
                                grid_spacing: NonZeroU16::new(new_value).unwrap_or(grid_spacing),
                                ..config
                            })
                        })
                        .step(25u16),
                    ),
            );

        widget::column::with_capacity(2)
            .padding([0, space_l, space_l, space_l])
            .spacing(space_m)
            .push(show_on_desktop)
            .push(icon_size_and_spacing)
            .into()
    }

    fn edit_history(&self) -> Element<'_, Message> {
        let cosmic_theme::Spacing { space_m, .. } = theme::spacing();

        let mut children = Vec::new();

        //TODO: get height from theme?
        let progress_bar_height = Length::Fixed(4.0);

        if !self.pending_operations.is_empty() {
            let mut section = widget::settings::section().title(fl!("pending"));
            for (id, (op, controller)) in self.pending_operations.iter().rev() {
                let progress = controller.progress();
                section = section.add(widget::column::with_children([
                    widget::row::with_children([
                        widget::determinate_linear(progress)
                            .width(Length::Fill)
                            .girth(progress_bar_height)
                            .into(),
                        if controller.is_paused() {
                            widget::tooltip(
                                widget::button::icon(icon::from_name(
                                    "media-playback-start-symbolic",
                                ))
                                .on_press(Message::PendingPause(*id, false))
                                .padding(8),
                                widget::text::body(fl!("resume")),
                                widget::tooltip::Position::Top,
                            )
                            .into()
                        } else {
                            widget::tooltip(
                                widget::button::icon(icon::from_name(
                                    "media-playback-pause-symbolic",
                                ))
                                .on_press(Message::PendingPause(*id, true))
                                .padding(8),
                                widget::text::body(fl!("pause")),
                                widget::tooltip::Position::Top,
                            )
                            .into()
                        },
                        widget::tooltip(
                            widget::button::icon(icon::from_name("window-close-symbolic"))
                                .on_press(Message::PendingCancel(*id))
                                .padding(8),
                            widget::text::body(fl!("cancel")),
                            widget::tooltip::Position::Top,
                        )
                        .into(),
                    ])
                    .align_y(Alignment::Center)
                    .into(),
                    widget::text::body(op.pending_text(progress, controller.state())).into(),
                ]));
            }
            children.push(section.into());
        }

        if !self.failed_operations.is_empty() {
            let mut section = widget::settings::section().title(fl!("failed"));
            for (op, controller, error) in self.failed_operations.values().rev() {
                let progress = controller.progress();
                section = section.add(widget::column::with_children([
                    widget::text::body(op.pending_text(progress, controller.state())).into(),
                    widget::text::body(error).into(),
                ]));
            }
            children.push(section.into());
        }

        if !self.complete_operations.is_empty() {
            let mut section = widget::settings::section().title(fl!("complete"));
            for op in self.complete_operations.values().rev() {
                section = section.add(widget::text::body(op.completed_text()));
            }
            children.push(section.into());
        }

        if children.is_empty() {
            children.push(widget::text::body(fl!("no-history")).into());
        }

        widget::column::with_children(children)
            .spacing(space_m)
            .into()
    }

    fn preview<'a>(
        &'a self,
        entity_opt: &Option<Entity>,
        kind: &'a PreviewKind,
        context_drawer: bool,
    ) -> Element<'a, tab::Message> {
        let cosmic_theme::Spacing { space_l, .. } = theme::spacing();

        let mut children = Vec::with_capacity(1);
        let entity = entity_opt.unwrap_or_else(|| self.tab_model.active());
        let military_time = self.config.tab.military_time;
        match kind {
            PreviewKind::Custom(PreviewItem(item)) => {
                children.push(item.preview_view(Some(&self.mime_app_cache), military_time));
            }
            PreviewKind::Location(location) => {
                if let Some(tab) = self.tab_model.data::<Tab>(entity)
                    && let Some(items) = tab.items_opt()
                {
                    for item in items {
                        if item.location_opt.as_ref() == Some(location) {
                            children
                                .push(item.preview_view(Some(&self.mime_app_cache), military_time));
                            // Only show one property view to avoid issues like hangs when generating
                            // preview images on thousands of files
                            break;
                        }
                    }
                }
            }
            PreviewKind::Selected => {
                if let Some(tab) = self.tab_model.data::<Tab>(entity)
                    && let Some(items) = tab.items_opt()
                {
                    let preview_opt = {
                        let mut selected = items.iter().filter(|item| item.selected);

                        match (selected.next(), selected.next()) {
                            // At least two selected items
                            (Some(_), Some(_)) => {
                                Some(tab.multi_preview_view(Some(&self.mime_app_cache)))
                            }
                            // Exactly one selected item
                            (Some(item), None) => {
                                Some(item.preview_view(Some(&self.mime_app_cache), military_time))
                            }
                            // No selected items
                            _ => None,
                        }
                    };

                    if let Some(preview) = preview_opt {
                        children.push(preview);
                    }

                    if children.is_empty()
                        && let Some(item) = &tab.parent_item_opt
                    {
                        children.push(item.preview_view(Some(&self.mime_app_cache), military_time));
                    }
                }
            }
        }
        widget::column::with_children(children)
            .padding(if context_drawer {
                [0, 0, 0, 0]
            } else {
                [0, space_l, space_l, space_l]
            })
            .into()
    }

    fn settings(&self) -> Element<'_, Message> {
        let tab_config = self.config.tab;

        // TODO: Should dialog be updated here too?
        settings::view_column(vec![
            settings::section()
                .title(fl!("appearance"))
                .add({
                    let app_theme_selected = match self.config.app_theme {
                        AppTheme::Dark => 1,
                        AppTheme::Light => 2,
                        AppTheme::System => 0,
                    };
                    settings::item::builder(fl!("theme")).control(widget::dropdown(
                        &self.app_themes,
                        Some(app_theme_selected),
                        move |index| {
                            Message::AppTheme(match index {
                                1 => AppTheme::Dark,
                                2 => AppTheme::Light,
                                _ => AppTheme::System,
                            })
                        },
                    ))
                })
                .into(),
            settings::section()
                .title(fl!("type-to-search"))
                .add(
                    settings::item::builder(fl!("type-to-search-recursive")).radio(
                        TypeToSearch::Recursive,
                        Some(self.config.type_to_search),
                        Message::SetTypeToSearch,
                    ),
                )
                .add(
                    settings::item::builder(fl!("type-to-search-enter-path")).radio(
                        TypeToSearch::EnterPath,
                        Some(self.config.type_to_search),
                        Message::SetTypeToSearch,
                    ),
                )
                .add(settings::item::builder(fl!("type-to-search-select")).radio(
                    TypeToSearch::SelectByPrefix,
                    Some(self.config.type_to_search),
                    Message::SetTypeToSearch,
                ))
                .into(),
            settings::section()
                .title(fl!("other"))
                .add({
                    settings::item::builder(fl!("single-click")).toggler(
                        tab_config.single_click,
                        move |single_click| {
                            Message::TabConfig(TabConfig {
                                single_click,
                                ..tab_config
                            })
                        },
                    )
                })
                .add({
                    settings::item::builder(fl!("show-recents"))
                        .toggler(self.config.show_recents, Message::SetShowRecents)
                })
                .into(),
        ])
        .into()
    }

    fn get_apps_for_mime(&self, mime_type: &Mime) -> Vec<(&MimeApp, MimeAppMatch)> {
        let mut results = Vec::new();

        let mut dedupe = FxHashSet::default();

        // start with exact matches
        results.extend(
            self.mime_app_cache
                .get(mime_type)
                .iter()
                .filter(|&mime_app| dedupe.insert(&mime_app.id))
                .map(|mime_app| (mime_app, MimeAppMatch::Exact)),
        );

        // grab matches based off of subclass / parent mime type
        if let Some(parent_types) = mime_icon::parent_mime_types(mime_type) {
            for parent_type in parent_types {
                results.extend(
                    self.mime_app_cache
                        .get(&parent_type)
                        .iter()
                        .filter(|&mime_app| dedupe.insert(&mime_app.id))
                        .map(|mime_app| (mime_app, MimeAppMatch::Related)),
                );
            }
        }

        // Add other apps
        results.extend(
            self.mime_app_cache
                .apps()
                .iter()
                .filter(|&mime_app| dedupe.insert(&mime_app.id))
                .map(|mime_app| (mime_app, MimeAppMatch::Other)),
        );

        results
    }

    // Update favorites based on renaming or moving dirs.
    fn update_favorites(&mut self, path_changes: &[(impl AsRef<Path>, impl AsRef<Path>)]) -> bool {
        let mut favorites_changed = false;
        let favorites = self
            .config
            .favorites
            .iter()
            .map(|favorite| {
                if let Favorite::Path(path) = favorite {
                    for (from, to) in path_changes.iter().map(|(f, t)| (f.as_ref(), t.as_ref())) {
                        if path.starts_with(from)
                            && let Ok(relative) = path.strip_prefix(from)
                        {
                            favorites_changed = true;
                            return Favorite::from_path(to.join(relative));
                        }
                    }
                }
                favorite.clone()
            })
            .collect();

        if favorites_changed {
            if let Some(config_handler) = &self.config_handler {
                match self.config.set_favorites(config_handler, favorites) {
                    Ok(updated) => {
                        if updated {
                            return true;
                        }
                    }
                    Err(err) => {
                        log::warn!("failed to update favorites after moving directories: {err:?}",);
                    }
                }
            } else {
                self.config.favorites = favorites;
                log::warn!(
                    "failed to update favorites after moving directories: no config handler",
                );
            }
        }

        false
    }

    fn yu_agent_icon(size: u16) -> widget::Icon {
        const YU_AGENT_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none"><path d="M11.5 3.8L3.2 19.8M15 9.6L9.5 19.8M18.8 13.5L15.4 19.8" stroke="#19202b" stroke-width="2.2" stroke-linecap="round"/><circle cx="19.8" cy="19.1" r="2.5" fill="#005cfe"/></svg>"##;
        icon::icon(icon::from_svg_bytes(YU_AGENT_SVG)).size(size)
    }

    fn toolbar_svg_icon(kind: &str, size: u16) -> widget::Icon {
        let bytes: &[u8] = match kind {
            "sidebar-toggle" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#465264" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="18" height="16" rx="2.5"/><line x1="9" y1="4" x2="9" y2="20"/></svg>"##,
            "folder-new" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#465264" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M3 6a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/><line x1="12" y1="10" x2="12" y2="16"/><line x1="9" y1="13" x2="15" y2="13"/></svg>"##,
            "tab-new" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#465264" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="18" height="16" rx="2.5"/><line x1="12" y1="8" x2="12" y2="16"/><line x1="8" y1="12" x2="16" y2="12"/></svg>"##,
            "nav-back" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#465264" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><polyline points="15 18 9 12 15 6"/></svg>"##,
            "nav-forward" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#465264" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><polyline points="9 18 15 12 9 6"/></svg>"##,
            "nav-up" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#465264" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><polyline points="18 15 12 9 6 15"/></svg>"##,
            "view-list" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#465264" stroke-width="1.85" stroke-linecap="round"><line x1="4" y1="6" x2="20" y2="6"/><line x1="4" y1="12" x2="20" y2="12"/><line x1="4" y1="18" x2="20" y2="18"/></svg>"##,
            "view-list-active" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#005cfe" stroke-width="2.0" stroke-linecap="round"><line x1="4" y1="6" x2="20" y2="6"/><line x1="4" y1="12" x2="20" y2="12"/><line x1="4" y1="18" x2="20" y2="18"/></svg>"##,
            "view-grid" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#465264" stroke-width="1.8" stroke-linejoin="round"><rect x="4" y="4" width="6.5" height="6.5" rx="1.2"/><rect x="13.5" y="4" width="6.5" height="6.5" rx="1.2"/><rect x="4" y="13.5" width="6.5" height="6.5" rx="1.2"/><rect x="13.5" y="13.5" width="6.5" height="6.5" rx="1.2"/></svg>"##,
            "view-grid-active" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#005cfe" stroke-width="1.95" stroke-linejoin="round"><rect x="4" y="4" width="6.5" height="6.5" rx="1.2"/><rect x="13.5" y="4" width="6.5" height="6.5" rx="1.2"/><rect x="4" y="13.5" width="6.5" height="6.5" rx="1.2"/><rect x="13.5" y="13.5" width="6.5" height="6.5" rx="1.2"/></svg>"##,
            "sort" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#465264" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M7 4v16M7 4L4 7M7 4l3 3M17 20V4M17 20l-3-3M17 20l3-3"/></svg>"##,
            "search" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="#6b7688" stroke-width="2.0" stroke-linecap="round"><circle cx="11" cy="11" r="7"/><line x1="20" y1="20" x2="16.2" y2="16.2"/></svg>"##,
            "win-min" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="#525f73" stroke-width="2.2" stroke-linecap="round"><line x1="5" y1="12" x2="19" y2="12"/></svg>"##,
            "win-max" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="#525f73" stroke-width="1.9" stroke-linejoin="round"><rect x="5" y="5" width="14" height="14" rx="2"/></svg>"##,
            "win-close" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="#525f73" stroke-width="2.0" stroke-linecap="round"><line x1="6" y1="6" x2="18" y2="18"/><line x1="18" y1="6" x2="6" y2="18"/></svg>"##,
            "send-up" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><line x1="12" y1="19" x2="12" y2="5"/><polyline points="5 12 12 5 19 12"/></svg>"##,
            "paste" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#465264" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="5" y="5" width="14" height="16" rx="2"/><path d="M9 5V3.8A1.8 1.8 0 0 1 10.8 2h2.4A1.8 1.8 0 0 1 15 3.8V5"/></svg>"##,
            "trash" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#465264" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><polyline points="3 6 5 6 21 6"/><path d="M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6"/><path d="M9 6V4a1 1 0 0 1 1-1h4a1 1 0 0 1 1 1v2"/></svg>"##,
            "rename" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#465264" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 20h9"/><path d="M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4Z"/></svg>"##,
            "compress" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#465264" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="8" y="8" width="12" height="12" rx="2"/><path d="M4 16V6a2 2 0 0 1 2-2h10"/></svg>"##,
            "preview" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#465264" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7-10-7-10-7Z"/><circle cx="12" cy="12" r="3"/></svg>"##,
            "cut" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#465264" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="6" cy="6" r="3"/><circle cx="6" cy="18" r="3"/><line x1="20" y1="4" x2="8.12" y2="15.88"/><line x1="14.47" y1="14.48" x2="20" y2="20"/></svg>"##,
            "copy" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#465264" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="9" width="13" height="13" rx="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg>"##,
            "terminal" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#465264" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round"><polyline points="4 17 10 11 4 5"/><line x1="12" y1="19" x2="20" y2="19"/></svg>"##,
            _ => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none"><circle cx="12" cy="12" r="7" stroke="#465264" stroke-width="1.8"/></svg>"##,
        };
        icon::icon(icon::from_svg_bytes(bytes)).size(size)
    }

    fn sidebar_svg_icon(kind: &str, active: bool, size: u16) -> widget::Icon {
        let bytes: &[u8] = if active {
            match kind {
                "recents" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><polyline points="12 7 12 12 15.5 14"/></svg>"##,
                "applications" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2.0"><rect x="3" y="3" width="7" height="7" rx="1"/><rect x="14" y="3" width="7" height="7" rx="1"/><rect x="3" y="14" width="7" height="7" rx="1"/><rect x="14" y="14" width="7" height="7" rx="1"/></svg>"##,
                "home" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"><path d="M3 10.5L12 3l9 7.5V20a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 20v-9.5z"/><path d="M9 21.5V14h6v7.5"/></svg>"##,
                "desktop" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2.0" stroke-linecap="round" stroke-linejoin="round"><rect x="2.5" y="3.5" width="19" height="13" rx="2"/><line x1="8" y1="20.5" x2="16" y2="20.5"/><line x1="12" y1="16.5" x2="12" y2="20.5"/></svg>"##,
                "downloads" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><path d="M12 7.5v8.5M8.5 12.8L12 16.3l3.5-3.5"/></svg>"##,
                "music" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"><path d="M9 18V5l12-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="18" cy="16" r="3"/></svg>"##,
                "pictures" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2.0" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="18" height="18" rx="2.5"/><circle cx="8.5" cy="8.5" r="1.8" fill="#ffffff"/><path d="M21 15l-5-5L5 21"/></svg>"##,
                "videos" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2.0" stroke-linejoin="round"><rect x="2.5" y="4.5" width="19" height="15" rx="2.5"/><polygon points="10 8.5 16 12 10 15.5 10 8.5" fill="#ffffff"/></svg>"##,
                "disk" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2.0" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="5" width="18" height="14" rx="2.5"/><line x1="3" y1="14" x2="21" y2="14"/><circle cx="17" cy="16.5" r="1" fill="#ffffff"/></svg>"##,
                "phone" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2.0" stroke-linecap="round" stroke-linejoin="round"><rect x="6" y="2.5" width="12" height="19" rx="2.5"/><line x1="10.5" y1="18.5" x2="13.5" y2="18.5"/></svg>"##,
                "network" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2.0"><circle cx="12" cy="12" r="9"/><ellipse cx="12" cy="12" rx="4" ry="9"/><line x1="3" y1="12" x2="21" y2="12"/></svg>"##,
                "trash" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2.0" stroke-linecap="round" stroke-linejoin="round"><polyline points="3 6 5 6 21 6"/><path d="M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6"/></svg>"##,
                _ => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24"><path d="M3 6a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" fill="#ffffff"/></svg>"##,
            }
        } else {
            match kind {
                "recents" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#f59e0b" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><polyline points="12 7 12 12 15.5 14"/></svg>"##,
                "applications" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#2563eb" stroke-width="2.0"><rect x="3" y="3" width="7" height="7" rx="1"/><rect x="14" y="3" width="7" height="7" rx="1"/><rect x="3" y="14" width="7" height="7" rx="1"/><rect x="14" y="14" width="7" height="7" rx="1"/></svg>"##,
                "home" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#0284c7" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"><path d="M3 10.5L12 3l9 7.5V20a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 20v-9.5z"/><path d="M9 21.5V14h6v7.5"/></svg>"##,
                "desktop" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#4f46e5" stroke-width="2.0" stroke-linecap="round" stroke-linejoin="round"><rect x="2.5" y="3.5" width="19" height="13" rx="2"/><line x1="8" y1="20.5" x2="16" y2="20.5"/><line x1="12" y1="16.5" x2="12" y2="20.5"/></svg>"##,
                "documents" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24"><path d="M3 6a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" fill="#2b88ff"/></svg>"##,
                "accounting" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24"><path d="M3 6a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" fill="#f59e0b"/></svg>"##,
                "design" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24"><path d="M3 6a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" fill="#8b5cf6"/></svg>"##,
                "downloads" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#10b981" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><path d="M12 7.5v8.5M8.5 12.8L12 16.3l3.5-3.5"/></svg>"##,
                "music" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#ec4899" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"><path d="M9 18V5l12-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="18" cy="16" r="3"/></svg>"##,
                "pictures" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#8b5cf6" stroke-width="2.0" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="18" height="18" rx="2.5"/><circle cx="8.5" cy="8.5" r="1.8" fill="#f59e0b" stroke="none"/><path d="M21 15l-5-5L5 21"/></svg>"##,
                "videos" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#f97316" stroke-width="2.0" stroke-linejoin="round"><rect x="2.5" y="4.5" width="19" height="15" rx="2.5"/><polygon points="10 8.5 16 12 10 15.5 10 8.5" fill="#f97316" stroke="none"/></svg>"##,
                "developer" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24"><path d="M3 6a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" fill="#0d9488"/></svg>"##,
                "disk" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#475569" stroke-width="2.0" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="5" width="18" height="14" rx="2.5"/><line x1="3" y1="14" x2="21" y2="14"/><circle cx="17" cy="16.5" r="1.3" fill="#10b981" stroke="none"/></svg>"##,
                "phone" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#475569" stroke-width="2.0" stroke-linecap="round" stroke-linejoin="round"><rect x="6" y="2.5" width="12" height="19" rx="2.5"/><line x1="10.5" y1="18.5" x2="13.5" y2="18.5"/></svg>"##,
                "network" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#0891b2" stroke-width="2.0"><circle cx="12" cy="12" r="9"/><ellipse cx="12" cy="12" rx="4" ry="9"/><line x1="3" y1="12" x2="21" y2="12"/></svg>"##,
                "trash" => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#64748b" stroke-width="2.0" stroke-linecap="round" stroke-linejoin="round"><polyline points="3 6 5 6 21 6"/><path d="M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6"/></svg>"##,
                _ => br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24"><path d="M3 6a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" fill="#2b88ff"/></svg>"##,
            }
        };
        icon::icon(icon::from_svg_bytes(bytes)).size(size)
    }

    fn finder_sidebar_context_menu(
        &self,
        location: &Location,
        recent_entry: Option<&DashboardRecent>,
    ) -> Option<Vec<widget::menu::Tree<Message>>> {
        let make_item = |label: String, kind| {
            let button = widget::button::text(label)
                .font_size(13)
                .line_height(18)
                .height(Length::Shrink)
                .padding([4, 8])
                .width(Length::Fill)
                .class(crate::glass::menu_item_button())
                .on_press(Message::FinderSidebarAction(FinderSidebarAction {
                    location: location.clone(),
                    kind,
                }));
            widget::menu::Tree::new(Element::from(button))
        };
        let divider = || {
            let rule = widget::container(
                cosmic::iced::widget::rule::horizontal(1).class(crate::glass::divider_rule()),
            )
            .padding([3, 6]);
            widget::menu::Tree::new(Element::from(rule))
        };
        let mut items = Vec::with_capacity(8);

        let is_file = recent_entry.map_or_else(
            || location.path_opt().is_some_and(|path| path.is_file()),
            |recent| !recent.is_dir,
        );
        if is_file {
            items.push(make_item(fl!("open"), FinderSidebarActionKind::Open));
            items.push(make_item(
                fl!("menu-open-with"),
                FinderSidebarActionKind::OpenWith,
            ));
        } else {
            items.push(make_item(
                fl!("open-in-new-tab"),
                FinderSidebarActionKind::OpenInNewTab,
            ));
            items.push(make_item(
                fl!("open-in-new-window"),
                FinderSidebarActionKind::OpenInNewWindow,
            ));
        }

        if let Some(path) = location.path_opt() {
            let selected_dir =
                usize::from(recent_entry.map_or_else(|| path.is_dir(), |recent| recent.is_dir));
            let actions: Vec<_> = self
                .config
                .context_actions
                .iter()
                .enumerate()
                .filter(|(_, action)| action.matches_selection(1, selected_dir))
                .map(|(index, action)| {
                    make_item(
                        action.name.clone(),
                        FinderSidebarActionKind::RunContextAction(index),
                    )
                })
                .collect();
            if !actions.is_empty() {
                items.push(divider());
                items.extend(actions);
            }
        }

        if matches!(location, Location::Path(..)) {
            items.push(divider());
            items.push(make_item(
                fl!("show-details"),
                FinderSidebarActionKind::Preview,
            ));
        }

        let is_favorite = self.nav_model.iter().any(|entity| {
            self.nav_model
                .data::<Location>(entity)
                .is_some_and(|favorite| favorite == location)
                && self.nav_model.data::<FavoriteIndex>(entity).is_some()
        });
        if is_favorite {
            items.push(divider());
            items.push(make_item(
                fl!("remove-from-sidebar"),
                FinderSidebarActionKind::RemoveFromSidebar,
            ));
        }

        if recent_entry.is_some() {
            if !is_favorite {
                items.push(divider());
            }
            items.push(make_item(
                fl!("remove-from-recents"),
                FinderSidebarActionKind::RemoveFromRecents,
            ));
        }
        if matches!(location, Location::Recents) && tab::has_recents() {
            items.push(make_item(
                fl!("clear-recents-history"),
                FinderSidebarActionKind::ClearRecents,
            ));
        }
        if matches!(location, Location::Trash) && !Trash::is_empty() {
            items.push(make_item(
                fl!("empty-trash"),
                FinderSidebarActionKind::EmptyTrash,
            ));
        }

        Some(items)
    }

    fn finder_sidebar(&self) -> Element<'_, Message> {
        let active_loc = self
            .tab_model
            .active_data::<Tab>()
            .map(|tab| tab.location.clone());
        let active_path = active_loc.as_ref().and_then(|l| l.path_opt()).cloned();

        let toggle_btn = widget::button::custom(Self::toolbar_svg_icon("sidebar-toggle", 16))
            .padding([5, 7])
            .class(crate::glass::toolbar_icon_button(false))
            .on_press(Message::SidebarToggleMenu);

        let new_folder_btn = widget::button::custom(Self::toolbar_svg_icon("folder-new", 15))
            .padding([5, 6])
            .class(crate::glass::toolbar_icon_button(false))
            .on_press(Message::NewItem(None, true));

        let new_tab_btn = widget::button::custom(Self::toolbar_svg_icon("tab-new", 15))
            .padding([5, 6])
            .class(crate::glass::toolbar_icon_button(false))
            .on_press(Message::TabNew);

        let header = widget::container(
            widget::row::with_children([
                toggle_btn.into(),
                widget::space::horizontal().width(Length::Fill).into(),
                new_folder_btn.into(),
                new_tab_btn.into(),
            ])
            .align_y(Alignment::Center)
            .spacing(2),
        )
        .height(Length::Fixed(44.0))
        .width(Length::Fill)
        .align_y(Alignment::Center)
        .padding([0, 6]);

        let header_rule = cosmic::iced::widget::rule::horizontal(1).class(crate::glass::sidebar_rule());

        let mut list = widget::column::with_capacity(24)
            .spacing(2)
            .padding([6, 6])
            .width(Length::Fill);

        list = list.push(
            widget::container(
                widget::text::text("Favourites")
                    .size(11.0)
                    .font(cosmic::font::semibold())
                    .class(theme::Text::Color(cosmic::iced::Color::from_rgb8(0x73, 0x80, 0x94))),
            )
            .padding([4, 6, 3, 6]),
        );

        let sidebar_row = |indent: u16,
                           accessory: Option<(&'static str, Message)>,
                           icon: widget::Icon,
                           label: String,
                           on_press: Message,
                           active: bool| {
            let mut row = widget::row::with_capacity(4)
                .height(Length::Fill)
                .width(Length::Fill)
                .align_y(Alignment::Center)
                .spacing(6);
            if indent > 0 {
                row = row.push(widget::space::horizontal().width(Length::Fixed(f32::from(indent))));
            }
            row = row.push(icon);
            let label_fg = if active {
                cosmic::iced::Color::WHITE
            } else {
                cosmic::iced::Color::from_rgb8(0x25, 0x30, 0x41)
            };
            row = row.push(
                widget::text::text(label)
                    .size(12.5)
                    .line_height(cosmic::iced::widget::text::LineHeight::Absolute(16.0.into()))
                    .font(if active {
                        cosmic::font::semibold()
                    } else {
                        cosmic::font::default()
                    })
                    .class(theme::Text::Color(label_fg))
                    .wrapping(cosmic::iced::core::text::Wrapping::None)
                    .ellipsize(cosmic::iced::core::text::Ellipsize::End(
                        cosmic::iced::core::text::EllipsizeHeightLimit::Lines(1),
                    ))
                    .width(Length::Fill),
            );
            if let Some((accessory_icon, message)) = accessory {
                let chev_fg = if active {
                    cosmic::iced::Color::WHITE
                } else {
                    cosmic::iced::Color::from_rgb8(0x7c, 0x89, 0x9c)
                };
                row = row.push(
                    widget::button::custom(
                        widget::icon::from_name(accessory_icon)
                            .size(12)
                            .icon()
                            .class(theme::Svg::custom(move |_| cosmic::iced::widget::svg::Style {
                                color: Some(chev_fg),
                            })),
                    )
                    .padding([0, 2])
                    .class(crate::glass::sidebar_chevron_button(active))
                    .on_press(message),
                );
            }
            widget::button::custom(row)
                .width(Length::Fill)
                .height(Length::Fixed(26.0))
                .padding([0, 6])
                .class(crate::glass::sidebar_item_button(active))
                .on_press(on_press)
        };
        let chevron = |expanded: bool, message: Message| {
            (if expanded { "pan-down-symbolic" } else { "pan-end-symbolic" }, message)
        };
        let open_location =
            |target: &Location| Message::TabMessage(None, tab::Message::Location(target.clone()));
        let main_win = self.core.main_window_id();
        let nav_row =
            |indent, chev, icon_kind, label, target: Location, active| -> Element<'_, Message> {
                let mut cm = cosmic::widget::context_menu::context_menu(
                    sidebar_row(
                        indent,
                        chev,
                        Self::sidebar_svg_icon(icon_kind, active, 15),
                        label,
                        open_location(&target),
                        active,
                    ),
                    self.finder_sidebar_context_menu(&target, None),
                );
                if let Some(win_id) = main_win {
                    cm.window_id = win_id;
                    cm = cm.on_surface_action(Message::Surface);
                }
                cm.into()
            };

        if let Some(applications_dir) = &self.applications_dir {
            let target = Location::Path(applications_dir.clone());
            let active = active_path.as_ref() == Some(applications_dir);
            list = list.push(nav_row(
                0,
                None,
                "applications",
                "Applications".to_string(),
                target,
                active,
            ));
        }

        // Recents
        let recents_active = matches!(active_loc, Some(Location::Recents));
        let recents = self
            .home_dashboard
            .as_ref()
            .filter(|data| self.config.show_recents && !data.recents.is_empty());
        list = list.push(nav_row(
            0,
            recents.map(|_| chevron(self.sidebar_recents_expanded, Message::SidebarToggleRecents)),
            "recents",
            fl!("recents"),
            Location::Recents,
            recents_active,
        ));
        if self.sidebar_recents_expanded
            && let Some(data) = recents
        {
            for recent in &data.recents {
                let active = active_path.as_ref() == Some(&recent.path);
                let target = Location::Path(recent.path.clone());
                list = list.push(cosmic::widget::context_menu::context_menu(
                    sidebar_row(
                        10,
                        None,
                        icon::icon(recent.icon.clone()).size(15),
                        recent.display_name.clone(),
                        open_location(&target),
                        active,
                    ),
                    self.finder_sidebar_context_menu(&target, Some(recent)),
                ));
            }
        }

        // Home + tree children
        let home = home_dir();
        let home_expanded = self.sidebar_expanded.contains(&home);
        let home_active = active_path.as_ref() == Some(&home);
        list = list.push(nav_row(
            0,
            Some(chevron(home_expanded, Message::SidebarToggleExpand(home.clone()))),
            "home",
            fl!("home"),
            Location::Path(home.clone()),
            home_active,
        ));

        if home_expanded {
            let mut subdirs: Vec<PathBuf> = Vec::new();
            for std_name in ["Desktop", "Documents", "Downloads", "Music", "Pictures", "Videos"] {
                let candidate = home.join(std_name);
                if candidate.is_dir() && !subdirs.contains(&candidate) {
                    subdirs.push(candidate);
                }
            }
            if let Ok(entries) = fs::read_dir(&home) {
                let mut extra: Vec<PathBuf> = entries
                    .filter_map(Result::ok)
                    .map(|e| e.path())
                    .filter(|p| {
                        p.is_dir()
                            && p.file_name()
                                .and_then(|n| n.to_str())
                                .is_some_and(|n| !n.starts_with('.'))
                            && !subdirs.contains(p)
                    })
                    .collect();
                extra.sort();
                for e in extra.into_iter().take(6) {
                    subdirs.push(e);
                }
            }
            for child in subdirs {
                let child_name = child
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let has_grandchildren = fs::read_dir(&child)
                    .map(|mut it| {
                        it.any(|e| {
                            e.ok().is_some_and(|e| {
                                e.path().is_dir()
                                    && e.file_name()
                                        .to_str()
                                        .is_some_and(|s| !s.starts_with('.'))
                            })
                        })
                    })
                    .unwrap_or(false);
                let child_expanded = self.sidebar_expanded.contains(&child);
                let child_active = active_path.as_ref() == Some(&child);
                let child_ico = match child_name.as_str() {
                    "Desktop" => "desktop",
                    "Documents" => "documents",
                    "Downloads" => "downloads",
                    "Music" => "music",
                    "Pictures" => "pictures",
                    "Videos" | "Movies" => "videos",
                    "Developer" => "developer",
                    _ => "folder",
                };
                list = list.push(nav_row(
                    10,
                    has_grandchildren
                        .then(|| chevron(child_expanded, Message::SidebarToggleExpand(child.clone()))),
                    child_ico,
                    child_name,
                    Location::Path(child.clone()),
                    child_active,
                ));
                if child_expanded && let Ok(g_entries) = fs::read_dir(&child) {
                    let mut grandchildren: Vec<PathBuf> = g_entries
                        .filter_map(Result::ok)
                        .map(|e| e.path())
                        .filter(|p| {
                            p.is_dir()
                                && p.file_name()
                                    .and_then(|n| n.to_str())
                                    .is_some_and(|n| !n.starts_with('.'))
                        })
                        .collect();
                    grandchildren.sort();
                    for gchild in grandchildren.into_iter().take(8) {
                        let gname = gchild
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        let gactive = active_path.as_ref() == Some(&gchild);
                        let gico = match gname.as_str() {
                            "Accounting" => "accounting",
                            "Design" => "design",
                            _ => "folder",
                        };
                        list = list.push(nav_row(
                            20,
                            None,
                            gico,
                            gname,
                            Location::Path(gchild),
                            gactive,
                        ));
                    }
                }
            }
        }

        list = list.push(
            widget::container(
                widget::text::text("Locations")
                    .size(11.0)
                    .font(cosmic::font::semibold())
                    .class(theme::Text::Color(cosmic::iced::Color::from_rgb8(0x73, 0x80, 0x94))),
            )
            .padding([10, 6, 3, 6]),
        );

        let root_path = PathBuf::from("/");
        let root_active = active_path.as_ref() == Some(&root_path);
        list = list.push(nav_row(
            0,
            None,
            "disk",
            "Yu OS Disk".to_string(),
            Location::Path(root_path),
            root_active,
        ));

        let mut devices: Vec<_> = self
            .mounter_items
            .iter()
            .flat_map(|(key, items)| items.iter().map(|item| (*key, item.clone())))
            .collect();
        devices.sort_by(|a, b| LANGUAGE_SORTER.compare(&a.1.name(), &b.1.name()));
        let afc_location = |uri: &str| {
            let authority = uri.strip_prefix("afc://")?.split('/').next()?;
            let device_id = authority.split(':').next()?;
            Some((
                device_id.replace('-', "").to_ascii_lowercase(),
                format!("afc://{device_id}/"),
                !authority.contains(':'),
            ))
        };
        let gphoto_device_id = |uri: &str| {
            let authority = uri.strip_prefix("gphoto2://")?.split('/').next()?;
            Some(
                authority
                    .rsplit('_')
                    .next()?
                    .replace('-', "")
                    .to_ascii_lowercase(),
            )
        };
        let afc_device_ids: Vec<_> = devices
            .iter()
            .filter_map(|(_, item)| afc_location(&item.uri()).map(|(id, _, _)| id))
            .collect();
        let afc_root_ids: Vec<_> = devices
            .iter()
            .filter_map(|(_, item)| {
                afc_location(&item.uri())
                    .and_then(|(id, _, is_root)| is_root.then_some(id))
            })
            .collect();
        for (key, item) in devices {
            let uri = item.uri();
            let afc = afc_location(&uri);
            let paired_gphoto_id = gphoto_device_id(&uri);
            if paired_gphoto_id
                .as_ref()
                .is_some_and(|id| afc_device_ids.contains(id))
                || afc.as_ref().is_some_and(|(id, _, is_root)| {
                    !is_root && afc_root_ids.contains(id)
                })
            {
                continue;
            }
            let target_uri = afc
                .as_ref()
                .map(|(_, root_uri, _)| root_uri.clone())
                .unwrap_or_else(|| uri.clone());
            let item_name = item.name();
            let label = item_name
                .strip_prefix("Documents on ")
                .unwrap_or(&item_name);
            let active = item.path().is_some_and(|path| {
                active_loc.as_ref().is_some_and(|location| {
                    location.path_opt().is_some_and(|active| active.starts_with(&path))
                })
            }) || matches!(
                &active_loc,
                Some(Location::Network(active_uri, _, _)) if !target_uri.is_empty() && active_uri.starts_with(&target_uri)
            );
            let is_phone = afc.is_some() || paired_gphoto_id.is_some() || uri.starts_with("mtp:");
            let eject = item
                .is_mounted()
                .then(|| ("media-eject-symbolic", Message::MounterUnmount(key, item.clone())));
            let on_press = if afc.is_some() {
                let path = afc
                    .as_ref()
                    .filter(|(_, _, is_root)| *is_root)
                    .and_then(|_| item.path());
                Message::TabMessage(
                    None,
                    tab::Message::Location(Location::Network(
                        target_uri,
                        label.to_string(),
                        path,
                    )),
                )
            } else {
                Message::MounterActivate(key, item.clone())
            };
            list = list.push(sidebar_row(
                0,
                eject,
                Self::sidebar_svg_icon(if is_phone { "phone" } else { "disk" }, active, 15),
                label.to_string(),
                on_press,
                active,
            ));
        }

        let net_active = matches!(
            &active_loc,
            Some(Location::Network(uri, _, _)) if uri.starts_with("network:")
        );
        list = list.push(nav_row(
            0,
            None,
            "network",
            fl!("networks"),
            Location::Network("network:///".to_string(), fl!("networks"), None),
            net_active,
        ));

        let trash_active = matches!(active_loc, Some(Location::Trash));
        list = list.push(nav_row(
            0,
            None,
            "trash",
            fl!("trash"),
            Location::Trash,
            trash_active,
        ));

        // macOS Finder-style Tags section
        let tags_chev_fg = cosmic::iced::Color::from_rgb8(0x73, 0x80, 0x94);
        let tags_header = widget::container(
            widget::row::with_children([
                widget::text::text("Tags")
                    .size(11.0)
                    .font(cosmic::font::semibold())
                    .class(theme::Text::Color(tags_chev_fg))
                    .width(Length::Fill)
                    .into(),
                widget::button::custom(
                    widget::text::text("+")
                        .size(13.5)
                        .font(cosmic::font::semibold())
                        .class(theme::Text::Color(tags_chev_fg)),
                )
                .padding([0, 4])
                .class(crate::glass::sidebar_chevron_button(false))
                .on_press(Message::SidebarPromptNewTag)
                .into(),
                widget::button::custom(
                    widget::icon::from_name(if self.sidebar_tags_expanded {
                        "pan-down-symbolic"
                    } else {
                        "pan-end-symbolic"
                    })
                    .size(12)
                    .icon()
                    .class(theme::Svg::custom(move |_| cosmic::iced::widget::svg::Style {
                        color: Some(tags_chev_fg),
                    })),
                )
                .padding([0, 2])
                .class(crate::glass::sidebar_chevron_button(false))
                .on_press(Message::SidebarToggleTags)
                .into(),
            ])
            .align_y(Alignment::Center)
            .spacing(2),
        )
        .padding([10, 6, 3, 6]);
        list = list.push(tags_header);

        if self.sidebar_tags_expanded {
            for tag_def in crate::yuos_glue::tags::sidebar_tags() {
                let tag_active = matches!(
                    &active_loc,
                    Some(Location::Tag(current)) if current == &tag_def.name
                );
                let dot = widget::container(widget::space::horizontal().width(Length::Fixed(10.0)))
                    .width(Length::Fixed(10.0))
                    .height(Length::Fixed(10.0))
                    .class(theme::Container::custom(crate::glass::tag_dot_style(
                        tag_def.color.rgb(),
                        5.0,
                    )));
                let label_fg = if tag_active {
                    cosmic::iced::Color::WHITE
                } else {
                    cosmic::iced::Color::from_rgb8(0x25, 0x30, 0x41)
                };
                let edit_fg = if tag_active {
                    cosmic::iced::Color::from_rgba(1.0, 1.0, 1.0, 0.85)
                } else {
                    cosmic::iced::Color::from_rgb8(0x88, 0x95, 0xa8)
                };
                let edit_target = tag_def.name.clone();
                let tag_row_inner = widget::row::with_children([
                    widget::container(dot)
                        .width(Length::Fixed(15.0))
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center)
                        .into(),
                    widget::text::text(tag_def.name.clone())
                        .size(12.5)
                        .line_height(cosmic::iced::widget::text::LineHeight::Absolute(16.0.into()))
                        .font(if tag_active {
                            cosmic::font::semibold()
                        } else {
                            cosmic::font::default()
                        })
                        .class(theme::Text::Color(label_fg))
                        .wrapping(cosmic::iced::core::text::Wrapping::None)
                        .ellipsize(cosmic::iced::core::text::Ellipsize::End(
                            cosmic::iced::core::text::EllipsizeHeightLimit::Lines(1),
                        ))
                        .width(Length::Fill)
                        .into(),
                    widget::button::custom(
                        widget::text::text("✎")
                            .size(11.5)
                            .class(theme::Text::Color(edit_fg)),
                    )
                    .padding([0, 3])
                    .class(crate::glass::sidebar_chevron_button(tag_active))
                    .on_press(Message::SidebarPromptRenameTag(edit_target))
                    .into(),
                ])
                .height(Length::Fill)
                .width(Length::Fill)
                .align_y(Alignment::Center)
                .spacing(6);

                let click_msg = if tag_active {
                    Message::SidebarPromptRenameTag(tag_def.name.clone())
                } else {
                    open_location(&Location::Tag(tag_def.name.clone()))
                };
                let tag_btn = widget::button::custom(tag_row_inner)
                    .width(Length::Fill)
                    .height(Length::Fixed(26.0))
                    .padding([0, 6])
                    .class(crate::glass::sidebar_item_button(tag_active))
                    .on_press(click_msg);

                let right_name = tag_def.name.clone();
                let wrapped_tag = crate::mouse_area::MouseArea::new(tag_btn)
                    .on_right_press_window_position()
                    .on_right_press(move |pt| Message::SidebarTagMenu(right_name.clone(), pt));
                list = list.push(wrapped_tag);
            }
        }

        let sb_width = if self.core.is_condensed() {
            Length::Fill
        } else {
            Length::Fixed(self.sidebar_width)
        };
        let sidebar_col = widget::column::with_children([
            header.into(),
            header_rule.into(),
            cosmic::iced::widget::scrollable(list)
                .width(Length::Fill)
                .height(Length::Fill)
                .into(),
        ])
        .width(sb_width)
        .height(Length::Fill);

        let sidebar_box = widget::container(sidebar_col)
            .width(sb_width)
            .height(Length::Fill)
            .class(theme::Container::custom(crate::glass::sidebar_surface));

        let sb_dragging = self.active_splitter == Some(SplitterKind::Sidebar);
        let v_rule = cosmic::iced::widget::rule::vertical(1).class(if sb_dragging {
            crate::glass::splitter_active_rule()
        } else {
            crate::glass::sidebar_rule()
        });
        let sb_splitter = crate::mouse_area::MouseArea::new(
            widget::container(v_rule)
                .width(Length::Fixed(5.0))
                .height(Length::Fill)
                .align_x(Alignment::Center),
        )
        .interaction(cosmic::iced::core::mouse::Interaction::ResizingHorizontally)
        .on_press(|_| Message::SplitterStart(SplitterKind::Sidebar));

        widget::row::with_children([sidebar_box.into(), sb_splitter.into()])
            .height(Length::Fill)
            .into()
    }

    fn finder_toolbar(&self) -> Element<'_, Message> {
        let toolbar = crate::mouse_area::MouseArea::new(
            widget::container(widget::responsive(move |size| {
                // Below this width the full toolbar would push the window controls out of view.
                self.finder_toolbar_row(size.width < 600.0)
            }))
            .height(Length::Fixed(44.0))
            .padding([0, 10])
            .width(Length::Fill)
            .class(theme::Container::custom(crate::glass::top_toolbar_surface)),
        )
        .on_drag(|_| Message::WindowDrag)
        .on_double_click(|_| Message::WindowToggleMaximize);
        let hairline = cosmic::iced::widget::rule::horizontal(1).class(crate::glass::divider_rule());
        widget::column::with_children([toolbar.into(), hairline.into()])
            .width(Length::Fill)
            .into()
    }

    fn finder_toolbar_row(&self, compact: bool) -> Element<'_, Message> {
        let tab_opt = self.tab_model.active_data::<Tab>();
        let view = tab_opt.map(|t| t.config.view).unwrap_or(tab::View::List);
        let (can_back, can_forward, can_up, folder_title) = match tab_opt {
            Some(tab) => {
                let can_up = tab
                    .location
                    .path_opt()
                    .and_then(|p| p.parent())
                    .is_some();
                (
                    tab.history_i > 0 && !tab.history.is_empty(),
                    tab.history_i + 1 < tab.history.len(),
                    can_up,
                    tab.title(),
                )
            }
            None => (false, false, false, fl!("home")),
        };

        let mut row = widget::row::with_capacity(14)
            .align_y(Alignment::Center)
            .spacing(4);

        if !self.core.nav_bar_active() {
            row = row.push(
                widget::button::custom(Self::toolbar_svg_icon("sidebar-toggle", 16))
                    .padding([5, 7])
                    .class(crate::glass::toolbar_icon_button(false))
                    .on_press(Message::SidebarToggleMenu),
            );
        }

        let mut back = widget::button::custom(Self::toolbar_svg_icon("nav-back", 15))
            .padding([5, 6])
            .class(crate::glass::toolbar_icon_button(false));
        if can_back {
            back = back.on_press(Message::TabMessage(None, tab::Message::GoPrevious));
        }

        let mut forward = widget::button::custom(Self::toolbar_svg_icon("nav-forward", 15))
            .padding([5, 6])
            .class(crate::glass::toolbar_icon_button(false));
        if can_forward {
            forward = forward.on_press(Message::TabMessage(None, tab::Message::GoNext));
        }

        let mut up_btn = widget::button::custom(Self::toolbar_svg_icon("nav-up", 15))
            .padding([5, 6])
            .class(crate::glass::toolbar_icon_button(false));
        if can_up {
            up_btn = up_btn.on_press(Message::TabMessage(None, tab::Message::LocationUp));
        }

        let can_edit_location = tab_opt.is_some_and(|tab| {
            tab.location.path_opt().is_some()
                || matches!(&tab.location, tab::Location::Network(..))
        });
        let editing = tab_opt.is_some_and(|tab| tab.edit_location.is_some()) && can_edit_location;
        let address_text = |text: String| {
            widget::text::text(text)
                .size(13.0)
                .wrapping(cosmic::iced::core::text::Wrapping::None)
                .ellipsize(cosmic::iced::core::text::Ellipsize::End(
                    cosmic::iced::core::text::EllipsizeHeightLimit::Lines(1),
                ))
                .class(theme::Text::Color(cosmic::iced::Color::from_rgb8(
                    0x1b, 0x24, 0x32,
                )))
        };
        let address_content: Element<'_, Message> = match tab_opt.filter(|_| editing) {
            Some(tab) => {
                let edit_location = tab.edit_location.as_ref().expect("checked above");
                let input = match &edit_location.location {
                    tab::Location::Network(uri, ..) => {
                        let location = edit_location.location.clone();
                        Some(widget::text_input("", uri.clone()).on_input(move |input| {
                            Message::TabMessage(
                                None,
                                tab::Message::EditLocation(Some(location.with_uri(input).into())),
                            )
                        }))
                    }
                    _ => edit_location.resolve().and_then(|location| {
                        location.path_opt().cloned().map(|path| {
                            widget::text_input("", path.to_string_lossy().into_owned()).on_input(
                                move |input| {
                                    Message::TabMessage(
                                        None,
                                        tab::Message::EditLocation(Some(
                                            location.with_path(PathBuf::from(input)).into(),
                                        )),
                                    )
                                },
                            )
                        })
                    }),
                };
                match input {
                    Some(input) => input
                        .id(tab.edit_location_id.clone())
                        .size(13.0)
                        .padding(0)
                        .style(crate::glass::address_input())
                        .width(Length::Fill)
                        .on_submit(|_| Message::TabMessage(None, tab::Message::EditLocationSubmit))
                        .on_unfocus(Message::TabMessage(None, tab::Message::EditLocation(None)))
                        .into(),
                    None => address_text(folder_title).into(),
                }
            }
            None => address_text(folder_title).into(),
        };
        let address_box = widget::container(address_content)
            .width(Length::Fill)
            .height(Length::Fixed(28.0))
            .align_y(Alignment::Center)
            .padding([0, 10])
            .clip(true)
            .class(theme::Container::custom(crate::glass::address_box_surface(
                editing,
            )));
        let address: Element<'_, Message> = if can_edit_location && !editing {
            crate::mouse_area::MouseArea::new(address_box)
                .on_press(|_| Message::TabMessage(None, tab::Message::EditLocationEnable))
                .into()
        } else {
            address_box.into()
        };
        let drag_space = widget::space::horizontal()
            .width(if editing {
                Length::Fixed(0.0)
            } else {
                Length::Fixed(24.0)
            })
            .height(Length::Fixed(28.0));
        let title_drag: Element<'_, Message> = widget::row::with_children([
            widget::space::horizontal().width(Length::Fixed(4.0)).into(),
            address,
            drag_space.into(),
        ])
        .width(Length::Fill)
        .align_y(Alignment::Center)
        .into();

        let new_folder = widget::button::custom(Self::toolbar_svg_icon("folder-new", 16))
            .padding([5, 6])
            .class(crate::glass::toolbar_icon_button(false))
            .on_press(Message::NewItem(None, true));

        let is_list = matches!(view, tab::View::List);
        let is_grid = matches!(view, tab::View::Grid);
        let list_btn = widget::button::custom(Self::toolbar_svg_icon(
            if is_list { "view-list-active" } else { "view-list" },
            15,
        ))
        .padding([4, 6])
        .class(crate::glass::view_switcher_button(is_list))
        .on_press(Message::TabView(None, tab::View::List));
        let grid_btn = widget::button::custom(Self::toolbar_svg_icon(
            if is_grid { "view-grid-active" } else { "view-grid" },
            15,
        ))
        .padding([4, 6])
        .class(crate::glass::view_switcher_button(is_grid))
        .on_press(Message::TabView(None, tab::View::Grid));
        let view_group = widget::container(
            widget::row::with_children([list_btn.into(), grid_btn.into()]).spacing(2),
        )
        .padding(2)
        .class(theme::Container::custom(crate::glass::view_switcher_group));

        let sort_btn = widget::button::custom(Self::toolbar_svg_icon("sort", 15))
            .padding([5, 6])
            .class(crate::glass::toolbar_icon_button(false))
            .on_press(Message::TabMessage(
                None,
                tab::Message::ToggleSort(HeadingOptions::Name),
            ));

        let search_term = self.search_get();
        let search_inner = widget::text_input(
            fl!("finder-toolbar-search"),
            search_term.unwrap_or(""),
        )
        .size(12.5)
        .style(theme::TextInput::EditableText)
        .width(Length::Fill)
        .id(self.search_id.clone())
        .on_input(Message::SearchInput);

        let mut search_row = widget::row::with_capacity(3)
            .align_y(Alignment::Center)
            .spacing(6)
            .push(Self::toolbar_svg_icon("search", 13))
            .push(search_inner);
        if search_term.is_some_and(|s| !s.is_empty()) {
            search_row = search_row.push(
                widget::button::custom(Self::toolbar_svg_icon("win-close", 11))
                    .padding(2)
                    .class(crate::glass::toolbar_icon_button(false))
                    .on_press(Message::SearchClear),
            );
        }
        let search_input = widget::container(search_row)
            .width(if compact {
                Length::Fill
            } else {
                Length::Fixed(196.0)
            })
            .max_width(196.0)
            .height(Length::Fixed(28.0))
            .align_y(Alignment::Center)
            .padding([0, 9])
            .class(theme::Container::custom(crate::glass::search_box_surface));

        let sep = widget::container(
            cosmic::iced::widget::rule::vertical(1).class(crate::glass::divider_rule()),
        )
        .height(Length::Fixed(18.0))
        .padding([0, 4]);

        const WINDOW_MINIMIZE_SVG: &[u8] =
            include_bytes!("../res/icons/window-minimize-symbolic.svg");
        const WINDOW_MAXIMIZE_SVG: &[u8] =
            include_bytes!("../res/icons/window-maximize-symbolic.svg");
        const WINDOW_RESTORE_SVG: &[u8] =
            include_bytes!("../res/icons/window-restore-symbolic.svg");
        const WINDOW_CLOSE_SVG: &[u8] = include_bytes!("../res/icons/window-close-symbolic.svg");

        let min_btn = widget::button::icon(icon::from_svg_bytes(WINDOW_MINIMIZE_SVG).symbolic(true))
            .padding(8)
            .class(theme::Button::HeaderBar)
            .icon_size(16)
            .on_press(Message::WindowMinimize);

        let max_svg = if self.core.window.is_maximized {
            WINDOW_RESTORE_SVG
        } else {
            WINDOW_MAXIMIZE_SVG
        };
        let max_btn = widget::button::icon(icon::from_svg_bytes(max_svg).symbolic(true))
            .padding(8)
            .class(theme::Button::HeaderBar)
            .icon_size(16)
            .on_press(Message::WindowToggleMaximize);

        let close_btn = widget::button::icon(icon::from_svg_bytes(WINDOW_CLOSE_SVG).symbolic(true))
            .padding(8)
            .class(theme::Button::HeaderBar)
            .icon_size(16)
            .on_press(Message::WindowClose);

        row = row
            .push(back)
            .push(forward)
            .push(up_btn)
            .push(title_drag);
        // New folder and sort remain in the action strip, context menu and shortcuts.
        if !compact {
            row = row.push(new_folder);
        }
        row = row.push(view_group);
        if !compact {
            row = row.push(sort_btn);
        }
        row = row
            .push(search_input)
            .push(sep)
            .push(min_btn)
            .push(max_btn)
            .push(close_btn);

        widget::container(row)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_y(Alignment::Center)
            .into()
    }

    fn finder_action_strip(&self) -> Element<'_, Message> {
        let has_selection = self.selected_paths(None).next().is_some();
        let in_real_dir = self
            .tab_model
            .active_data::<Tab>()
            .is_some_and(|t| t.location.path_opt().is_some());
        let can_paste = in_real_dir && self.clipboard_has_content();

        let act_btn = |icon_kind: &'static str, enabled: bool, msg: Message| -> Element<'_, Message> {
            let mut b = widget::button::custom(Self::toolbar_svg_icon(icon_kind, 15))
                .padding([4, 6])
                .class(crate::glass::toolbar_icon_button(false));
            if enabled {
                b = b.on_press(msg);
            }
            b.into()
        };

        let sep = || -> Element<'_, Message> {
            widget::container(
                cosmic::iced::widget::rule::vertical(1).class(crate::glass::divider_rule()),
            )
            .height(Length::Fixed(16.0))
            .padding([0, 4])
            .into()
        };

        let ai_btn = widget::button::custom(Self::yu_agent_icon(16))
            .padding([4, 6])
            .class(crate::glass::toolbar_icon_button(self.ai_drawer_open))
            .on_press(Message::ToggleAiDrawer);

        let term_btn = act_btn("terminal", in_real_dir, Message::OpenTerminal(None));

        let row = widget::row::with_children([
            act_btn("folder-new", in_real_dir, Message::NewItem(None, true)),
            act_btn("paste", can_paste, Message::Paste(None)),
            sep(),
            act_btn("trash", has_selection, Message::Delete(None)),
            act_btn("rename", has_selection, Message::Rename(None)),
            act_btn("compress", has_selection, Message::Compress(None)),
            act_btn("preview", has_selection, Message::Preview(None)),
            sep(),
            act_btn("cut", has_selection, Message::Cut(None)),
            act_btn("copy", has_selection, Message::Copy(None)),
            widget::space::horizontal().width(Length::Fill).into(),
            term_btn.into(),
            sep(),
            ai_btn.into(),
        ])
        .align_y(Alignment::Center)
        .spacing(2);

        let bar = widget::container(row)
            .height(Length::Fixed(34.0))
            .align_y(Alignment::Center)
            .padding([0, 10])
            .width(Length::Fill)
            .class(theme::Container::custom(crate::glass::action_strip_surface));
        let hairline = cosmic::iced::widget::rule::horizontal(1).class(crate::glass::divider_rule());
        widget::column::with_children([bar.into(), hairline.into()])
            .width(Length::Fill)
            .into()
    }

    fn agent_send(&mut self, text: String, selected: Vec<PathBuf>) -> Task<Message> {
        if self.agent.busy {
            return Task::none();
        }
        let folder = self
            .tab_model
            .active_data::<Tab>()
            .and_then(|t| t.location.path_opt().cloned())
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("/"));
        self.ai_drawer_open = true;
        self.agent.prompt =
            crate::yuos_glue::agent::prompt(&self.agent.history, Some(&folder), &selected, &text);
        self.agent
            .history
            .push((crate::yuos_glue::agent::Role::User, text.clone()));
        self.agent.entries.push(AgentEntry::User(text));
        self.agent.cwd = folder;
        self.agent.turns.clear();
        self.agent.run += 1;
        self.agent.busy = true;
        self.agent.save();
        self.agent_step()
    }

    fn agent_step(&self) -> Task<Message> {
        let run = self.agent.run;
        let prompt = self.agent.prompt.clone();
        let turns = self.agent.turns.clone();
        cosmic::Task::future(async move {
            let outcome = crate::yuos_glue::agent::step(prompt, turns).await;
            cosmic::action::app(Message::AgentReply { run, outcome })
        })
    }

    fn finder_ai_drawer(&self) -> Element<'_, Message> {
        let tab_opt = self.tab_model.active_data::<Tab>();
        let folder_name = tab_opt.map(|t| t.title()).unwrap_or_else(|| fl!("home"));
        let selected_file = self
            .selected_paths(None)
            .next()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()));

        // Minimal borderless header (no horizontal divider line below!)
        let header = widget::container(
            widget::row::with_children([
                Self::yu_agent_icon(15).into(),
                widget::text::text("Yu Agent")
                    .size(12.5)
                    .font(cosmic::font::semibold())
                    .class(theme::Text::Color(cosmic::iced::Color::from_rgb8(0x18, 0x22, 0x32)))
                    .width(Length::Fill)
                    .into(),
                widget::button::custom(Self::toolbar_svg_icon("win-close", 12))
                    .padding([4, 5])
                    .class(crate::glass::toolbar_icon_button(false))
                    .on_press(Message::ToggleAiDrawer)
                    .into(),
            ])
            .align_y(Alignment::Center)
            .spacing(7),
        )
        .height(Length::Fixed(38.0))
        .align_y(Alignment::Center)
        .padding([4, 12, 0, 14])
        .width(Length::Fill);

        let folder_summary = {
            let items_opt = tab_opt.and_then(|t| t.items_opt());
            let total = items_opt.map(|i| i.len()).unwrap_or(0);
            let dirs = items_opt
                .map(|i| i.iter().filter(|x| x.metadata.is_dir()).count())
                .unwrap_or(0);
            let files = total.saturating_sub(dirs);
            let mut summary = format!(
                "{folder_name} contains {total} items ({dirs} folders, {files} files)."
            );
            if let Some(ref sel) = selected_file {
                summary.push_str(&format!(
                    "\n\nCurrently focused on \"{sel}\". Ask a question below or pick a quick action."
                ));
            } else {
                summary.push_str(
                    "\n\nSelect any item in the list or ask a question below.",
                );
            }
            summary
        };

        let plain_text = |text: String| -> Element<'_, Message> {
            widget::text::text(text)
                .size(12.0)
                .line_height(iced::widget::text::LineHeight::Absolute(18.0.into()))
                .font(cosmic::font::default())
                .class(theme::Text::Color(iced::Color::from_rgb8(0x25, 0x30, 0x41)))
                .into()
        };
        let palette = if theme::is_dark() {
            iced::Theme::Dark.palette()
        } else {
            iced::Theme::Light.palette()
        };
        let md_style = markdown::Style {
            font: cosmic::font::default(),
            ..markdown::Style::from_palette(palette)
        };
        let step_text = |text: String, color: iced::Color| -> Element<'_, Message> {
            widget::text::text(text)
                .size(11.0)
                .font(cosmic::font::default())
                .class(theme::Text::Color(color))
                .into()
        };

        let mut thread_items: Vec<Element<'_, Message>> =
            Vec::with_capacity(self.agent.entries.len() + 2);

        if self.agent.entries.is_empty() {
            thread_items.push(
                widget::container(plain_text(folder_summary))
                    .padding([4, 2])
                    .into(),
            );
        }

        for entry in &self.agent.entries {
            let item: Element<'_, Message> = match entry {
                AgentEntry::User(text) => widget::row::with_children([
                    widget::space::horizontal().width(Length::Fill).into(),
                    widget::container(
                        widget::text::text(text.as_str())
                            .size(12.0)
                            .font(cosmic::font::default())
                            .class(theme::Text::Color(cosmic::iced::Color::from_rgb8(
                                0x17, 0x25, 0x3b,
                            ))),
                    )
                    .padding([7, 12])
                    .width(Length::Shrink)
                    .class(theme::Container::custom(crate::glass::ai_user_bubble))
                    .into(),
                ])
                .into(),
                AgentEntry::Reply(_, items) => widget::container(
                    markdown::view(items, markdown::Settings::with_text_size(12, md_style))
                        .map(|_| Message::None),
                )
                .padding([2, 2])
                .into(),
                AgentEntry::Step(label, ok) => step_text(
                    format!("{} {label}", if *ok { "✓" } else { "✕" }),
                    if *ok {
                        iced::Color::from_rgb8(0x64, 0x74, 0x8b)
                    } else {
                        iced::Color::from_rgb8(0xc2, 0x41, 0x3b)
                    },
                ),
                AgentEntry::Note(text) => step_text(
                    text.clone(),
                    iced::Color::from_rgb8(0x94, 0x3a, 0x2f),
                ),
            };
            thread_items.push(item);
        }

        if self.agent.busy {
            thread_items.push(step_text(
                "Thinking…".to_string(),
                iced::Color::from_rgb8(0x64, 0x74, 0x8b),
            ));
        }

        // Soft rounded pill suggestion chips
        let chip = |label: &'static str, msg: Message| -> Element<'_, Message> {
            widget::button::custom(
                widget::text::text(label)
                    .size(11.0)
                    .font(cosmic::font::default())
                    .class(theme::Text::Color(cosmic::iced::Color::from_rgb8(0x33, 0x41, 0x55))),
            )
            .padding([5, 11])
            .class(crate::glass::ai_chip_button())
            .on_press(msg)
            .into()
        };

        let drawer_w = self.ai_drawer_width;
        let chips: Element<'_, Message> = if drawer_w >= 360.0 {
            widget::container(
                widget::row::with_children([
                    chip("Summarize", Message::AiSummarize(None)),
                    chip("Explain", Message::AiExplain(None)),
                    chip("Find Similar", Message::AiAssistFindSimilar),
                    chip("Open in Yu Agent ↗", Message::AskYu),
                ])
                .spacing(6),
            )
            .padding([4, 0])
            .into()
        } else if drawer_w >= 272.0 {
            widget::column::with_children([
                widget::row::with_children([
                    chip("Summarize", Message::AiSummarize(None)),
                    chip("Explain", Message::AiExplain(None)),
                    chip("Find Similar", Message::AiAssistFindSimilar),
                ])
                .spacing(6)
                .into(),
                widget::row::with_children([
                    chip("Open in Yu Agent ↗", Message::AskYu),
                ])
                .spacing(6)
                .into(),
            ])
            .spacing(6)
            .padding([4, 0])
            .into()
        } else {
            widget::column::with_children([
                widget::row::with_children([
                    chip("Summarize", Message::AiSummarize(None)),
                    chip("Explain", Message::AiExplain(None)),
                ])
                .spacing(6)
                .into(),
                widget::row::with_children([
                    chip("Find Similar", Message::AiAssistFindSimilar),
                    chip("Open in Yu Agent ↗", Message::AskYu),
                ])
                .spacing(6)
                .into(),
            ])
            .spacing(6)
            .padding([4, 0])
            .into()
        };
        if self.agent.entries.is_empty() {
            thread_items.push(chips);
        }

        let messages_col = widget::column::with_children(thread_items)
            .spacing(12)
            .padding([8, 14])
            .width(Length::Fill);

        // Unified floating Composer Card at the bottom (adaptive @context pills, NO horizontal lines!)
        let folder_pill: Element<'_, Message> = widget::container(
            widget::row::with_children([
                Self::sidebar_svg_icon("documents", false, 11).into(),
                widget::text::text(folder_name.clone())
                    .size(11.0)
                    .font(cosmic::font::default())
                    .class(theme::Text::Color(cosmic::iced::Color::from_rgb8(0x47, 0x55, 0x69)))
                    .wrapping(cosmic::iced::core::text::Wrapping::None)
                    .ellipsize(cosmic::iced::core::text::Ellipsize::End(
                        cosmic::iced::core::text::EllipsizeHeightLimit::Lines(1),
                    ))
                    .into(),
            ])
            .spacing(4)
            .align_y(Alignment::Center),
        )
        .padding([2, 7])
        .class(theme::Container::custom(crate::glass::ai_pill_surface))
        .into();

        let pills: Element<'_, Message> = if let Some(ref sel) = selected_file {
            let folder_px = (folder_name.chars().count() as f32 * 6.5) + 34.0;
            let avail_px = (drawer_w - 56.0 - folder_px).max(40.0);
            let max_chars = ((avail_px / 6.3).floor() as usize).max(7);
            let short_sel = if sel.chars().count() > max_chars {
                let prefix: String = sel.chars().take(max_chars.saturating_sub(1)).collect();
                format!("{prefix}…")
            } else {
                sel.clone()
            };
            let sel_pill: Element<'_, Message> = widget::container(
                widget::row::with_children([
                    Self::sidebar_svg_icon("accounting", false, 11).into(),
                    widget::text::text(short_sel)
                        .size(11.0)
                        .font(cosmic::font::default())
                        .class(theme::Text::Color(cosmic::iced::Color::from_rgb8(0x47, 0x55, 0x69)))
                        .wrapping(cosmic::iced::core::text::Wrapping::None)
                        .into(),
                ])
                .spacing(4)
                .align_y(Alignment::Center),
            )
            .padding([2, 7])
            .class(theme::Container::custom(crate::glass::ai_pill_surface))
            .into();

            if drawer_w < 245.0 {
                widget::column::with_children([folder_pill, sel_pill])
                    .spacing(4)
                    .into()
            } else {
                widget::row::with_children([folder_pill, sel_pill])
                    .spacing(5)
                    .align_y(Alignment::Center)
                    .into()
            }
        } else {
            folder_pill
        };

        let composer_inner = widget::text_input(
            "Ask Yu Agent…",
            &self.ai_assist_input,
        )
        .size(12.0)
        .style(theme::TextInput::EditableText)
        .on_input(Message::AiAssistInput)
        .on_submit(|_| Message::AiAssistSubmit)
        .width(Length::Fill);

        let (send_icon, send_msg) = if self.agent.busy {
            ("win-close", Message::AgentStop)
        } else {
            ("send-up", Message::AiAssistSubmit)
        };
        let send_btn = widget::button::custom(Self::toolbar_svg_icon(send_icon, 13))
            .width(Length::Fixed(26.0))
            .height(Length::Fixed(26.0))
            .padding(6)
            .class(crate::glass::ai_send_button())
            .on_press(send_msg);

        let composer_card = widget::container(
            widget::column::with_children([
                pills,
                widget::row::with_children([composer_inner.into(), send_btn.into()])
                    .spacing(6)
                    .align_y(Alignment::Center)
                    .into(),
            ])
            .spacing(6),
        )
        .padding([8, 10])
        .width(Length::Fill)
        .class(theme::Container::custom(crate::glass::ai_composer_card));

        let composer_wrap = widget::container(composer_card)
            .padding([4, 12, 12, 12])
            .width(Length::Fill);

        let drawer_col = widget::column::with_children([
            header.into(),
            cosmic::iced::widget::scrollable(messages_col)
                .anchor_bottom()
                .width(Length::Fill)
                .height(Length::Fill)
                .into(),
            composer_wrap.into(),
        ])
        .width(Length::Fixed(drawer_w))
        .height(Length::Fill);

        let drawer_box = widget::container(drawer_col)
            .width(Length::Fixed(drawer_w))
            .height(Length::Fill)
            .class(theme::Container::custom(crate::glass::ai_drawer_surface));

        let ai_dragging = self.active_splitter == Some(SplitterKind::AiDrawer);
        let v_rule = cosmic::iced::widget::rule::vertical(1).class(if ai_dragging {
            crate::glass::splitter_active_rule()
        } else {
            crate::glass::sidebar_rule()
        });
        let ai_splitter = crate::mouse_area::MouseArea::new(
            widget::container(v_rule)
                .width(Length::Fixed(5.0))
                .height(Length::Fill)
                .align_x(Alignment::Center),
        )
        .interaction(cosmic::iced::core::mouse::Interaction::ResizingHorizontally)
        .on_press(|_| Message::SplitterStart(SplitterKind::AiDrawer));

        widget::row::with_children([ai_splitter.into(), drawer_box.into()])
            .height(Length::Fill)
            .into()
    }

    fn finder_bottom_bar(&self) -> Element<'_, Message> {
        let left_crumbs: Element<'_, Message> =
            self.finder_path_bar().unwrap_or_else(|| widget::space::horizontal().into());

        let right_summary: Element<'_, Message> = if let Some(tab) =
            self.tab_model.active_data::<Tab>()
            && let Some(items) = tab.items_opt()
        {
            let total = items.len();
            let selected = items.iter().filter(|i| i.selected).count();
            let counts = if selected > 0 {
                format!(
                    "{}, {}",
                    fl!("status-bar-selected", count = selected),
                    fl!("status-bar-items", count = total)
                )
            } else {
                fl!("status-bar-items", count = total)
            };
            let label = match tab
                .location
                .path_opt()
                .and_then(|p| finder_free_space(p.as_path()))
            {
                Some(bytes) => format!(
                    "{counts}, {}",
                    fl!("status-bar-available", size = tab::format_size(bytes))
                ),
                None => counts,
            };
            widget::text::text(label)
                .size(11.5)
                .font(cosmic::font::default())
                .class(theme::Text::Color(cosmic::iced::Color::from_rgb8(0x55, 0x62, 0x75)))
                .into()
        } else {
            widget::space::horizontal().into()
        };

        let bar = widget::container(
            widget::row::with_children([
                left_crumbs,
                widget::space::horizontal().width(Length::Fill).into(),
                right_summary,
            ])
            .align_y(Alignment::Center)
            .spacing(8),
        )
        .height(Length::Fixed(26.0))
        .align_y(Alignment::Center)
        .padding([0, 12])
        .width(Length::Fill)
        .class(theme::Container::custom(crate::glass::bottom_bar_surface));

        let hairline = cosmic::iced::widget::rule::horizontal(1).class(crate::glass::divider_rule());
        widget::column::with_children([hairline.into(), bar.into()])
            .width(Length::Fill)
            .into()
    }

    fn finder_path_bar(&self) -> Option<Element<'_, Message>> {
        if !self.config.show_path_bar {
            return None;
        }
        let tab = self.tab_model.active_data::<Tab>()?;
        let path = tab.location.path_opt()?.clone();
        let location = tab.location.clone();

        let home = home_dir();
        let mut segments: Vec<PathBuf> = if let Ok(rel) = path.strip_prefix(&home) {
            let mut v = vec![home.clone()];
            let mut cur = home.clone();
            for comp in rel.components() {
                cur.push(comp);
                v.push(cur.clone());
            }
            v
        } else {
            let mut v: Vec<PathBuf> = path
                .ancestors()
                .filter(|p| !p.as_os_str().is_empty())
                .map(|p| p.to_path_buf())
                .collect();
            v.reverse();
            v
        };
        if segments.is_empty() {
            segments.push(path.clone());
        }

        let cosmic_theme::Spacing { space_xxs, .. } = theme::spacing();
        let mut children: Vec<Element<'_, Message>> = Vec::new();
        let last_index = segments.len().saturating_sub(1);
        for (idx, segment) in segments.into_iter().enumerate() {
            let is_home_seg = segment == home;
            let ico_kind = if is_home_seg { "home" } else { "folder" };
            let label = if segment.parent().is_none() {
                "/".to_string()
            } else {
                segment
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| segment.to_string_lossy().into_owned())
            };
            children.push(Self::sidebar_svg_icon(ico_kind, false, 13).into());
            if idx == last_index {
                children.push(
                    widget::text::text(label)
                        .size(11.5)
                        .font(cosmic::font::default())
                        .class(theme::Text::Color(cosmic::iced::Color::from_rgb8(0x55, 0x62, 0x75)))
                        .into(),
                );
            } else {
                let target = location.with_path(segment);
                children.push(
                    widget::button::custom(
                        widget::text::text(label)
                            .size(11.5)
                            .font(cosmic::font::default())
                            .class(theme::Text::Color(cosmic::iced::Color::from_rgb8(0x55, 0x62, 0x75))),
                    )
                    .on_press(Message::TabMessage(None, tab::Message::Location(target)))
                    .padding([1, 3])
                    .class(crate::glass::sidebar_chevron_button(false))
                    .into(),
                );
                children.push(
                    widget::text::text("›")
                        .size(11.5)
                        .font(cosmic::font::default())
                        .class(theme::Text::Color(cosmic::iced::Color::from_rgb8(0x98, 0xa3, 0xb4)))
                        .into(),
                );
            }
        }

        Some(
            widget::row::with_children(children)
                .spacing(space_xxs)
                .align_y(Alignment::Center)
                .into(),
        )
    }

    fn home_dashboard<'a>(&'a self, entity: Entity, tab: &'a Tab) -> Element<'a, Message> {
        widget::responsive(move |size| self.home_dashboard_responsive(entity, tab, size)).into()
    }

    fn home_dashboard_responsive(
        &self,
        entity: Entity,
        tab: &Tab,
        size: Size,
    ) -> Element<'_, Message> {
        let cosmic_theme::Spacing {
            space_xs,
            space_s,
            space_m,
            space_l,
            ..
        } = theme::spacing();
        let compact = self.core.is_condensed() || size.width < 760.0;

        let heading = widget::row::with_children(vec![
            widget::column::with_children(vec![
                widget::text::title2(fl!("home-dashboard-welcome")).into(),
                widget::text::body(fl!("home-dashboard-subtitle")).into(),
            ])
            .spacing(space_xs)
            .into(),
            widget::space::horizontal().into(),
            widget::button::standard(fl!("home-dashboard-browse"))
                .on_press(Message::HomeDashboardShow(false))
                .into(),
        ])
        .align_y(Alignment::Center)
        .spacing(space_s);

        let folders: Vec<_> = [
            (fl!("home-dashboard-documents"), dirs::document_dir()),
            (fl!("home-dashboard-downloads"), dirs::download_dir()),
            (fl!("home-dashboard-pictures"), dirs::picture_dir()),
            (fl!("home-dashboard-music"), dirs::audio_dir()),
            (fl!("home-dashboard-videos"), dirs::video_dir()),
        ]
        .into_iter()
        .filter_map(|(label, path)| crate::gui_user_path(path).map(|path| (label, path)))
        .collect();

        let folder_cards: Element<'_, Message> = if compact {
            widget::column::with_children(
                folders
                    .iter()
                    .map(|(label, path)| {
                        self.dashboard_folder_card(entity, label.clone(), path.clone())
                    })
                    .collect::<Vec<_>>(),
            )
            .spacing(space_s)
            .into()
        } else {
            let mut rows = widget::column::with_capacity(2).spacing(space_s);
            for chunk in folders.chunks(3) {
                let mut row = widget::row::with_capacity(3)
                    .spacing(space_s)
                    .width(Length::Fill);
                for (label, path) in chunk {
                    row = row.push(self.dashboard_folder_card(entity, label.clone(), path.clone()));
                }
                for _ in chunk.len()..3 {
                    row = row.push(widget::space::horizontal().width(Length::Fill));
                }
                rows = rows.push(row);
            }
            rows.into()
        };

        let folder_section = widget::column::with_children(vec![
            widget::text::heading(fl!("home-dashboard-folders")).into(),
            folder_cards,
        ])
        .spacing(space_s);

        let home_items = tab.items_opt().map(Vec::len);
        let summary_text = match home_items {
            Some(items) => fl!(
                "home-dashboard-summary",
                items = items,
                folders = folders.len()
            ),
            None => fl!("home-dashboard-loading"),
        };
        let recent_note = if !self.config.show_recents {
            fl!("home-dashboard-recents-hidden")
        } else {
            match &self.home_dashboard {
                None => fl!("home-dashboard-loading"),
                Some(data) => data.recent_files().next().map_or_else(
                    || fl!("home-dashboard-summary-no-recent"),
                    |recent| {
                        fl!(
                            "home-dashboard-summary-recent",
                            name = recent.display_name.as_str()
                        )
                    },
                ),
            }
        };
        let summary = widget::container(
            widget::column::with_children(vec![
                widget::row::with_children(vec![
                    widget::icon::from_name("face-smile-symbolic")
                        .size(24)
                        .into(),
                    widget::text::heading(fl!("home-dashboard-ai-summary")).into(),
                ])
                .align_y(Alignment::Center)
                .spacing(space_s)
                .into(),
                widget::text::body(summary_text).into(),
                widget::text::body(recent_note).into(),
            ])
            .spacing(space_xs),
        )
        .padding(space_m)
        .width(Length::Fill)
        .class(theme::Container::custom(
            crate::glass::dashboard_accent_card,
        ));

        let main = widget::column::with_children(vec![
            heading.into(),
            folder_section.into(),
            summary.into(),
        ])
        .spacing(space_l)
        .width(Length::Fill);
        let rail = self.home_dashboard_rail(entity);

        let body: Element<'_, Message> = if compact {
            widget::column::with_children(vec![main.into(), rail])
                .spacing(space_l)
                .width(Length::Fill)
                .into()
        } else {
            widget::row::with_children(vec![
                main.into(),
                widget::container(rail).width(Length::Fixed(280.0)).into(),
            ])
            .spacing(space_l)
            .align_y(Alignment::Start)
            .width(Length::Fill)
            .into()
        };

        widget::scrollable(
            widget::container(body)
                .padding([space_m, space_l])
                .width(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn dashboard_folder_card(
        &self,
        entity: Entity,
        label: String,
        path: PathBuf,
    ) -> Element<'_, Message> {
        let cosmic_theme::Spacing {
            space_xs, space_s, ..
        } = theme::spacing();
        widget::button::custom(
            widget::column::with_children(vec![
                widget::icon::icon(tab::folder_icon(&path, 42))
                    .size(42)
                    .into(),
                widget::text::heading(label).into(),
            ])
            .spacing(space_xs)
            .align_x(Alignment::Start),
        )
        .on_press(Message::TabMessage(
            Some(entity),
            tab::Message::Location(Location::Path(path)),
        ))
        .padding(space_s)
        .width(Length::Fill)
        .height(Length::Fixed(104.0))
        .class(crate::glass::dashboard_button())
        .into()
    }

    fn home_dashboard_rail(&self, entity: Entity) -> Element<'_, Message> {
        let cosmic_theme::Spacing {
            space_xs,
            space_s,
            space_m,
            ..
        } = theme::spacing();

        let storage_content: Element<'_, Message> = match &self.home_dashboard {
            None => widget::text::body(fl!("home-dashboard-loading")).into(),
            Some(data) => match data.storage {
                Some(storage) if storage.total > 0 => {
                    let used = storage.total.saturating_sub(storage.free);
                    let progress = (used as f32 / storage.total as f32).clamp(0.0, 1.0);
                    widget::column::with_children(vec![
                        widget::text::body(fl!(
                            "home-dashboard-storage-used",
                            used = tab::format_size(used),
                            total = tab::format_size(storage.total)
                        ))
                        .into(),
                        widget::determinate_linear(progress)
                            .girth(Length::Fixed(6.0))
                            .into(),
                        widget::text::body(fl!(
                            "home-dashboard-storage-available",
                            available = tab::format_size(storage.available)
                        ))
                        .into(),
                    ])
                    .spacing(space_s)
                    .into()
                }
                _ => widget::text::body(fl!("home-dashboard-unavailable")).into(),
            },
        };
        let storage = self.dashboard_rail_card(
            fl!("home-dashboard-storage"),
            "drive-harddisk-symbolic",
            storage_content,
        );

        let recent_content: Element<'_, Message> = if !self.config.show_recents {
            widget::text::body(fl!("home-dashboard-recents-hidden")).into()
        } else {
            match &self.home_dashboard {
                None => widget::text::body(fl!("home-dashboard-loading")).into(),
                Some(data) if data.recent_files().next().is_none() => {
                    widget::text::body(fl!("home-dashboard-no-recents")).into()
                }
                Some(data) => widget::column::with_children(
                    data.recent_files()
                        .map(|recent| {
                            widget::button::custom(
                                widget::row::with_children(vec![
                                    widget::icon::icon(recent.icon.clone()).size(20).into(),
                                    widget::text::body(recent.display_name.clone())
                                        .wrapping(cosmic::iced::widget::text::Wrapping::WordOrGlyph)
                                        .into(),
                                ])
                                .align_y(Alignment::Center)
                                .spacing(space_s),
                            )
                            .on_press(Message::TabMessage(
                                Some(entity),
                                tab::Message::Open(Some(recent.path.clone())),
                            ))
                            .padding(space_xs)
                            .width(Length::Fill)
                            .class(crate::glass::dashboard_button())
                            .into()
                        })
                        .collect::<Vec<_>>(),
                )
                .spacing(space_xs)
                .into(),
            }
        };
        let recents = self.dashboard_rail_card(
            fl!("home-dashboard-recent-files"),
            "document-open-recent-symbolic",
            recent_content,
        );

        let suggestions_content = widget::column::with_children(vec![
            widget::row::with_children(vec![
                widget::icon::from_name("emblem-ok-symbolic")
                    .size(18)
                    .into(),
                widget::text::body(fl!("home-dashboard-suggestion-organize")).into(),
            ])
            .align_y(Alignment::Start)
            .spacing(space_s)
            .into(),
            widget::row::with_children(vec![
                widget::icon::from_name("document-open-recent-symbolic")
                    .size(18)
                    .into(),
                widget::text::body(fl!("home-dashboard-suggestion-recents")).into(),
            ])
            .align_y(Alignment::Start)
            .spacing(space_s)
            .into(),
        ])
        .spacing(space_s)
        .into();
        let suggestions = self.dashboard_rail_card(
            fl!("home-dashboard-suggestions"),
            "dialog-information-symbolic",
            suggestions_content,
        );

        widget::column::with_children(vec![storage, recents, suggestions])
            .spacing(space_m)
            .width(Length::Fill)
            .into()
    }

    fn dashboard_rail_card<'a>(
        &self,
        title: String,
        icon_name: &'static str,
        content: Element<'a, Message>,
    ) -> Element<'a, Message> {
        let cosmic_theme::Spacing {
            space_s, space_m, ..
        } = theme::spacing();
        widget::container(
            widget::column::with_children(vec![
                widget::row::with_children(vec![
                    widget::icon::from_name(icon_name).size(20).into(),
                    widget::text::heading(title).into(),
                ])
                .align_y(Alignment::Center)
                .spacing(space_s)
                .into(),
                content,
            ])
            .spacing(space_m),
        )
        .padding(space_m)
        .width(Length::Fill)
        .class(theme::Container::custom(crate::glass::dashboard_card))
        .into()
    }
}

/// Free bytes available on the filesystem holding `path`. Best-effort:
/// returns `None` on any `statvfs(3)` error (path missing, permission
/// denied, non-UTF-8 conversion). Linux/Wayland is the target — on
/// macOS the symbol exists but exact semantics may differ; both work
/// for our display purpose.
fn finder_free_space(path: &std::path::Path) -> Option<u64> {
    finder_storage_usage(path).map(|storage| storage.available)
}

fn is_home_location(location: &Location) -> bool {
    matches!(
        location,
        Location::Path(path) if crate::gui_user_path(dirs::home_dir()).as_ref() == Some(path)
    )
}

fn has_direct_selection(location: &Location, selection_paths: Option<&[PathBuf]>) -> bool {
    location.path_opt().is_some_and(|directory| {
        selection_paths
            .is_some_and(|paths| paths.iter().any(|path| path.parent() == Some(directory)))
    })
}

fn finder_storage_usage(path: &std::path::Path) -> Option<DashboardStorage> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    let c = CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    let rc = unsafe { libc::statvfs(c.as_ptr(), &mut s) };
    if rc != 0 {
        return None;
    }
    let block_size = s.f_frsize as u64;
    Some(DashboardStorage {
        total: (s.f_blocks as u64).saturating_mul(block_size),
        free: (s.f_bfree as u64).saturating_mul(block_size),
        available: (s.f_bavail as u64).saturating_mul(block_size),
    })
}

/// Implement [`Application`] to integrate with COSMIC.
impl Application for App {
    /// Default async executor to use with the app.
    type Executor = executor::Default;

    /// Argument received
    type Flags = Flags;

    /// Message type specific to our [`App`].
    type Message = Message;

    /// The unique application ID to supply to the window manager.
    const APP_ID: &'static str = "com.yuos.Files";

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    /// Creates the application, and optionally emits command on initialize.
    fn init(mut core: Core, flags: Self::Flags) -> (Self, Task<Self::Message>) {
        core.window.context_is_overlay = false;
        match flags.mode {
            Mode::App => {
                core.window.content_container = false;
                core.window.show_window_menu = false;
                core.window.show_headerbar = false;
                core.window.show_maximize = false;
                core.window.show_minimize = false;
                core.window.show_context = flags.config.show_details;
            }
            Mode::Desktop => {
                core.window.content_container = false;
                core.window.show_window_menu = false;
                core.window.show_headerbar = false;
                core.window.sharp_corners = false;
                core.window.show_maximize = false;
                core.window.show_minimize = false;
                core.window.use_template = true;
            }
        }

        let applications_dir = if matches!(flags.mode, Mode::App) {
            match crate::applications::prepare_directory() {
                Ok(path) => Some(path),
                Err(error) => {
                    log::warn!("failed to prepare Applications folder: {error}");
                    None
                }
            }
        } else {
            None
        };

        let app_themes = vec![fl!("match-desktop"), fl!("dark"), fl!("light")];

        let key_binds = key_binds(&match flags.mode {
            Mode::App => tab::Mode::App,
            Mode::Desktop => tab::Mode::Desktop,
        });

        // Create a dedicated thread for the compio runtime to handle operations on.
        // Supports io_uring on Linux, IOPC on Windows, and polling everywhere else.
        let (compio_tx, mut compio_rx) = mpsc::channel(1);
        let tokio_handle = tokio::runtime::Handle::current();
        std::thread::spawn(move || {
            let _tokio = tokio_handle.enter();
            compio::runtime::RuntimeBuilder::new()
                .build()
                .unwrap()
                .block_on(async move {
                    while let Some(task) = compio_rx.recv().await {
                        compio::runtime::spawn(task).detach();
                    }
                });
        });

        let about = About::default()
            .name(fl!("yuos-files"))
            .icon(icon::from_name(Self::APP_ID))
            .version(env!("CARGO_PKG_VERSION"))
            .author("System76")
            .comments(fl!("comment"))
            .license("GPL-3.0-only")
            .license_url("https://spdx.org/licenses/GPL-3.0-only")
            .developers([("Jeremy Soller", "jeremy@system76.com")])
            .links([
                (fl!("repository"), "https://github.com/pop-os/cosmic-files"),
                (
                    fl!("support"),
                    "https://github.com/pop-os/cosmic-files/issues",
                ),
            ]);

        let mut app = Self {
            core,
            about,
            applications_dir,
            nav_bar_context_id: segmented_button::Entity::null(),
            nav_model: segmented_button::ModelBuilder::default().build(),
            tab_model: segmented_button::ModelBuilder::default().build(),
            config_handler: flags.config_handler,
            state_handler: flags.state_handler,
            config: flags.config,
            state: flags.state,
            mode: flags.mode,
            app_themes,
            compio_tx,
            context_page: ContextPage::Preview(None, PreviewKind::Selected),
            dialog_pages: DialogPages::new(),
            dialog_text_input: widget::Id::new("Dialog Text Input"),
            key_binds,
            margin: FxHashMap::default(),
            mime_app_cache: MimeAppCache::new(),
            modifiers: Modifiers::empty(),
            mounter_items: FxHashMap::default(),
            must_save_sort_names: false,
            network_drive_connecting: None,
            network_drive_input: String::new(),
            ai_assist_input: String::new(),
            ai_assist_status: AiAssistStatus::Idle,
            ai_drawer_open: false,
            sidebar_width: 180.0,
            ai_drawer_width: 292.0,
            active_splitter: None,
            agent: AgentChat::load(),
            sidebar_expanded: {
                let mut set = FxHashSet::default();
                let h = home_dir();
                set.insert(h.clone());
                set.insert(h.join("Documents"));
                set
            },
            sidebar_recents_expanded: false,
            sidebar_tags_expanded: true,
            sidebar_tag_menu: None,
            workspaces_cache: Vec::new(),
            #[cfg(feature = "notify")]
            notification_opt: None,
            #[cfg(all(feature = "wayland", feature = "desktop-applet"))]
            overlap: FxHashMap::default(),
            pending_operation_id: 0,
            pending_operations: BTreeMap::new(),
            progress_operations: BTreeSet::new(),
            complete_operations: BTreeMap::new(),
            failed_operations: BTreeMap::new(),
            home_dashboard: None,
            home_dashboard_tabs: FxHashSet::default(),
            scrollable_id: widget::Id::new("File Scrollable"),
            search_id: widget::Id::new("File Search"),
            size: None,
            #[cfg(all(feature = "wayland", feature = "desktop-applet"))]
            surface_ids: FxHashMap::default(),
            #[cfg(all(feature = "wayland", feature = "desktop-applet"))]
            surface_names: FxHashMap::default(),
            toasts: widget::toaster::Toasts::new(Message::CloseToast),
            watcher_opt: None,
            windows: FxHashMap::default(),
            nav_dnd_hover: None,
            tab_dnd_hover: None,
            type_select_prefix: String::new(),
            type_select_last_key: None,
            nav_drag_id: DragId::new(),
            tab_drag_id: DragId::new(),
            auto_scroll_speed: None,
            file_dialog_opt: None,
            clipboard_cache: ClipboardCache::Empty,
            #[cfg(all(feature = "wayland", feature = "desktop-applet"))]
            layer_sizes: FxHashMap::default(),
        };

        let mut commands = vec![
            app.update_config(),
            app.update(Message::CheckClipboard),
            app.refresh_home_dashboard(),
            app.update(Message::WorkspacesRefresh),
        ];

        for location in flags.locations {
            if let Some(path) = location.path_opt()
                && path.is_file()
                && let Some(parent) = path.parent()
            {
                commands.push(app.open_tab(
                    Location::Path(parent.to_path_buf()),
                    true,
                    Some(vec![path.clone()]),
                ));
                continue;
            }
            commands.push(app.open_tab(location, true, None));
        }
        for location in flags.uris {
            if let Some(e) = app.nav_model.iter().find(|e| {
                app.nav_model.data::<Location>(*e).is_some_and(
                    |l| matches!(l, Location::Network(uri, ..) if *uri == *location.as_str()),
                )
            }) {
                commands.push(cosmic::task::message(cosmic::Action::App(
                    Message::NetworkDriveOpenEntityAfterMount { entity: e },
                )));
            }
        }

        if app.tab_model.entity_at(0).is_none() {
            let initial_dir = if yuos_sdk::gui::is_gui_launch() {
                home_dir()
            } else {
                env::current_dir().unwrap_or_else(|_| home_dir())
            };
            commands.push(app.open_tab(Location::Path(initial_dir), true, None));
        }

        (app, Task::batch(commands))
    }

    fn nav_bar(&self) -> Option<Element<'_, cosmic::Action<Self::Message>>> {
        if matches!(self.mode, Mode::App) {
            // view() draws the sidebar, but a condensed window with the sidebar open hides
            // view(), so the sidebar must replace the content here instead.
            if self.core.is_condensed() && self.core.nav_bar_active() {
                return Some(self.finder_sidebar().map(cosmic::Action::App));
            }
            return None;
        }
        if !self.core.nav_bar_active() {
            return None;
        }

        let nav_model = self.nav_model()?;

        let mut nav = cosmic::widget::nav_bar(nav_model, |entity| {
            cosmic::Action::Cosmic(cosmic::app::Action::NavBar(entity))
        })
        .drag_id(self.nav_drag_id)
        .on_dnd_enter(|entity, _| cosmic::Action::App(Message::DndEnterNav(entity)))
        .on_dnd_leave(|_| cosmic::Action::App(Message::DndExitNav))
        .on_dnd_drop(|entity, data, action| {
            cosmic::Action::App(Message::DndDropNav(entity, data, action))
        })
        .on_context(|entity| cosmic::Action::App(Message::NavBarContext(entity)))
        .on_close(|entity| cosmic::Action::App(Message::NavBarClose(entity)))
        .on_middle_press(|entity| {
            cosmic::Action::App(Message::NavMenuAction(NavMenuAction::OpenInNewTab(entity)))
        })
        .context_menu(self.nav_context_menu(self.nav_bar_context_id))
        .close_icon(icon::from_name("media-eject-symbolic").size(16).icon())
        .into_container()
        .class(theme::Container::custom(crate::glass::navigation));

        if !self.core.is_condensed() {
            nav = nav.max_width(168);
        }

        Some(Element::from(
            nav.width(Length::Shrink).height(Length::Fill),
        ))
    }

    fn nav_context_menu(
        &self,
        entity: widget::nav_bar::Id,
    ) -> Option<Vec<widget::menu::Tree<cosmic::Action<Self::Message>>>> {
        let favorite_index_opt = self.nav_model.data::<FavoriteIndex>(entity);
        let location_opt = self.nav_model.data::<Location>(entity);

        let mut items = Vec::with_capacity(7);

        if location_opt
            .and_then(Location::path_opt)
            .is_some_and(|x| x.is_file())
        {
            items.push(cosmic::widget::menu::Item::Button(
                fl!("open"),
                None,
                NavMenuAction::Open(entity),
            ));
            items.push(cosmic::widget::menu::Item::Button(
                fl!("menu-open-with"),
                None,
                NavMenuAction::OpenWith(entity),
            ));
        } else {
            items.push(cosmic::widget::menu::Item::Button(
                fl!("open-in-new-tab"),
                None,
                NavMenuAction::OpenInNewTab(entity),
            ));
            items.push(cosmic::widget::menu::Item::Button(
                fl!("open-in-new-window"),
                None,
                NavMenuAction::OpenInNewWindow(entity),
            ));
        }
        if let Some(path) = location_opt.and_then(Location::path_opt) {
            let selected_dir = usize::from(path.is_dir());
            let action_items: Vec<_> = self
                .config
                .context_actions
                .iter()
                .enumerate()
                .filter(|(_, action)| action.matches_selection(1, selected_dir))
                .map(|(i, action)| {
                    cosmic::widget::menu::Item::Button(
                        action.name.clone(),
                        None,
                        NavMenuAction::RunContextAction(entity, i),
                    )
                })
                .collect();

            if !action_items.is_empty() {
                items.push(cosmic::widget::menu::Item::Divider);
                items.extend(action_items);
            }
        }
        items.push(cosmic::widget::menu::Item::Divider);
        if matches!(location_opt, Some(Location::Path(..))) {
            items.push(cosmic::widget::menu::Item::Button(
                fl!("show-details"),
                None,
                NavMenuAction::Preview(entity),
            ));
        }
        items.push(cosmic::widget::menu::Item::Divider);
        if favorite_index_opt.is_some() {
            items.push(cosmic::widget::menu::Item::Button(
                fl!("remove-from-sidebar"),
                None,
                NavMenuAction::RemoveFromSidebar(entity),
            ));
        }

        if matches!(location_opt, Some(Location::Recents)) && tab::has_recents() {
            items.push(cosmic::widget::menu::Item::Button(
                fl!("clear-recents-history"),
                None,
                NavMenuAction::ClearRecents,
            ));
        }

        if matches!(location_opt, Some(Location::Trash)) && !Trash::is_empty() {
            items.push(cosmic::widget::menu::Item::Button(
                fl!("empty-trash"),
                None,
                NavMenuAction::EmptyTrash,
            ));
        }

        Some(cosmic::widget::menu::items(&HashMap::new(), items))
    }

    fn nav_model(&self) -> Option<&segmented_button::SingleSelectModel> {
        match self.mode {
            Mode::App => Some(&self.nav_model),
            Mode::Desktop => None,
        }
    }

    fn on_nav_select(&mut self, entity: Entity) -> Task<Self::Message> {
        self.nav_model.activate(entity);
        if let Some(location) = self.nav_model.data::<Location>(entity) {
            let should_open = match location {
                #[cfg(feature = "gvfs")]
                Location::Network(uri, name, Some(path))
                    if !path.try_exists().unwrap_or_default() =>
                {
                    let mut found = false;

                    if let Some(key) = self
                        .mounter_items
                        .iter()
                        .find_map(|(k, items)| {
                            items.iter().find_map(|item| {
                                found |= item.path().is_some_and(|p| path.starts_with(&p))
                                    || item.name() == *name
                                    || item.uri() == *uri;
                                (!item.is_mounted() && found).then_some(*k)
                            })
                        })
                        .or(if found {
                            None
                        } else {
                            // TODO do we need to choose the correct mounter?
                            self.mounter_items.keys().copied().next()
                        })
                        && let Some(mounter) = MOUNTERS.get(&key)
                    {
                        return mounter.network_drive(uri.clone()).map(move |()| {
                            cosmic::Action::App(Message::NetworkDriveOpenEntityAfterMount {
                                entity,
                            })
                        });
                    }

                    log::warn!(
                        "failed to open favorite, path does not exist: {}",
                        path.display()
                    );
                    return self.push_dialog(
                        DialogPage::FavoritePathError {
                            path: path.clone(),
                            entity,
                        },
                        Some(FAVORITE_PATH_ERROR_REMOVE_BUTTON_ID.clone()),
                    );
                }
                Location::Path(path) | Location::Network(_, _, Some(path)) => {
                    match path.try_exists() {
                        Ok(true) => true,
                        Ok(false) => {
                            log::warn!(
                                "failed to open favorite, path does not exist: {}",
                                path.display()
                            );
                            return self.push_dialog(
                                DialogPage::FavoritePathError {
                                    path: path.clone(),
                                    entity,
                                },
                                Some(FAVORITE_PATH_ERROR_REMOVE_BUTTON_ID.clone()),
                            );
                        }
                        Err(err) => {
                            log::warn!(
                                "failed to open favorite for path: {}, {}",
                                path.display(),
                                err
                            );
                            return self.push_dialog(
                                DialogPage::FavoritePathError {
                                    path: path.clone(),
                                    entity,
                                },
                                Some(FAVORITE_PATH_ERROR_REMOVE_BUTTON_ID.clone()),
                            );
                        }
                    }
                }

                _ => true,
            };

            if should_open {
                let message = Message::TabMessage(None, tab::Message::Location(location.clone()));
                return self.update(message);
            }
        }
        if let Some(data) = self.nav_model.data::<MounterData>(entity)
            && let Some(mounter) = MOUNTERS.get(&data.0)
        {
            return mounter
                .mount(data.1.clone())
                .map(|()| cosmic::action::none());
        }
        Task::none()
    }

    fn on_app_exit(&mut self) -> Option<Message> {
        Some(Message::WindowClose)
    }

    fn on_close_requested(&self, id: window::Id) -> Option<Self::Message> {
        Some(Message::WindowCloseRequested(id))
    }

    fn on_context_drawer(&mut self) -> Task<Self::Message> {
        if let ContextPage::Preview(..) = self.context_page {
            // Persist state of preview page
            if self.core.window.show_context != self.config.show_details {
                return self.update(Message::Preview(None));
            }
        }
        Task::none()
    }

    fn on_escape(&mut self) -> Task<Self::Message> {
        let entity = self.tab_model.active();

        // Close dialog if open
        if let Some((_page, task)) = self.dialog_pages.pop_front() {
            return task;
        }

        // Close gallery mode if open
        if let Some(tab) = self.tab_model.data_mut::<Tab>(entity)
            && tab.gallery
        {
            tab.gallery = false;
            return Task::none();
        }

        // Close menus and context panes in order per message
        // Why: It'd be weird to close everything all at once
        // Usually, the Escape key (for example) closes menus and panes one by one instead
        // of closing everything on one press
        if self.core.window.show_context {
            self.set_show_context(false);
            return cosmic::task::message(cosmic::action::app(Message::SetShowDetails(false)));
        }
        if let Some(tab) = self.tab_model.data_mut::<Tab>(entity) {
            if tab.location_context_menu_index.is_some() {
                tab.location_context_menu_index = None;
                return Task::none();
            }

            if tab.context_menu.is_some() {
                return self.update(Message::TabMessage(
                    Some(entity),
                    tab::Message::ContextMenu(None, None),
                ));
            }

            if tab.edit_location.is_some() {
                tab.edit_location = None;
                return Task::none();
            }

            let had_focused_button = tab.select_focus_id().is_some();
            if tab.select_none() {
                if had_focused_button {
                    // Unfocus if there was a focused button
                    return widget::button::focus(widget::Id::unique());
                }
                return Task::none();
            }
        }

        if self.search_get().is_some() {
            // Close search if open
            return self.search_set_active(None);
        }

        Task::none()
    }

    /// Handle application events here.
    fn update(&mut self, message: Self::Message) -> Task<Self::Message> {
        if self.sidebar_tag_menu.is_some()
            && !matches!(
                message,
                Message::None
                    | Message::SidebarTagMenu(..)
                    | Message::SidebarSetTagColor(..)
                    | Message::SidebarPromptRenameTag(..)
                    | Message::SidebarDeleteTag(..)
                    | Message::SidebarPromptNewTag
                    | Message::FinderSidebarAction(..)
                    | Message::ModifiersChanged(..)
                    | Message::WorkspacesRefresh
                    | Message::WorkspacesLoaded(..)
                    | Message::HomeDashboardRefresh
                    | Message::HomeDashboardLoaded(..)
                    | Message::CheckClipboard
                    | Message::TabRescan(..)
                    | Message::TabMessage(
                        _,
                        tab::Message::Scroll(..)
                            | tab::Message::Thumbnail(..)
                            | tab::Message::DirectorySize(..)
                            | tab::Message::ImageDecoded(..)
                            | tab::Message::HighlightActivate(..)
                            | tab::Message::HighlightDeactivate(..)
                    )
            )
        {
            self.sidebar_tag_menu = None;
        }
        // Helper for updating config values efficiently
        macro_rules! config_set {
            ($name: ident, $value: expr) => {
                match &self.config_handler {
                    Some(config_handler) => {
                        match paste::paste! { self.config.[<set_ $name>](config_handler, $value) } {
                            Ok(_) => {}
                            Err(err) => {
                                log::warn!(
                                    "failed to save config {:?}: {}",
                                    stringify!($name),
                                    err
                                );
                            }
                        }
                    }
                    None => {
                        self.config.$name = $value;
                        log::warn!(
                            "failed to save config {:?}: no config handler",
                            stringify!($name)
                        );
                    }
                }
            };
        }

        if self.home_dashboard_active() && message.uses_hidden_home_items() {
            return Task::none();
        }

        match message {
            Message::AddToSidebar(entity_opt) => {
                let mut favorites = self.config.favorites.clone();
                // check if the selected entity is in the current tab
                // else just use the selected entity and check its location
                let entity = entity_opt.unwrap_or_else(|| self.tab_model.active());

                for path in self.selected_paths(entity_opt) {
                    let is_network = self.tab_model.data::<Tab>(entity).and_then(|tab| {
                        let in_current_tab = tab
                            .location
                            .path_opt()
                            .zip(path.parent())
                            .is_some_and(|(t_path, parent)| parent == t_path);
                        let tab = if in_current_tab {
                            self.tab_model
                                .data::<Tab>(self.tab_model.active())
                                .unwrap_or(tab)
                        } else {
                            tab
                        };

                        let name = Location::Path(path.clone()).title();
                        if let Location::Network(uri, _, _) = tab
                            .items_opt
                            .as_ref()
                            .and_then(|items| items.iter().find(|&i| i.path_opt() == Some(&path)))
                            .unwrap()
                            .location_opt
                            .as_ref()
                            .unwrap()
                        {
                            Some((uri.clone(), name, path.clone()))
                        } else {
                            None
                        }
                    });
                    let name = Location::Path(path.clone()).title();
                    let favorite = if let Some((uri, _, _)) = is_network.clone() {
                        Favorite::Network { uri, name, path }
                    } else {
                        Favorite::from_path(path)
                    };
                    if !favorites.contains(&favorite) {
                        favorites.push(favorite);
                    }
                }
                config_set!(favorites, favorites);
                return self.update_config();
            }
            Message::AppTheme(app_theme) => {
                config_set!(app_theme, app_theme);
                return self.update_config();
            }
            Message::AddToWorkspace(entity_opt) => {
                let paths: Vec<String> = self
                    .selected_paths(entity_opt)
                    .map(|path| path.to_string_lossy().into_owned())
                    .collect();
                if !paths.is_empty() {
                    if let Err(err) = crate::yuos_glue::workspace::offer(&paths) {
                        log::error!("failed to offer items to the Workspace center: {err}");
                    }
                }
            }
            Message::AiSummarize(entity_opt) => {
                let selected: Vec<PathBuf> = self.selected_paths(entity_opt).collect();
                let text = match selected.first() {
                    Some(path) => format!("Summarize \"{}\"", path.display()),
                    None => "Summarize this folder".to_string(),
                };
                return self.agent_send(text, selected);
            }
            Message::HomeDashboardLoaded(data) => {
                self.home_dashboard = Some(data);
            }
            Message::HomeDashboardRefresh => {
                if self.home_dashboard_active() {
                    return self.refresh_home_dashboard();
                }
            }
            Message::HomeDashboardShow(show) => {
                let entity = self.tab_model.active();
                if show {
                    self.home_dashboard_tabs.insert(entity);
                    if let Some(tab) = self.tab_model.data_mut::<Tab>(entity)
                        && let Some(items) = &mut tab.items_opt
                    {
                        for item in items {
                            item.selected = false;
                        }
                    }
                    return self.refresh_home_dashboard();
                } else {
                    self.home_dashboard_tabs.remove(&entity);
                }
            }
            Message::AskYu => {
                let tab_opt = self.tab_model.active_data::<Tab>();
                let selected = self.selected_paths(None).next();
                let cwd = tab_opt
                    .and_then(|t| t.location.path_opt().cloned())
                    .map(|p| p.to_string_lossy().into_owned());
                let sel_str = selected.map(|p| p.to_string_lossy().into_owned());
                if let Err(err) = crate::yuos_glue::ask_yu(cwd.as_deref(), sel_str.as_deref()) {
                    log::error!("failed to open Ask Yu OS overlay: {err}");
                }
            }
            Message::ToggleAiDrawer => {
                self.ai_drawer_open = !self.ai_drawer_open;
            }
            Message::SplitterStart(kind) => {
                self.active_splitter = Some(kind);
            }
            Message::SplitterRelease => {
                self.active_splitter = None;
            }
            Message::SplitterMove(cursor_x) => {
                let win_w = self.size.map(|s| s.width).unwrap_or(980.0).max(520.0);
                match self.active_splitter {
                    Some(SplitterKind::Sidebar) => {
                        let ai_w = if self.ai_drawer_open {
                            self.ai_drawer_width + 5.0
                        } else {
                            0.0
                        };
                        let max_sb = (win_w - ai_w - 280.0).clamp(148.0, 280.0);
                        self.sidebar_width = cursor_x.clamp(148.0, max_sb);
                    }
                    Some(SplitterKind::AiDrawer) => {
                        let sb_w = if self.core.nav_bar_active() {
                            self.sidebar_width + 5.0
                        } else {
                            0.0
                        };
                        let max_ai = (win_w - sb_w - 280.0).clamp(216.0, 480.0);
                        self.ai_drawer_width = (win_w - cursor_x).clamp(216.0, max_ai);
                    }
                    None => {}
                }
            }
            Message::SidebarToggleMenu => {
                if self.core.is_condensed() {
                    self.core.nav_bar_toggle_condensed();
                } else {
                    self.core.nav_bar_toggle();
                }
            }
            Message::SidebarToggleExpand(path) => {
                if !self.sidebar_expanded.remove(&path) {
                    self.sidebar_expanded.insert(path);
                }
            }
            Message::SidebarToggleRecents => {
                self.sidebar_recents_expanded = !self.sidebar_recents_expanded;
            }
            Message::SidebarToggleTags => {
                self.sidebar_tags_expanded = !self.sidebar_tags_expanded;
            }
            Message::SidebarTagMenu(tag_name, point_opt) => {
                if let Some(pt) = point_opt {
                    let toggle_off = self
                        .sidebar_tag_menu
                        .as_ref()
                        .is_some_and(|(cur, _)| cur == &tag_name);
                    self.sidebar_tag_menu = if toggle_off {
                        None
                    } else {
                        Some((tag_name, pt))
                    };
                } else {
                    self.sidebar_tag_menu = None;
                }
            }
            Message::SidebarPromptNewTag => {
                return Task::batch([
                    self.close_context_menus(),
                    self.push_dialog(
                        DialogPage::NewTag {
                            name: String::new(),
                            color: crate::yuos_glue::tags::TagColor::Blue,
                            apply_to: Vec::new(),
                        },
                        Some(self.dialog_text_input.clone()),
                    ),
                ]);
            }
            Message::SidebarPromptRenameTag(old_name) => {
                let current_color = crate::yuos_glue::tags::all_tags()
                    .into_iter()
                    .find(|t| t.name == old_name)
                    .map(|t| t.color)
                    .unwrap_or(crate::yuos_glue::tags::TagColor::Blue);
                return Task::batch([
                    self.close_context_menus(),
                    self.push_dialog(
                        DialogPage::RenameTag {
                            name: old_name.clone(),
                            old_name,
                            color: current_color,
                        },
                        Some(self.dialog_text_input.clone()),
                    ),
                    widget::text_input::select_all(self.dialog_text_input.clone()),
                ]);
            }
            Message::SidebarSetTagColor(tag_name, color) => {
                if let Err(err) = crate::yuos_glue::tags::set_tag_color(&tag_name, color) {
                    log::warn!("failed to set tag color: {err}");
                }
                return self.close_context_menus();
            }
            Message::SidebarDeleteTag(tag_name) => {
                if let Err(err) = crate::yuos_glue::tags::delete_tag(&tag_name) {
                    log::warn!("failed to delete tag: {err}");
                }
                let affected: Vec<Entity> = self
                    .tab_model
                    .iter()
                    .filter(|&entity| {
                        self.tab_model.data::<Tab>(entity).is_some_and(
                            |t| matches!(&t.location, Location::Tag(cur) if cur == &tag_name),
                        )
                    })
                    .collect();
                let mut tasks = vec![self.close_context_menus(), self.rescan_tag_tabs()];
                for entity in affected {
                    let home_loc = Location::Path(home_dir());
                    self.tab_model.text_set(entity, home_loc.title());
                    tasks.push(self.update_tab(entity, home_loc, None));
                }
                return Task::batch(tasks);
            }
            Message::DialogDeleteTag(tag_name) => {
                let mut tasks = Vec::new();
                if let Some((_page, t)) = self.dialog_pages.pop_front() {
                    tasks.push(t);
                }
                tasks.push(self.update(Message::SidebarDeleteTag(tag_name)));
                return Task::batch(tasks);
            }
            Message::WorkspacesRefresh => {
                return cosmic::Task::perform(
                    async { crate::yuos_glue::workspace::list_active().unwrap_or_default() },
                    |entries| cosmic::Action::App(Message::WorkspacesLoaded(entries)),
                );
            }
            Message::WorkspacesLoaded(entries) => {
                self.apply_workspaces_cache(entries);
            }
            Message::WindowDrag => {
                if let Some(window_id) = self.core.main_window_id() {
                    return window::drag(window_id);
                }
            }
            Message::WindowMinimize => {
                if let Some(window_id) = self.core.main_window_id() {
                    return window::minimize(window_id, true);
                }
            }
            Message::WindowToggleMaximize => {
                if let Some(window_id) = self.core.main_window_id() {
                    return window::toggle_maximize(window_id);
                }
            }
            Message::AiExplain(entity_opt) => {
                let selected: Vec<PathBuf> = self.selected_paths(entity_opt).collect();
                let text = match selected.first() {
                    Some(path) => format!("Explain \"{}\"", path.display()),
                    None => "Explain this folder".to_string(),
                };
                return self.agent_send(text, selected);
            }
            Message::AgentReply { run, outcome } => {
                if run != self.agent.run {
                    return Task::none();
                }
                let output = match outcome {
                    Ok(output) => output,
                    Err(err) => {
                        self.agent.busy = false;
                        self.agent.entries.push(AgentEntry::Note(err));
                        self.agent.save();
                        return Task::none();
                    }
                };
                if output.tool_calls.is_empty() {
                    self.agent.busy = false;
                    if output.text.trim().is_empty() {
                        self.agent.entries.push(AgentEntry::Note("No reply.".to_string()));
                    } else {
                        self.agent.entries.push(AgentEntry::Reply(
                            output.text.clone(),
                            markdown::parse(&output.text).collect(),
                        ));
                        self.agent
                            .history
                            .push((crate::yuos_glue::agent::Role::Assistant, output.text));
                    }
                    self.agent.save();
                    return Task::none();
                }
                if self.agent.turns.len() >= crate::yuos_glue::agent::MAX_ROUNDS {
                    self.agent.busy = false;
                    self.agent.entries.push(AgentEntry::Note(
                        "Stopped: the step limit was reached.".to_string(),
                    ));
                    self.agent.save();
                    return Task::none();
                }
                if !output.text.trim().is_empty() {
                    self.agent
                        .entries
                        .push(AgentEntry::Reply(
                            output.text.clone(),
                            markdown::parse(&output.text).collect(),
                        ));
                    self.agent.save();
                }
                let cwd = self.agent.cwd.clone();
                return cosmic::Task::future(async move {
                    let executed =
                        crate::yuos_glue::agent::run(output.tool_calls.clone(), cwd).await;
                    let steps = executed.iter().map(|e| (e.label.clone(), e.ok)).collect();
                    let turn = crate::yuos_glue::agent::turn(output, &executed);
                    cosmic::action::app(Message::AgentStepDone { run, turn, steps })
                });
            }
            Message::AgentStepDone { run, turn, steps } => {
                if run != self.agent.run {
                    return Task::none();
                }
                self.agent
                    .entries
                    .extend(steps.into_iter().map(|(label, ok)| AgentEntry::Step(label, ok)));
                self.agent.turns.push(turn);
                self.agent.save();
                return self.agent_step();
            }
            Message::AgentStop => {
                if self.agent.busy {
                    self.agent.run += 1;
                    self.agent.busy = false;
                    self.agent.entries.push(AgentEntry::Note("Stopped.".to_string()));
                    self.agent.save();
                }
            }
            Message::AiAssistInput(value) => {
                self.ai_assist_input = value;
            }
            Message::AiAssistSubmit => {
                let text = self.ai_assist_input.trim().to_string();
                if text.is_empty() || self.agent.busy {
                    return Task::none();
                }
                self.ai_assist_input.clear();
                let selected = self.selected_paths(None).collect();
                return self.agent_send(text, selected);
            }
            Message::AiAssistFindSimilar => {
                let selected: Vec<PathBuf> = self.selected_paths(None).collect();
                let text = match selected.first() {
                    Some(path) => format!("Find files related to \"{}\"", path.display()),
                    None => "Find files related to this folder".to_string(),
                };
                return self.agent_send(text, selected);
            }
            Message::AiAssistSearchResult(outcome) => {
                self.ai_assist_status = match outcome {
                    Ok(hits) => AiAssistStatus::Ready(hits),
                    Err(err) => AiAssistStatus::Error(err),
                };
            }
            Message::AiRewrite(entity_opt) => {
                let path = match self.selected_paths(entity_opt).next() {
                    Some(p) => p,
                    None => return Task::none(),
                };
                return self.push_dialog(
                    DialogPage::AiRewrite {
                        path,
                        instruction: String::new(),
                        stage: AiRewriteStage::Editing,
                    },
                    Some(self.dialog_text_input.clone()),
                );
            }
            Message::AiRewriteInput(value) => {
                if let Some(DialogPage::AiRewrite { path, stage, .. }) =
                    self.dialog_pages.front().cloned()
                {
                    self.dialog_pages.update_front(DialogPage::AiRewrite {
                        path,
                        instruction: value,
                        stage,
                    });
                }
            }
            Message::AiRewriteSubmit => {
                let (path, instruction) = match self.dialog_pages.front().cloned() {
                    Some(DialogPage::AiRewrite {
                        path,
                        instruction,
                        stage: AiRewriteStage::Editing,
                    }) => (path, instruction.trim().to_string()),
                    _ => return Task::none(),
                };
                if instruction.is_empty() {
                    return Task::none();
                }
                self.dialog_pages.update_front(DialogPage::AiRewrite {
                    path: path.clone(),
                    instruction: instruction.clone(),
                    stage: AiRewriteStage::Loading,
                });
                let work_path = path.clone();
                let work_instruction = instruction;
                return cosmic::Task::future(async move {
                    let outcome =
                        crate::yuos_glue::ai::rewrite(work_path.clone(), work_instruction).await;
                    cosmic::action::app(Message::AiRewriteResult {
                        path: work_path,
                        outcome,
                    })
                });
            }
            Message::AiRewriteResult { path, outcome } => {
                if let Some(DialogPage::AiRewrite {
                    path: cur_path,
                    instruction,
                    ..
                }) = self.dialog_pages.front().cloned()
                    && cur_path == path
                {
                    let stage = match outcome {
                        Ok(text) => AiRewriteStage::Ready(text),
                        Err(err) => AiRewriteStage::Error(err),
                    };
                    self.dialog_pages.update_front(DialogPage::AiRewrite {
                        path: cur_path,
                        instruction,
                        stage,
                    });
                }
            }
            Message::AiRewriteCopy => {
                if let Some(DialogPage::AiRewrite {
                    stage: AiRewriteStage::Ready(text),
                    ..
                }) = self.dialog_pages.front()
                {
                    return clipboard::write(text.clone());
                }
            }
            Message::AiFindSimilar(entity_opt) => {
                let path = match self.selected_paths(entity_opt).next() {
                    Some(p) => p,
                    None => return Task::none(),
                };
                self.context_page = ContextPage::AiAssist;
                self.set_show_context(true);
                self.ai_assist_input.clear();
                self.ai_assist_status = AiAssistStatus::Loading;
                return cosmic::Task::future(async move {
                    let outcome = crate::yuos_glue::ai::find_similar(path, 50).await;
                    cosmic::action::app(Message::AiAssistSearchResult(outcome))
                });
            }
            Message::Compress(entity_opt) => {
                let paths: Box<[_]> = self.selected_paths(entity_opt).collect();
                if let Some(current_path) = paths.first()
                    && let Some(destination) = current_path.parent().zip(current_path.file_stem())
                {
                    let to = destination.0.to_path_buf();
                    let name = destination.1.to_str().unwrap_or_default().to_string();
                    let archive_type = ArchiveType::default();
                    return self.push_dialog(
                        DialogPage::Compress {
                            paths,
                            to,
                            name,
                            archive_type,
                            password: None,
                        },
                        Some(self.dialog_text_input.clone()),
                    );
                }
            }
            Message::Config(config) => {
                if config != self.config {
                    log::info!("update config");
                    // Show details and military time are preserved for existing instances
                    let show_details = self.config.show_details;
                    let military_time = self.config.tab.military_time;
                    self.config = config;
                    self.config.show_details = show_details;
                    self.config.tab.military_time = military_time;
                    return self.update_config();
                }
            }
            Message::Copy(entity_opt) => {
                if let Some(entity) = entity_opt
                    && let Some(tab) = self.tab_model.data_mut::<Tab>(entity)
                {
                    tab.refresh_cut(&[]);
                }
                let paths = self.selected_paths(entity_opt);
                self.clipboard_cache = ClipboardCache::Files(ClipboardPaste {
                    paths: paths.map(|p| p.to_path_buf()).collect(),
                    kind: ClipboardKind::Copy,
                });
                let contents =
                    ClipboardCopy::new(ClipboardKind::Copy, self.selected_paths(entity_opt));
                return clipboard::write_data(contents);
            }
            Message::CopyPath(entity_opt) => {
                let paths = self.selected_paths(entity_opt);
                let path_strings: Vec<String> =
                    paths.into_iter().map(|p| p.display().to_string()).collect();
                let text = path_strings.join("\n");
                return clipboard::write(text);
            }
            Message::CopyTo(entity_opt) => {
                let selected_paths: Box<[_]> = self.selected_paths(entity_opt).collect();
                return self.copy_to(&selected_paths);
            }
            Message::CopyToResult(result) => {
                match result {
                    DialogResult::Cancel => {}
                    DialogResult::Open(selected_paths) => {
                        let mut file_paths = None;
                        if let Some(file_dialog) = &self.file_dialog_opt
                            && let Some(window) = self.windows.remove(&file_dialog.window_id())
                            && let WindowKind::FileDialog(paths) = window.kind
                        {
                            file_paths = paths;
                        }
                        if let Some(file_paths) = file_paths
                            && !selected_paths.is_empty()
                        {
                            self.file_dialog_opt = None;
                            return self.operation(Operation::Copy {
                                paths: file_paths.to_vec(),
                                to: selected_paths[0].clone(),
                            });
                        }
                    }
                }
                self.file_dialog_opt = None;
            }
            Message::Cut(entity_opt) => {
                self.set_cut(entity_opt);
                let paths = self.selected_paths(entity_opt);
                self.clipboard_cache = ClipboardCache::Files(ClipboardPaste {
                    paths: paths.map(|p| p.to_path_buf()).collect(),
                    kind: ClipboardKind::Cut { is_dnd: false },
                });
                let contents = ClipboardCopy::new(
                    ClipboardKind::Cut { is_dnd: false },
                    self.selected_paths(entity_opt),
                );

                return clipboard::write_data(contents);
            }
            Message::CloseToast(id) => {
                self.toasts.remove(id);
            }
            Message::YuOsSettings(arg) => {
                //TODO: use special settings URL scheme instead?
                let mut command = process::Command::new("yuos-settings");
                command.arg(arg);
                match spawn_detached(&mut command) {
                    Ok(()) => {}
                    Err(err) => {
                        log::warn!("failed to run yuos-settings {arg}: {err}");
                    }
                }
            }
            Message::SetWallpaper(entity_opt) => {
                let paths: Vec<_> = self.selected_paths(entity_opt).collect();
                if paths.len() != 1 {
                    log::warn!("setting wallpaper requires exactly one selected image");
                    return Task::none();
                }
                let path = paths.into_iter().next().expect("checked above");
                return Task::perform(
                    async move {
                        let output = tokio::process::Command::new("yuos-settings")
                            .arg("--set-wallpaper")
                            .arg(&path)
                            .stdin(process::Stdio::null())
                            .output()
                            .await
                            .map_err(|error| error.to_string())?;
                        if output.status.success() {
                            Ok(())
                        } else {
                            Err(format!(
                                "{}: {}",
                                output.status,
                                String::from_utf8_lossy(&output.stderr).trim(),
                            ))
                        }
                    },
                    |result| cosmic::Action::App(Message::WallpaperResult(result)),
                );
            }
            Message::WallpaperResult(result) => {
                let description = match result {
                    Ok(()) => fl!("wallpaper-applied"),
                    Err(error) => {
                        log::warn!("failed to set wallpaper: {error}");
                        fl!("wallpaper-failed", error = error)
                    }
                };
                return self
                    .toasts
                    .push(widget::toaster::Toast::new(description))
                    .map(cosmic::Action::App);
            }
            Message::Delete(entity_opt) => {
                let entity = entity_opt.unwrap_or_else(|| self.tab_model.active());
                if let Some(tab) = self.tab_model.data::<Tab>(entity) {
                    if tab.location.is_trash() {
                        if let Some(items) = tab.items_opt() {
                            let mut trash_items = Vec::new();
                            for item in items {
                                if item.selected {
                                    if let ItemMetadata::Trash { entry, .. } = &item.metadata {
                                        trash_items.push(entry.clone());
                                    } else {
                                        //TODO: error on trying to permanently delete non-trash file?
                                    }
                                }
                            }
                            if !trash_items.is_empty() {
                                return self.update(Message::DialogPush(
                                    DialogPage::DeleteTrash { items: trash_items },
                                    Some(DELETE_TRASH_BUTTON_ID.clone()),
                                ));
                            }
                        }
                    } else {
                        let paths: Box<[_]> = self.selected_paths(entity_opt).collect();
                        if !paths.is_empty() {
                            return self.delete(paths);
                        }
                    }
                }
            }
            Message::DesktopConfig(config) => {
                if config != self.config.desktop {
                    config_set!(desktop, config);
                    return self.update_desktop();
                }
            }
            Message::DesktopViewOptions => {
                let mut settings = window::Settings {
                    decorations: true,
                    min_size: Some(Size::new(360.0, 180.0)),
                    resizable: true,
                    size: Size::new(480.0, 444.0),
                    transparent: true,
                    blur: true,
                    ..Default::default()
                };

                #[cfg(target_os = "linux")]
                {
                    // Use the dialog ID to make it float
                    settings.platform_specific.application_id =
                        "com.yuos.FilesDialog".to_string();
                }

                let (id, command) = window::open(settings);
                self.windows
                    .insert(id, Window::new(WindowKind::DesktopViewOptions));
                return command.map(|_id| cosmic::action::none());
            }
            Message::DesktopDialogs(show) => {
                if matches!(self.mode, Mode::Desktop) {
                    if show {
                        //TODO: would it be better to make this a layer surface?
                        let mut settings = window::Settings {
                            decorations: false,
                            level: window::Level::AlwaysOnTop,
                            max_size: Some(Size::new(1280.0, 640.0)),
                            min_size: Some(Size::new(320.0, 180.0)),
                            position: window::Position::Centered,
                            resizable: false,
                            size: Size::new(640.0, 320.0),
                            transparent: true,
                            blur: true,
                            ..Default::default()
                        };

                        #[cfg(target_os = "linux")]
                        {
                            // Use the dialog ID to make it float
                            settings.platform_specific.application_id =
                                "com.yuos.FilesDialog".to_string();
                        }

                        let (id, command) = window::open(settings);
                        self.windows
                            .insert(id, Window::new(WindowKind::Dialogs(widget::Id::unique())));
                        return command.map(|_id| cosmic::Action::None);
                    }

                    let tasks = self
                        .windows
                        .iter()
                        .filter(|(_, window)| matches!(window.kind, WindowKind::Dialogs(_)))
                        .map(|(id, _)| window::close(*id));
                    return Task::batch(tasks);
                }
            }
            Message::DialogCancel => {
                if let Some((_page, task)) = self.dialog_pages.pop_front() {
                    return task;
                }
            }
            Message::DialogComplete => {
                if let Some((dialog_page, task)) = self.dialog_pages.pop_front() {
                    let mut tasks = vec![task];
                    match dialog_page {
                        DialogPage::AiSummary { .. } => {}
                        DialogPage::AiExplain { .. } => {}
                        DialogPage::AiRewrite { .. } => {}
                        DialogPage::Compress {
                            paths,
                            to,
                            name,
                            archive_type,
                            password,
                        } => {
                            let extension = archive_type.extension();
                            let name = format!("{name}{extension}");
                            let to = to.join(name);
                            tasks.push(self.operation(Operation::Compress {
                                paths: paths.into_vec(),
                                to,
                                archive_type,
                                password,
                            }));
                        }
                        DialogPage::EmptyTrash => {
                            tasks.push(self.operation(Operation::EmptyTrash));
                        }
                        DialogPage::FailedOperation(id) => {
                            log::warn!("TODO: retry operation {id}");
                        }
                        DialogPage::FailedOperations(_ids) => {
                            log::warn!("TODO: retry operations");
                        }
                        DialogPage::ExtractPassword { id, password } => {
                            let (operation, _, _err) = self.failed_operations.get(&id).unwrap();
                            let new_op = match &operation {
                                Operation::Extract { to, paths, .. } => Operation::Extract {
                                    to: to.clone(),
                                    paths: paths.clone(),
                                    password: Some(password),
                                },
                                _ => unreachable!(),
                            };
                            tasks.push(self.operation(new_op));
                        }
                        DialogPage::MountError {
                            mounter_key,
                            item,
                            error: _,
                        } => {
                            if let Some(mounter) = MOUNTERS.get(&mounter_key) {
                                tasks.push(mounter.mount(item).map(|()| cosmic::action::none()));
                            }
                        }
                        DialogPage::NetworkAuth {
                            mounter_key: _,
                            uri: _,
                            auth,
                            auth_tx,
                        } => {
                            tasks.push(Task::future(async move {
                                auth_tx.send(auth).await.unwrap();
                                cosmic::action::none()
                            }));
                        }
                        DialogPage::NetworkError {
                            mounter_key: _,
                            uri,
                            error: _,
                        } => {
                            //TODO: re-use mounter_key?
                            tasks.push(self.update(Message::NetworkDriveInput(uri)));
                            tasks.push(self.update(Message::NetworkDriveSubmit));
                        }
                        DialogPage::NewItem { parent, name, dir } => {
                            let path = parent.join(name);
                            tasks.push(self.operation(if dir {
                                Operation::NewFolder { path }
                            } else {
                                Operation::NewFile { path }
                            }));
                        }
                        DialogPage::NewTag {
                            name,
                            color,
                            apply_to,
                        } => {
                            if let Err(err) =
                                crate::yuos_glue::tags::create_tag(&name, color, &apply_to)
                            {
                                log::warn!("failed to create tag: {err}");
                            }
                            self.sidebar_tags_expanded = true;
                            tasks.push(self.rescan_tag_tabs());
                        }
                        DialogPage::RenameTag {
                            old_name,
                            name,
                            color,
                        } => {
                            match crate::yuos_glue::tags::rename_tag(&old_name, &name, color) {
                                Ok(final_name) => {
                                    let viewing: Vec<Entity> = self
                                        .tab_model
                                        .iter()
                                        .filter(|&entity| {
                                            self.tab_model.data::<Tab>(entity).is_some_and(|t| {
                                                matches!(&t.location, Location::Tag(cur) if cur == &old_name)
                                            })
                                        })
                                        .collect();
                                    for entity in viewing {
                                        let next_loc = Location::Tag(final_name.clone());
                                        self.tab_model.text_set(entity, next_loc.title());
                                        tasks.push(self.update_tab(entity, next_loc, None));
                                    }
                                    tasks.push(self.rescan_tag_tabs());
                                }
                                Err(err) => log::warn!("failed to rename tag: {err}"),
                            }
                        }
                        DialogPage::NewWorkspace { name, paths } => {
                            tasks.push(cosmic::Task::perform(
                                async move {
                                    crate::yuos_glue::workspace::create_and_share(&name, &paths)
                                },
                                |res| match res {
                                    Ok(entries) => {
                                        cosmic::Action::App(Message::WorkspacesLoaded(entries))
                                    }
                                    Err(err) => {
                                        log::warn!("failed to create Workspace: {err}");
                                        cosmic::Action::App(Message::WorkspacesRefresh)
                                    }
                                },
                            ));
                        }
                        DialogPage::RunContextAction { action, paths } => {
                            context_action::run(&self.config.context_actions, action, &paths);
                        }
                        DialogPage::OpenWith {
                            path,
                            mime,
                            selected,
                            ..
                        } => {
                            let available_apps = self.get_apps_for_mime(&mime);

                            if let Some((app, _)) = available_apps.get(selected) {
                                if let Some(mut command) =
                                    app.command(&[&path]).and_then(|v| v.into_iter().next())
                                {
                                    match spawn_detached(&mut command) {
                                        Ok(()) => {
                                            if self.config.show_recents {
                                                let _ = recently_used_xbel::update_recently_used(
                                                    &path,
                                                    Self::APP_ID.to_string(),
                                                    "yuos-files".to_string(),
                                                    None,
                                                );
                                            }
                                        }
                                        Err(err) => {
                                            log::warn!(
                                                "failed to open {} with {:?}: {}",
                                                path.display(),
                                                app.id,
                                                err
                                            );
                                        }
                                    }
                                } else {
                                    log::warn!(
                                        "failed to open {} with {:?}: failed to get command",
                                        path.display(),
                                        app.id
                                    );
                                }
                            }
                        }
                        DialogPage::PermanentlyDelete { paths } => {
                            tasks.push(self.operation(Operation::PermanentlyDelete { paths }));
                        }
                        DialogPage::UninstallApp { error: Some(_), .. } => {}
                        DialogPage::UninstallApp { path, name, error: None } => {
                            tasks.push(Task::future(async move {
                                let result = tokio::task::spawn_blocking(move || {
                                    let target = fs::read_link(&path).unwrap_or(path);
                                    let package = yuos_sdk::packages::owners(&[target])
                                        .into_values()
                                        .next()
                                        .ok_or_else(|| fl!("uninstall-app-unknown"))?;
                                    if yuos_sdk::packages::removable(&[package.clone()]).is_empty() {
                                        return Err(fl!("uninstall-app-protected"));
                                    }
                                    yuos_sdk::packages::remove(&[package])
                                })
                                .await
                                .unwrap_or_else(|error| Err(error.to_string()));
                                cosmic::action::app(Message::AppUninstalled(name, result))
                            }));
                        }
                        DialogPage::DeleteTrash { items } => {
                            tasks.push(self.operation(Operation::DeleteTrash { items }));
                        }
                        DialogPage::RenameItem {
                            from, parent, name, ..
                        } => {
                            let to = parent.join(name);
                            tasks.push(self.operation(Operation::Rename { from, to }));
                        }
                        DialogPage::Replace { .. } => {
                            log::warn!("replace dialog should be completed with replace result");
                        }
                        DialogPage::SetExecutableAndLaunch { path } => {
                            tasks.push(self.operation(Operation::SetExecutableAndLaunch { path }));
                        }
                        DialogPage::FavoritePathError { entity, .. } => {
                            if let Some(FavoriteIndex(favorite_i)) =
                                self.nav_model.data::<FavoriteIndex>(entity)
                            {
                                let mut favorites = self.config.favorites.clone();
                                favorites.remove(*favorite_i);
                                config_set!(favorites, favorites);
                                tasks.push(self.update_config());
                            }
                        }
                    }
                    return Task::batch(tasks);
                }
            }
            Message::DialogPush(dialog_page, focused_id) => {
                return self.push_dialog(dialog_page, focused_id);
            }
            Message::DialogUpdate(dialog_page) => {
                self.dialog_pages.update_front(dialog_page);
            }
            Message::DialogUpdateComplete(dialog_page) => {
                return Task::batch([
                    self.update(Message::DialogUpdate(dialog_page)),
                    self.update(Message::DialogComplete),
                ]);
            }
            Message::ExtractHere(entity_opt) => {
                let paths: Box<[_]> = self.selected_paths(entity_opt).collect();
                if let Some(destination) = paths
                    .first()
                    .and_then(|first| first.parent())
                    .map(Path::to_path_buf)
                {
                    return self.operation(Operation::Extract {
                        paths,
                        to: destination,
                        password: None,
                    });
                }
            }
            Message::ExtractTo(entity_opt) => {
                let selected_paths: Box<[_]> = self.selected_paths(entity_opt).collect();
                return self.extract_to(&selected_paths);
            }
            Message::ExtractToResult(result) => {
                match result {
                    DialogResult::Cancel => {}
                    DialogResult::Open(selected_paths) => {
                        let mut archive_paths = None;
                        if let Some(file_dialog) = &self.file_dialog_opt
                            && let Some(window) = self.windows.remove(&file_dialog.window_id())
                            && let WindowKind::FileDialog(paths) = window.kind
                        {
                            archive_paths = paths;
                        }
                        if let Some(archive_paths) = archive_paths
                            && !selected_paths.is_empty()
                        {
                            self.file_dialog_opt = None;
                            return self.operation(Operation::Extract {
                                paths: archive_paths,
                                to: selected_paths[0].clone(),
                                password: None,
                            });
                        }
                    }
                }
                self.file_dialog_opt = None;
            }
            Message::FileDialogMessage(dialog_message) => {
                if let Some(dialog) = &mut self.file_dialog_opt {
                    return dialog.update(dialog_message);
                }
            }
            Message::Key(window_id, modifiers, key, text) => {
                if self.sidebar_tag_menu.is_some()
                    && matches!(
                        key,
                        Key::Named(cosmic::iced::keyboard::key::Named::Escape)
                    )
                {
                    self.sidebar_tag_menu = None;
                    return Task::none();
                }
                #[cfg(all(feature = "wayland", feature = "desktop-applet"))]
                let in_surface_ids = self.surface_ids.values().any(|id| *id == window_id);
                #[cfg(not(all(feature = "wayland", feature = "desktop-applet")))]
                let in_surface_ids = false;
                if self.core.main_window_id() == Some(window_id) || in_surface_ids {
                    let entity = self.tab_model.active();
                    for (key_bind, action) in &self.key_binds {
                        if key_bind.matches(modifiers, &key) {
                            return self.update(action.message(Some(entity)));
                        }
                    }

                    // Uncaptured keys with only shift modifiers go to the search or location box
                    if matches!(self.mode, Mode::App)
                        && !modifiers.logo()
                        && !modifiers.control()
                        && !modifiers.alt()
                        && matches!(key, Key::Character(_))
                        && let Some(text) = text
                    {
                        match self.config.type_to_search {
                            TypeToSearch::Recursive => {
                                let mut term = self.search_get().unwrap_or_default().to_string();
                                term.push_str(&text);
                                return self.search_set_active(Some(term));
                            }
                            TypeToSearch::EnterPath => {
                                if let Some(tab) = self.tab_model.data_mut::<Tab>(entity) {
                                    let location = tab
                                        .edit_location
                                        .as_ref()
                                        .map_or_else(|| &tab.location, |x| &x.location);
                                    // Try to add text to end of location
                                    if let Location::Network(uri, ..) = location {
                                        let mut uri_string = uri.clone();
                                        uri_string.push_str(&text);
                                        tab.edit_location =
                                            Some(location.with_uri(uri_string).into());
                                    } else if let Some(path) = location.path_opt() {
                                        let mut path_string = path.to_string_lossy().into_owned();
                                        path_string.push_str(&text);
                                        tab.edit_location =
                                            Some(location.with_path(path_string.into()).into());
                                    }
                                }
                            }
                            TypeToSearch::SelectByPrefix => {
                                // Reset buffer if timeout elapsed
                                if let Some(last_key) = self.type_select_last_key
                                    && last_key.elapsed() >= tab::TYPE_SELECT_TIMEOUT
                                {
                                    self.type_select_prefix.clear();
                                }

                                // Accumulate character and select
                                self.type_select_prefix.push_str(&text.to_lowercase());
                                self.type_select_last_key = Some(Instant::now());

                                if let Some(tab) = self.tab_model.data_mut::<Tab>(entity) {
                                    tab.select_by_prefix(&self.type_select_prefix);
                                    if let Some(offset) = tab.select_focus_scroll() {
                                        return scrollable::scroll_to(
                                            tab.scrollable_id.clone(),
                                            AbsoluteOffset {
                                                x: Some(offset.x),
                                                y: Some(offset.y),
                                            },
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Message::MaybeExit => {
                if self.core.main_window_id().is_none() && self.pending_operations.is_empty() {
                    // Exit if window is closed and there are no pending operations
                    process::exit(0);
                }
            }
            Message::LaunchUrl(url) => match open::that_detached(&url) {
                Ok(()) => {}
                Err(err) => {
                    log::warn!("failed to open {url:?}: {err}");
                }
            },
            Message::ModifiersChanged(window_id, modifiers) => {
                #[cfg(all(feature = "wayland", feature = "desktop-applet"))]
                let in_surface_ids = self.surface_ids.values().any(|id| *id == window_id);
                #[cfg(not(all(feature = "wayland", feature = "desktop-applet")))]
                let in_surface_ids = false;
                if self.core.main_window_id() == Some(window_id) || in_surface_ids {
                    self.modifiers = modifiers;
                }
                if let Some(window) = self.windows.get_mut(&window_id) {
                    window.modifiers = modifiers;
                }
            }
            Message::MounterActivate(mounter_key, item) => {
                if item.is_mounted() {
                    let uri = item.uri();
                    let name = item.name();
                    let location = if let Some(path) = item.path() {
                        Some(if item.is_remote() {
                            Location::Network(uri, name, Some(path))
                        } else {
                            Location::Path(path)
                        })
                    } else if !uri.is_empty() {
                        Some(Location::Network(uri, name, None))
                    } else {
                        None
                    };
                    if let Some(location) = location {
                        return self.update(Message::TabMessage(
                            None,
                            tab::Message::Location(location),
                        ));
                    }
                } else if let Some(mounter) = MOUNTERS.get(&mounter_key) {
                    return mounter
                        .mount(item)
                        .map(|()| cosmic::action::none());
                }
            }
            Message::MounterUnmount(mounter_key, item) => {
                if let Some(mounter) = MOUNTERS.get(&mounter_key) {
                    return mounter
                        .unmount(item)
                        .map(|()| cosmic::action::none());
                }
            }
            Message::MounterItems(mounter_key, mounter_items) => {
                // Check for unmounted folders
                let mut unmounted = Vec::new();
                if let Some(old_items) = self.mounter_items.get(&mounter_key) {
                    for old_item in old_items {
                        if let Some(old_path) = old_item.path()
                            && old_item.is_mounted()
                        {
                            let mut still_mounted = false;
                            for item in &mounter_items {
                                if let Some(path) = item.path()
                                    && path == old_path
                                    && item.is_mounted()
                                {
                                    still_mounted = true;
                                    break;
                                }
                            }
                            if !still_mounted {
                                unmounted.push(old_path);
                            }
                        }
                    }
                }

                // Go back to home in any tabs that were unmounted
                let mut commands = Vec::new();
                {
                    let home_location = Location::Path(home_dir());
                    let entities: Box<[_]> = self.tab_model.iter().collect();
                    for entity in entities {
                        let title_opt = self.tab_model.data_mut::<Tab>(entity).and_then(|tab| {
                            unmounted
                                .iter()
                                .any(|unmounted| {
                                    tab.location
                                        .path_opt()
                                        .is_some_and(|location| location.starts_with(unmounted))
                                })
                                .then(|| {
                                    tab.change_location(&home_location, None);
                                    tab.title()
                                })
                        });
                        if let Some(title) = title_opt {
                            self.tab_model.text_set(entity, title);
                            commands.push(self.update_tab(entity, home_location.clone(), None));
                        }
                    }
                    if !commands.is_empty() {
                        commands.push(self.update_title());
                        commands.push(self.update_watcher());
                    }
                }

                // Insert new items
                self.mounter_items.insert(mounter_key, mounter_items);

                // Update nav bar
                //TODO: this could change favorites IDs while they are in use
                self.update_nav_model();

                // Update desktop tabs
                commands.push(self.update_desktop());

                return Task::batch(commands);
            }
            Message::MountResult(mounter_key, item, res) => match res {
                Ok(true) => {
                    log::info!("connected to {item:?}");
                    // Automatically navigate to the mounted location
                    let uri = item.uri();
                    let location = match item.path() {
                        Some(path) if item.is_remote() => {
                            Some(Location::Network(uri, item.name(), Some(path)))
                        }
                        Some(path) => Some(Location::Path(path)),
                        None if !uri.is_empty() => Some(Location::Network(uri, item.name(), None)),
                        None => None,
                    };
                    if let Some(location) = location {
                        let message = Message::TabMessage(None, tab::Message::Location(location));
                        return self.update(message);
                    }
                }
                Ok(false) => {
                    log::info!("cancelled connection to {item:?}");
                }
                Err(error) => {
                    log::warn!("failed to connect to {item:?}: {error}");
                    return self.push_dialog(
                        DialogPage::MountError {
                            mounter_key,
                            item,
                            error,
                        },
                        Some(MOUNT_ERROR_TRY_AGAIN_BUTTON_ID.clone()),
                    );
                }
            },
            Message::Mouse(window_id, _button) => {
                // Close context menu when clicking outside.
                if self.core.main_window_id() == Some(window_id) {
                    return self.close_context_menus();
                }
            }
            Message::MoveTo(entity_opt) => {
                let selected_paths: Box<[_]> = self.selected_paths(entity_opt).collect();
                return self.move_to(&selected_paths);
            }
            Message::MoveToResult(result) => {
                match result {
                    DialogResult::Cancel => {}
                    DialogResult::Open(selected_paths) => {
                        let mut file_paths = None;
                        if let Some(file_dialog) = &self.file_dialog_opt
                            && let Some(window) = self.windows.remove(&file_dialog.window_id())
                            && let WindowKind::FileDialog(paths) = window.kind
                        {
                            file_paths = paths;
                        }
                        if let Some(file_paths) = file_paths
                            && !selected_paths.is_empty()
                        {
                            self.file_dialog_opt = None;
                            return self.operation(Operation::Move {
                                paths: file_paths.to_vec(),
                                to: selected_paths[0].clone(),
                                cross_device_copy: false,
                            });
                        }
                    }
                }
                self.file_dialog_opt = None;
            }
            Message::NetworkAuth(mounter_key, uri, auth, auth_tx) => {
                return self.push_dialog(
                    DialogPage::NetworkAuth {
                        mounter_key,
                        uri,
                        auth,
                        auth_tx,
                    },
                    Some(self.dialog_text_input.clone()),
                );
            }
            Message::NetworkDriveInput(input) => {
                self.network_drive_input = input;
            }
            Message::NetworkDriveSubmit => {
                //TODO: know which mounter to use for network drives
                if let Some((mounter_key, mounter)) = MOUNTERS.iter().next() {
                    self.network_drive_connecting =
                        Some((*mounter_key, self.network_drive_input.clone()));
                    return mounter
                        .network_drive(self.network_drive_input.clone())
                        .map(|()| cosmic::action::none());
                }
                log::warn!(
                    "no mounter found for connecting to {:?}",
                    self.network_drive_input
                );
            }
            Message::NetworkResult(mounter_key, uri, res) => {
                if self
                    .network_drive_connecting
                    .as_ref()
                    .is_some_and(|(m, u)| *m == mounter_key && *u == uri)
                {
                    self.network_drive_connecting = None;
                }
                match res {
                    Ok(true) => {
                        log::info!("connected to {uri:?}");
                        if matches!(self.context_page, ContextPage::NetworkDrive) {
                            self.set_show_context(false);
                        }
                    }
                    Ok(false) => {
                        log::info!("cancelled connection to {uri:?}");
                    }
                    Err(error) => {
                        log::warn!("failed to connect to {uri:?}: {error}");
                        return self.dialog_pages.push_back(DialogPage::NetworkError {
                            mounter_key,
                            uri,
                            error,
                        });
                    }
                }
            }
            Message::NewItem(entity_opt, dir) => {
                let entity = entity_opt.unwrap_or_else(|| self.tab_model.active());
                if let Some(tab) = self.tab_model.data_mut::<Tab>(entity)
                    && let Some(path) = tab.location.path_opt()
                {
                    return Task::batch([
                        self.dialog_pages.push_back(DialogPage::NewItem {
                            parent: path.clone(),
                            name: String::new(),
                            dir,
                        }),
                        widget::text_input::focus(self.dialog_text_input.clone()),
                    ]);
                }
            }
            #[cfg(feature = "notify")]
            Message::Notification(notification) => {
                self.notification_opt = Some(notification);
            }
            Message::NotifyEvents(events) => {
                log::debug!("{events:?}");

                let refresh_dashboard = self.home_dashboard_active()
                    || crate::gui_user_path(dirs::home_dir()).is_some_and(|home| {
                        events
                            .iter()
                            .flat_map(|event| &event.paths)
                            .any(|path| path.starts_with(&home))
                    });
                let mut needs_reload = Vec::new();
                let entities: Box<[_]> = self.tab_model.iter().collect();
                for entity in entities {
                    if let Some(tab) = self.tab_model.data_mut::<Tab>(entity)
                        && let Some(path) = tab.location.path_opt()
                    {
                        let mut contains_change = false;
                        for event in &events {
                            for event_path in &event.paths {
                                if event_path.starts_with(path) {
                                    if let notify::EventKind::Modify(
                                        notify::event::ModifyKind::Metadata(_)
                                        | notify::event::ModifyKind::Data(_),
                                    ) = event.kind
                                    {
                                        // If metadata or data changed, find the matching item and reload it
                                        //TODO: this could be further optimized by looking at what exactly changed
                                        if let Some(items) = &mut tab.items_opt {
                                            for item in items.iter_mut() {
                                                if item.path_opt() == Some(event_path) {
                                                    //TODO: reload more, like mime types?
                                                    match fs::metadata(event_path) {
                                                        Ok(new_metadata) => {
                                                            if let ItemMetadata::Path {
                                                                metadata,
                                                                ..
                                                            } = &mut item.metadata
                                                            {
                                                                *metadata = new_metadata;
                                                            }
                                                        }

                                                        Err(err) => {
                                                            log::warn!(
                                                                "failed to reload metadata for {}: {}",
                                                                path.display(),
                                                                err
                                                            );
                                                        }
                                                    }
                                                    //TODO item.thumbnail_opt =
                                                }
                                            }
                                        }
                                    } else {
                                        // Any other events reload the whole tab
                                        contains_change = true;
                                        break;
                                    }
                                }
                            }
                        }
                        if contains_change {
                            needs_reload.push((entity, tab.location.clone()));
                        }
                    }
                }

                let mut commands: Vec<_> = needs_reload
                    .into_iter()
                    .map(|(entity, location)| self.update_tab(entity, location, None))
                    .collect();
                if refresh_dashboard {
                    commands.push(self.refresh_home_dashboard());
                }
                return Task::batch(commands);
            }
            Message::NotifyWatcher(mut watcher_wrapper) => match watcher_wrapper.watcher_opt.take()
            {
                Some(watcher) => {
                    self.watcher_opt = Some((watcher, FxHashSet::default()));
                    return self.update_watcher();
                }
                None => {
                    log::warn!("message did not contain notify watcher");
                }
            },
            Message::OpenTerminal(entity_opt) => {
                let entity = entity_opt.unwrap_or_else(|| self.tab_model.active());
                let mut paths: Box<[_]> = self.selected_paths(Some(entity)).collect();
                if paths.is_empty()
                    && let Some(path) = self
                        .tab_model
                        .data::<Tab>(entity)
                        .and_then(|tab| tab.location.path_opt())
                {
                    paths = Box::from([path.clone()]);
                }
                if let Some(terminal) = self.mime_app_cache.terminal() {
                    for path in paths {
                        if let Some(mut command) = terminal
                            .command::<&str>(&[])
                            .and_then(|v| v.into_iter().next())
                        {
                            command.current_dir(&path);
                            if let Err(err) = spawn_detached(&mut command) {
                                log::warn!(
                                    "failed to open {} with terminal {:?}: {}",
                                    path.display(),
                                    terminal.id,
                                    err
                                );
                            }
                        } else {
                            log::warn!("failed to get command for {:?}", terminal.id);
                        }
                    }
                }
            }
            Message::OpenInNewTab(entity_opt) => {
                let selected_paths: Box<[_]> = self
                    .selected_paths(entity_opt)
                    .filter(|p| p.is_dir())
                    .collect();
                return Task::batch(
                    selected_paths
                        .into_iter()
                        .map(|path| self.open_tab(Location::Path(path), false, None)),
                );
            }
            Message::OpenInNewWindow(entity_opt) => match env::current_exe() {
                Ok(exe) => self
                    .selected_paths(entity_opt)
                    .filter(|p| p.is_dir())
                    .for_each(|path| match process::Command::new(&exe).arg(path).spawn() {
                        Ok(_child) => {}
                        Err(err) => {
                            log::error!("failed to execute {}: {}", exe.display(), err);
                        }
                    }),
                Err(err) => {
                    log::error!("failed to get current executable path: {err}");
                }
            },
            Message::OpenItemLocation(entity_opt) => {
                let selected_paths: Box<[_]> = self.selected_paths(entity_opt).collect();
                return Task::batch(selected_paths.into_iter().filter_map(|path| {
                    path.parent()
                        .map(Path::to_path_buf)
                        .map(|parent| self.open_tab(Location::Path(parent), true, Some(vec![path])))
                }));
            }
            Message::OpenWithBrowse => match self.dialog_pages.pop_front() {
                Some((
                    DialogPage::OpenWith {
                        mime,
                        store_opt: Some(app),
                        ..
                    },
                    task,
                )) => {
                    let url = format!("mime:///{mime}");
                    // TODO: Support multiple URLs
                    if let Some(mut command) =
                        app.command(&[&url]).and_then(|v| v.into_iter().next())
                    {
                        if let Err(err) = spawn_detached(&mut command) {
                            log::warn!("failed to open {:?} with {:?}: {}", url, app.id, err);
                        }
                    } else {
                        log::warn!(
                            "failed to open {:?} with {:?}: failed to get command",
                            url,
                            app.id
                        );
                    }
                    return task;
                }
                Some((dialog_page, task)) => {
                    log::warn!("tried to open with browse from the wrong dialog");
                    return Task::batch([task, self.dialog_pages.push_front(dialog_page)]);
                }
                None => {}
            },
            Message::OpenWithDialog(entity_opt) => {
                let entity = entity_opt.unwrap_or_else(|| self.tab_model.active());
                if let Some(tab) = self.tab_model.data::<Tab>(entity)
                    && let Some(items) = tab.items_opt()
                {
                    for item in items {
                        if !item.selected {
                            continue;
                        }
                        let Some(path) = item.path_opt() else {
                            continue;
                        };
                        return self.push_dialog(
                            DialogPage::OpenWith {
                                path: path.clone(),
                                mime: item.mime.clone(),
                                selected: 0,
                                store_opt: "x-scheme-handler/mime"
                                    .parse::<mime_guess::Mime>()
                                    .ok()
                                    .and_then(|mime| {
                                        self.mime_app_cache.get(&mime).first().cloned()
                                    }),
                            },
                            Some(CONFIRM_OPEN_WITH_BUTTON_ID.clone()),
                        );
                    }
                }
            }
            Message::OpenWithSelection(index) => {
                if let Some(DialogPage::OpenWith { selected, .. }) = self.dialog_pages.front_mut() {
                    *selected = index;
                }
            }
            Message::Paste(entity_opt) => {
                let entity = entity_opt.unwrap_or_else(|| self.tab_model.active());
                if let Some(tab) = self.tab_model.data_mut::<Tab>(entity)
                    && let Some(path) = tab.location.path_opt()
                {
                    let to = path.clone();

                    // Use cached clipboard data if available (needed for Wayland popups)
                    match &self.clipboard_cache {
                        ClipboardCache::Files(contents) => {
                            if contents.paths.is_empty() {
                                return iced::Task::future(tokio::time::sleep(
                                    std::time::Duration::from_millis(300),
                                ))
                                .discard()
                                .chain(
                                    clipboard::read_data::<ClipboardPaste>().map(
                                        move |contents_opt| match contents_opt {
                                            Some(contents) => cosmic::action::app(
                                                Message::PasteContents(to.clone(), contents),
                                            ),
                                            None => {
                                                cosmic::action::app(Message::PasteImage(to.clone()))
                                            }
                                        },
                                    ),
                                );
                            }
                            return self
                                .update(Message::PasteContents(to.clone(), contents.clone()));
                        }
                        ClipboardCache::Image(contents) => {
                            return self
                                .update(Message::PasteImageContents(to.clone(), contents.clone()));
                        }
                        ClipboardCache::Video(contents) => {
                            return self
                                .update(Message::PasteVideoContents(to.clone(), contents.clone()));
                        }
                        ClipboardCache::Text(contents) => {
                            return self
                                .update(Message::PasteTextContents(to.clone(), contents.clone()));
                        }
                        ClipboardCache::Empty => {
                            // Cache is empty, try reading from clipboard directly
                            // (works when triggered from main window, e.g., Ctrl+V)
                            return clipboard::read_data::<ClipboardPaste>().map(
                                move |contents_opt| match contents_opt {
                                    Some(contents) => cosmic::action::app(Message::PasteContents(
                                        to.clone(),
                                        contents,
                                    )),
                                    None => cosmic::action::app(Message::PasteImage(to.clone())),
                                },
                            );
                        }
                    }
                }
            }
            Message::PasteContents(to, mut contents) => {
                contents.paths.retain(|p| *p != to);
                if !contents.paths.is_empty() {
                    return match contents.kind {
                        ClipboardKind::Copy => self.operation(Operation::Copy {
                            paths: contents.paths,
                            to,
                        }),
                        ClipboardKind::Cut { is_dnd } => self.operation(Operation::Move {
                            paths: contents.paths,
                            to,
                            cross_device_copy: is_dnd,
                        }),
                    };
                }
            }
            Message::PasteImage(to) => {
                return clipboard::read_data::<ClipboardPasteImage>().map(move |contents_opt| {
                    match contents_opt {
                        Some(contents) => {
                            cosmic::action::app(Message::PasteImageContents(to.clone(), contents))
                        }
                        // No image data in clipboard, try video data
                        None => cosmic::action::app(Message::PasteVideo(to.clone())),
                    }
                });
            }
            Message::PasteImageContents(to, contents) => {
                let Some(extension) = contents.extension() else {
                    log::warn!(
                        "Ignoring paste: unknown image MIME type {:?}",
                        contents.mime_type
                    );
                    return Task::none();
                };

                // Generate unique filename for the pasted image
                let base_name = format!("{}.{}", fl!("pasted-image"), extension);
                let base_path = to.join(&base_name);
                let final_path = copy_unique_path(&base_path, &to);

                // Write image data to file
                match crate::yuos_glue::write_bytes(&final_path, &contents.data) {
                    Ok(_) => {
                        log::info!("Pasted image saved to {:?}", final_path);
                    }
                    Err(err) => {
                        log::error!("Failed to save pasted image: {}", err);
                    }
                }
            }
            Message::PasteVideo(to) => {
                return clipboard::read_data::<ClipboardPasteVideo>().map(move |contents_opt| {
                    match contents_opt {
                        Some(contents) => {
                            cosmic::action::app(Message::PasteVideoContents(to.clone(), contents))
                        }
                        // No video data in clipboard, try text data
                        None => cosmic::action::app(Message::PasteText(to.clone())),
                    }
                });
            }
            Message::PasteVideoContents(to, contents) => {
                let Some(extension) = contents.extension() else {
                    log::warn!(
                        "Ignoring paste: unknown video MIME type {:?}",
                        contents.mime_type
                    );
                    return Task::none();
                };

                // Generate unique filename for the pasted video
                let base_name = format!("{}.{}", fl!("pasted-video"), extension);
                let base_path = to.join(&base_name);
                let final_path = copy_unique_path(&base_path, &to);

                // Write video data to file
                match crate::yuos_glue::write_bytes(&final_path, &contents.data) {
                    Ok(_) => {
                        log::info!("Pasted video saved to {:?}", final_path);
                    }
                    Err(err) => {
                        log::error!("Failed to save pasted video: {}", err);
                    }
                }
            }
            Message::PasteText(to) => {
                return clipboard::read_data::<ClipboardPasteText>().map(move |contents_opt| {
                    match contents_opt {
                        Some(contents) => {
                            cosmic::action::app(Message::PasteTextContents(to.clone(), contents))
                        }
                        None => cosmic::action::none(),
                    }
                });
            }
            Message::PasteTextContents(to, contents) => {
                // Dictation pastes into whatever has focus; text on the desktop stays in the clipboard only.
                if matches!(self.mode, Mode::Desktop) {
                    return Task::none();
                }
                // Generate unique filename for the pasted text
                let base_name = format!("{}.txt", fl!("pasted-text"));
                let base_path = to.join(&base_name);
                let final_path = copy_unique_path(&base_path, &to);

                // Write text data to file
                match crate::yuos_glue::write_bytes(&final_path, contents.data.as_bytes()) {
                    Ok(_) => {
                        log::info!("Pasted text saved to {:?}", final_path);
                    }
                    Err(err) => {
                        log::error!("Failed to save pasted text: {}", err);
                    }
                }
            }
            Message::CheckClipboard => {
                // Check if clipboard has any paste-able content and cache it
                return clipboard::read_data::<ClipboardPaste>().map(|contents_opt| {
                    match contents_opt {
                        Some(contents) if contents.paths.is_empty() => cosmic::action::app(
                            Message::RetryCheckClipboard(ClipboardCache::Files(contents)),
                        ),
                        Some(contents) => cosmic::action::app(Message::ClipboardCached(
                            ClipboardCache::Files(contents),
                        )),
                        _ => cosmic::action::app(Message::CheckClipboardImage),
                    }
                });
            }
            Message::CheckClipboardImage => {
                return clipboard::read_data::<ClipboardPasteImage>().map(|contents_opt| {
                    match contents_opt {
                        Some(contents) => cosmic::action::app(Message::ClipboardCached(
                            ClipboardCache::Image(contents),
                        )),
                        None => cosmic::action::app(Message::CheckClipboardVideo),
                    }
                });
            }
            Message::CheckClipboardVideo => {
                return clipboard::read_data::<ClipboardPasteVideo>().map(|contents_opt| {
                    match contents_opt {
                        Some(contents) => cosmic::action::app(Message::ClipboardCached(
                            ClipboardCache::Video(contents),
                        )),
                        None => cosmic::action::app(Message::CheckClipboardText),
                    }
                });
            }
            Message::CheckClipboardText => {
                return clipboard::read_data::<ClipboardPasteText>().map(|contents_opt| {
                    cosmic::action::app(Message::ClipboardCached(match contents_opt {
                        Some(contents) => ClipboardCache::Text(contents),
                        None => ClipboardCache::Empty,
                    }))
                });
            }
            Message::RetryCheckClipboard(cache) => {
                let mut cmds = Vec::new();
                cmds.push(self.update(Message::ClipboardCached(cache)));

                cmds.push(
                    iced::Task::future(tokio::time::sleep(Duration::from_millis(300)))
                        .discard()
                        .chain(
                            clipboard::read_data::<ClipboardPaste>().map(|contents_opt| {
                                match contents_opt {
                                    Some(contents) if !contents.paths.is_empty() => {
                                        cosmic::action::app(Message::ClipboardCached(
                                            ClipboardCache::Files(contents),
                                        ))
                                    }
                                    _ => cosmic::action::app(Message::CheckClipboardImage),
                                }
                            }),
                        ),
                );
                return Task::batch(cmds);
            }
            Message::ClipboardCached(cache) => {
                self.clipboard_cache = cache;
            }
            Message::PendingCancel(id) => {
                if let Some((_, controller)) = self.pending_operations.get(&id) {
                    controller.cancel();
                    self.progress_operations.remove(&id);
                }
            }
            Message::PendingCancelAll => {
                for (id, (_, controller)) in &self.pending_operations {
                    controller.cancel();
                    self.progress_operations.remove(id);
                }
            }
            Message::PendingComplete(id, op_sel) => {
                return self.handle_completed_operations(vec![(id, op_sel)]);
            }
            Message::PendingDismiss => {
                self.progress_operations.clear();
            }
            Message::PendingError(id, err) => {
                return self.handle_operation_errors(vec![(id, err)]);
            }
            Message::PendingResults(completed, errors) => {
                return Task::batch(vec![
                    self.handle_completed_operations(completed),
                    self.handle_operation_errors(errors),
                ]);
            }
            Message::PendingPause(id, pause) => {
                if let Some((_, controller)) = self.pending_operations.get(&id) {
                    if pause {
                        controller.pause();
                    } else {
                        controller.unpause();
                    }
                }
            }
            Message::PendingPauseAll(pause) => {
                for (_, controller) in self.pending_operations.values() {
                    if pause {
                        controller.pause();
                    } else {
                        controller.unpause();
                    }
                }
            }
            Message::AppUninstalled(name, Err(error)) => {
                return self.update(Message::DialogPush(
                    DialogPage::UninstallApp { path: PathBuf::new(), name, error: Some(error) },
                    None,
                ));
            }
            Message::AppUninstalled(_, Ok(())) => {
                if let Err(error) = crate::applications::prepare_directory() {
                    log::warn!("failed to refresh Applications folder: {error}");
                }
                let location = self.applications_dir.clone().map(Location::Path);
                let tabs: Vec<_> = self.tab_model.iter()
                    .filter(|&entity| {
                        self.tab_model.data::<Tab>(entity).map(|tab| Some(&tab.location)) == Some(location.as_ref())
                    })
                    .collect();
                return Task::batch(tabs.into_iter().filter_map(|entity| {
                    Some(self.rescan_tab(entity, location.clone()?, None))
                }).collect::<Vec<_>>());
            }
            Message::PermanentlyDelete(entity_opt) => {
                let paths: Box<[_]> = self.selected_paths(entity_opt).collect();
                if !paths.is_empty() {
                    return self.push_dialog(
                        DialogPage::PermanentlyDelete { paths },
                        Some(PERMANENT_DELETE_BUTTON_ID.clone()),
                    );
                }
            }
            Message::Preview(entity_opt) => {
                match self.mode {
                    Mode::App => {
                        return self.update(Message::TabMessage(
                            entity_opt,
                            tab::Message::GalleryToggle,
                        ));
                    }
                    Mode::Desktop => {
                        let preview_kind = {
                            let mut selected_paths = self.selected_paths(entity_opt);
                            match (selected_paths.next(), selected_paths.next()) {
                                (Some(_), Some(_)) => Some(PreviewKind::Selected),
                                (Some(path), None) => {
                                    Some(PreviewKind::Location(Location::Path(path)))
                                }
                                _ => None,
                            }
                        };

                        if let Some(preview_kind) = preview_kind {
                            let mut settings = window::Settings {
                                decorations: true,
                                min_size: Some(Size::new(360.0, 180.0)),
                                resizable: true,
                                size: Size::new(480.0, 600.0),
                                transparent: true,
                                blur: true,
                                ..Default::default()
                            };

                            #[cfg(target_os = "linux")]
                            {
                                // Use the dialog ID to make it float
                                settings.platform_specific.application_id =
                                    "com.yuos.FilesDialog".to_string();
                            }

                            let (id, command) = window::open(settings);
                            self.windows.insert(
                                id,
                                Window::new(WindowKind::Preview(entity_opt, preview_kind)),
                            );
                            return Task::batch([
                                self.update_desktop(), // Force re-calculating of directory sizes
                                command.map(|_id| cosmic::action::none()),
                            ]);
                        }
                    }
                }
            }
            Message::RemoveFromRecents(entity_opt) => {
                let paths: Box<[_]> = self.selected_paths(entity_opt).collect();
                return self.operation(Operation::RemoveFromRecents { paths });
            }
            Message::RescanRecents => {
                return self.rescan_recents();
            }
            Message::RescanTrash => {
                // Update trash icon if empty/full
                let maybe_entity = self.nav_model.iter().find(|&entity| {
                    self.nav_model
                        .data::<Location>(entity)
                        .is_some_and(|loc| matches!(loc, Location::Trash))
                });
                if let Some(entity) = maybe_entity {
                    self.nav_model
                        .icon_set(entity, icon::icon(Trash::icon_symbolic(16)));
                }

                return Task::batch([self.rescan_trash(), self.update_desktop()]);
            }
            Message::Rename(entity_opt) => {
                let entity = entity_opt.unwrap_or_else(|| self.tab_model.active());
                if let Some(tab) = self.tab_model.data_mut::<Tab>(entity)
                    && let Some(items) = tab.items_opt()
                {
                    let selected: Box<[_]> = items
                        .iter()
                        .filter_map(|item| {
                            if item.selected {
                                item.path_opt().cloned()
                            } else {
                                None
                            }
                        })
                        .collect();
                    if !selected.is_empty() {
                        //TODO: batch rename
                        let mut last_name = String::new();
                        let tasks: Vec<_> = selected
                            .into_iter()
                            .filter_map(|path| {
                                let parent = path.parent()?.to_path_buf();
                                let name = path.file_name()?.to_str()?.to_string();
                                let dir = path.is_dir();
                                last_name = name.clone();
                                Some(self.dialog_pages.push_back(DialogPage::RenameItem {
                                    from: path,
                                    parent,
                                    name,
                                    dir,
                                }))
                            })
                            .collect();
                        let tasks = tasks.into_iter().chain([
                            widget::text_input::focus(self.dialog_text_input.clone()),
                            widget::text_input::select_until_last(
                                self.dialog_text_input.clone(),
                                &last_name,
                                '.',
                            ),
                        ]);
                        return Task::batch(tasks);
                    }
                }
            }
            Message::ReplaceResult(replace_result) => {
                if let Some((dialog_page, task)) = self.dialog_pages.pop_front() {
                    match dialog_page {
                        DialogPage::Replace { tx, .. } => {
                            return Task::future(async move {
                                let _ = tx.send(replace_result).await;
                                cosmic::action::none()
                            });
                        }
                        other => {
                            log::warn!("tried to send replace result to the wrong dialog");
                            return Task::batch([task, self.dialog_pages.push_front(other)]);
                        }
                    }
                }
            }
            Message::RestoreFromTrash(entity_opt) => {
                let mut trash_items = Vec::new();
                let entity = entity_opt.unwrap_or_else(|| self.tab_model.active());
                if let Some(tab) = self.tab_model.data_mut::<Tab>(entity)
                    && let Some(items) = tab.items_opt()
                {
                    for item in items {
                        if item.selected {
                            if let ItemMetadata::Trash { entry, .. } = &item.metadata {
                                trash_items.push(entry.clone());
                            } else {
                                //TODO: error on trying to restore non-trash file?
                            }
                        }
                    }
                }
                if !trash_items.is_empty() {
                    return self.operation(Operation::Restore { items: trash_items });
                }
            }
            Message::ScrollTab(scroll_speed) => {
                let entity = self.tab_model.active();
                return self.update(Message::TabMessage(
                    Some(entity),
                    tab::Message::ScrollTab(f32::from(scroll_speed) / 10.0),
                ));
            }
            Message::SearchActivate => {
                let mut tasks = vec![self.close_context_menus()];

                if self.search_get().is_none() {
                    tasks.push(self.search_set_active(Some(String::new())));
                } else {
                    tasks.push(widget::text_input::focus(self.search_id.clone()));
                };

                return Task::batch(tasks);
            }
            Message::SearchClear => {
                return Task::batch([self.close_context_menus(), self.search_set_active(None)]);
            }
            Message::SearchInput(input) => {
                return self.search_set_active(Some(input));
            }
            Message::SetShowDetails(show_details) => {
                config_set!(show_details, show_details);
                return self.update_config();
            }
            Message::SetShowRecents(show_recents) => {
                config_set!(show_recents, show_recents);
                return Task::batch([self.update_config(), self.refresh_home_dashboard()]);
            }
            Message::SetTypeToSearch(type_to_search) => {
                config_set!(type_to_search, type_to_search);
                return self.update_config();
            }
            Message::SystemThemeModeChange => {
                return self.update_config();
            }
            Message::TabActivate(entity) => {
                let mut tasks = vec![self.close_context_menus()];

                // Activate new tab
                self.tab_model.activate(entity);
                if self.home_dashboard_tabs.contains(&entity) {
                    if let Some(tab) = self.tab_model.data_mut::<Tab>(entity)
                        && let Some(items) = &mut tab.items_opt
                    {
                        for item in items {
                            item.selected = false;
                        }
                    }
                    tasks.push(self.refresh_home_dashboard());
                }
                if let Some(tab) = self.tab_model.data::<Tab>(entity) {
                    {
                        //Restore scroll
                        //TODO: why do scrollers with different IDs get the same scroll position?
                        let scroll = tab.scroll_opt.unwrap_or_default();
                        tasks.push(scrollable::scroll_to(
                            tab.scrollable_id.clone(),
                            AbsoluteOffset {
                                x: Some(scroll.x),
                                y: Some(scroll.y),
                            },
                        ));
                    }
                    self.activate_nav_model_location(&tab.location.clone());
                }
                tasks.push(self.update_title());
                return Task::batch(tasks);
            }
            Message::TabNext => {
                let len = self.tab_model.len();
                let pos = (self
                    .tab_model
                    .position(self.tab_model.active())
                    .expect("should always be at least one tab open")
                    + 1)
                    // Wraparound to 0 if i + 1 > num of tabs
                    % len as u16;

                let entity = self.tab_model.entity_at(pos);
                if let Some(entity) = entity {
                    return self.update(Message::TabActivate(entity));
                }
            }
            Message::TabPrev => {
                let pos = self
                    .tab_model
                    .position(self.tab_model.active())
                    .expect("should always be at least one tab open")
                    .checked_sub(1)
                    // Subtraction underflow => last tab; i.e. it wraps around
                    .unwrap_or_else(|| (self.tab_model.len() as u16).saturating_sub(1));

                let entity = self.tab_model.entity_at(pos);
                if let Some(entity) = entity {
                    return self.update(Message::TabActivate(entity));
                }
            }
            Message::TabClose(entity_opt) => {
                let mut tasks = Vec::with_capacity(2);

                let entity = entity_opt.unwrap_or_else(|| self.tab_model.active());

                // If the last tab is closed, close the window
                // Otherwise, activate closest item
                if self.tab_model.len() == 1 {
                    tasks.push(Task::future(async move {
                        cosmic::action::app(Message::WindowClose)
                    }));
                } else if let Some(position) = self.tab_model.position(entity) {
                    let new_position = if position > 0 {
                        position - 1
                    } else {
                        position + 1
                    };

                    if let Some(new_entity) = self.tab_model.entity_at(new_position) {
                        tasks.push(self.update(Message::TabActivate(new_entity)));
                    }
                }

                // Remove item
                self.home_dashboard_tabs.remove(&entity);
                self.tab_model.remove(entity);

                tasks.push(self.update_watcher());

                return Task::batch(tasks);
            }
            Message::TabConfig(config) => {
                if config != self.config.tab {
                    config_set!(tab, config);
                    return self.update_config();
                }
            }
            Message::ToggleFoldersFirst => {
                let mut config = self.config.tab;
                config.folders_first = !config.folders_first;
                return self.update(Message::TabConfig(config));
            }
            Message::ToggleShowHidden => {
                let mut config = self.config.tab;
                config.show_hidden = !config.show_hidden;
                return self.update(Message::TabConfig(config));
            }
            Message::ToggleShowPathBar => {
                let show_path_bar = !self.config.show_path_bar;
                config_set!(show_path_bar, show_path_bar);
                return self.update_config();
            }
            Message::ToggleShowStatusBar => {
                let show_status_bar = !self.config.show_status_bar;
                config_set!(show_status_bar, show_status_bar);
                return self.update_config();
            }
            Message::TabMessage(entity_opt, tab_message) => {
                if matches!(
                    tab_message,
                    tab::Message::Click(_)
                        | tab::Message::DoubleClick(_)
                        | tab::Message::RightClick(..)
                        | tab::Message::ContextMenu(..)
                        | tab::Message::Location(_)
                        | tab::Message::LocationContextMenuPoint(_)
                ) {
                    self.sidebar_tag_menu = None;
                }
                let entity = entity_opt.unwrap_or_else(|| self.tab_model.active());

                // A condensed sidebar covers the content, so reveal the chosen location.
                if matches!(tab_message, tab::Message::Location(_))
                    && self.core.is_condensed()
                    && self.core.nav_bar_active()
                {
                    self.core.nav_bar_toggle_condensed();
                }

                let tab_commands = match self.tab_model.data_mut::<Tab>(entity) {
                    Some(tab) => tab.update(tab_message, self.modifiers),
                    _ => Vec::new(),
                };

                let mut commands = Vec::new();
                for tab_command in tab_commands {
                    match tab_command {
                        tab::Command::Action(action) => {
                            commands.push(self.update(action.message(Some(entity))));
                        }
                        tab::Command::AddNetworkDrive => {
                            self.context_page = ContextPage::NetworkDrive;
                            self.set_show_context(true);
                        }
                        tab::Command::AddToSidebar(path) => {
                            let mut favorites = self.config.favorites.clone();
                            let favorite = Favorite::from_path(path);
                            if !favorites.contains(&favorite) {
                                favorites.push(favorite);
                            }
                            config_set!(favorites, favorites);
                            commands.push(self.update_config());
                        }
                        tab::Command::AutoScroll(scroll_speed) => {
                            // converting an f32 to an i16 here by multiplying by 10 and casting to i16
                            // further resolution isn't necessary
                            if let Some(scroll_speed_float) = scroll_speed {
                                self.auto_scroll_speed = Some((scroll_speed_float * 10.0) as i16);
                            } else {
                                self.auto_scroll_speed = None;
                            }
                        }
                        tab::Command::ChangeLocation(tab_title, tab_path, selection_paths) => {
                            let show_home_dashboard = false;
                            let _ = has_direct_selection(&tab_path, selection_paths.as_deref());
                            self.home_dashboard_tabs.remove(&entity);
                            self.activate_nav_model_location(&tab_path);
                            if matches!(
                                self.ai_assist_status,
                                AiAssistStatus::Ready(_) | AiAssistStatus::Error(_)
                            ) {
                                self.ai_assist_status = AiAssistStatus::Idle;
                            }

                            self.tab_model.text_set(entity, tab_title);
                            // clear the prefix selection buffer when changing location
                            self.type_select_prefix.clear();
                            let mut location_tasks =
                                vec![self.update_title(), self.update_watcher()];
                            if show_home_dashboard {
                                location_tasks.push(self.refresh_home_dashboard());
                            }
                            location_tasks.push(self.update_tab(entity, tab_path, selection_paths));
                            commands.push(Task::batch(location_tasks));
                        }
                        tab::Command::ContextMenu(point_opt, _parent_id) => {
                            if point_opt.is_some() {
                                if let Some(tab) = self.tab_model.data_mut::<Tab>(entity) {
                                    tab.workspaces_cache = self.workspaces_cache.clone();
                                }
                                commands.push(self.update(Message::CheckClipboard));
                                commands.push(self.update(Message::WorkspacesRefresh));
                            }
                        }
                        tab::Command::ToggleTag(paths, tag_name) => {
                            if let Err(err) =
                                crate::yuos_glue::tags::toggle_tag_on_paths(&paths, &tag_name)
                            {
                                log::warn!("failed to toggle tag `{tag_name}`: {err}");
                            }
                            commands.push(self.rescan_tag_tabs());
                        }
                        tab::Command::PromptNewTag(paths) => {
                            commands.push(self.close_context_menus());
                            commands.push(self.push_dialog(
                                DialogPage::NewTag {
                                    name: String::new(),
                                    color: crate::yuos_glue::tags::TagColor::Blue,
                                    apply_to: paths,
                                },
                                Some(self.dialog_text_input.clone()),
                            ));
                        }
                        tab::Command::PromptEditTag(tag_name) => {
                            commands.push(self.update(Message::SidebarPromptRenameTag(tag_name)));
                        }
                        tab::Command::ToggleWorkspace(ws_id, paths) => {
                            commands.push(cosmic::Task::perform(
                                async move {
                                    crate::yuos_glue::workspace::toggle_membership(&ws_id, &paths)
                                },
                                |res| match res {
                                    Ok(entries) => {
                                        cosmic::Action::App(Message::WorkspacesLoaded(entries))
                                    }
                                    Err(err) => {
                                        log::warn!("failed to toggle Workspace membership: {err}");
                                        cosmic::Action::App(Message::WorkspacesRefresh)
                                    }
                                },
                            ));
                        }
                        tab::Command::PromptNewWorkspace(paths) => {
                            commands.push(self.close_context_menus());
                            commands.push(self.push_dialog(
                                DialogPage::NewWorkspace {
                                    name: String::new(),
                                    paths,
                                },
                                Some(self.dialog_text_input.clone()),
                            ));
                        }
                        tab::Command::OpenWorkspaceApp(paths) => {
                            commands.push(self.close_context_menus());
                            if let Err(err) = crate::yuos_glue::workspace::open_app(&paths) {
                                log::warn!("{err}");
                            }
                        }
                        tab::Command::Delete(paths) => commands.push(self.delete(paths)),
                        tab::Command::DropFiles(to, from) => {
                            commands.push(self.update(Message::PasteContents(to, from)));
                        }
                        tab::Command::EmptyTrash => {
                            return self.push_dialog(
                                DialogPage::EmptyTrash,
                                Some(EMPTY_TRASH_BUTTON_ID.clone()),
                            );
                        }
                        #[cfg(feature = "desktop")]
                        tab::Command::ExecEntryAction(entry, action) => {
                            Self::exec_entry_action(&entry, action);
                        }
                        tab::Command::RunContextAction(action) => {
                            let paths: Box<[_]> = self.selected_paths(Some(entity)).collect();
                            if let Some(preset) = self.config.context_actions.get(action) {
                                if preset.confirm {
                                    commands.push(self.push_dialog(
                                        DialogPage::RunContextAction { action, paths },
                                        Some(CONFIRM_CONTEXT_ACTION_BUTTON_ID.clone()),
                                    ));
                                } else {
                                    context_action::run(
                                        &self.config.context_actions,
                                        action,
                                        &paths,
                                    );
                                }
                            } else {
                                log::warn!("invalid context action index `{action}`");
                            }
                        }
                        tab::Command::Iced(iced_command) => {
                            commands.push(iced_command.0.map(move |x| {
                                cosmic::action::app(Message::TabMessage(Some(entity), x))
                            }));
                        }
                        tab::Command::OpenFile(paths) => commands.push(self.open_file(&paths)),
                        tab::Command::OpenInNewTab(path) => {
                            commands.push(self.close_context_menus());
                            commands.push(self.open_tab(Location::Path(path), false, None));
                        }
                        tab::Command::OpenInNewWindow(path) => match env::current_exe() {
                            Ok(exe) => match process::Command::new(&exe).arg(path).spawn() {
                                Ok(_child) => {}
                                Err(err) => {
                                    log::error!("failed to execute {}: {}", exe.display(), err);
                                }
                            },
                            Err(err) => {
                                log::error!("failed to get current executable path: {err}");
                            }
                        },
                        tab::Command::OpenTrash => {
                            //TODO: use handler for x-scheme-handler/trash and open trash:///
                            let mut command = process::Command::new("yuos-files");
                            command.arg("--trash");
                            match spawn_detached(&mut command) {
                                Ok(()) => {}
                                Err(err) => {
                                    log::warn!("failed to run yuos-files --trash: {err}");
                                }
                            }
                        }
                        tab::Command::Preview(kind) => {
                            self.context_page = ContextPage::Preview(Some(entity), kind);
                            self.set_show_context(true);
                        }
                        tab::Command::SetOpenWith(mime, id) => {
                            //TODO: this will block for a few ms, run in background?
                            self.mime_app_cache.set_default(mime, id);
                        }
                        tab::Command::SetPermissions(path, mode) => {
                            commands.push(self.operation(Operation::SetPermissions { path, mode }));
                        }
                        tab::Command::SetMultiplePermissions(permissions) => {
                            commands.push(
                                self.join_operations(
                                    permissions
                                        .into_iter()
                                        .map(|(path, mode)| Operation::SetPermissions {
                                            path,
                                            mode,
                                        })
                                        .collect(),
                                ),
                            );
                        }
                        tab::Command::WindowDrag => {
                            if let Some(window_id) = self.core.main_window_id() {
                                commands.push(window::drag(window_id));
                            }
                        }
                        tab::Command::WindowToggleMaximize => {
                            if let Some(window_id) = self.core.main_window_id() {
                                commands.push(window::toggle_maximize(window_id));
                            }
                        }
                        tab::Command::SetSort(location, heading_options, direction) => {
                            let default_sort = tab::SORT_OPTION_FALLBACK
                                .get(&location)
                                .copied()
                                .unwrap_or((HeadingOptions::Name, true));
                            let changed = if default_sort == (heading_options, direction) {
                                self.state.sort_names.remove(&location).is_some()
                            } else {
                                // force reordering of inserted values so new settings are not dropped in the truncation step
                                _ = self.state.sort_names.remove(&location);
                                _ = self
                                    .state
                                    .sort_names
                                    .insert(location, (heading_options, direction))
                                    .is_none_or(|old| old != (heading_options, direction));

                                const MAX_SORT_NAMES: usize = 999;
                                // TODO potentially configurable limit on max size?
                                if self.state.sort_names.len() > MAX_SORT_NAMES {
                                    // truncate is not a good fit because it drops the items at the end, which are newest...
                                    self.state.sort_names = self
                                        .state
                                        .sort_names
                                        .split_off(self.state.sort_names.len() - MAX_SORT_NAMES);
                                }

                                true
                            };

                            if !self.must_save_sort_names & changed {
                                self.must_save_sort_names = true;
                                return cosmic::Task::future(async move {
                                    tokio::time::sleep(Duration::from_secs(1)).await;
                                    cosmic::action::app(Message::SaveSortNames)
                                });
                            }
                        }
                    }
                }
                return Task::batch(commands);
            }
            Message::TabNew => {
                let active = self.tab_model.active();
                let location = match self.tab_model.data::<Tab>(active) {
                    Some(tab) => tab.location.clone(),
                    None => Location::Path(home_dir()),
                };
                return self.open_tab(location, true, None);
            }
            Message::TabRescan(
                entity,
                mut location,
                parent_item_opt,
                items,
                scan_error_opt,
                selection_paths,
            ) => {
                location = location.normalize();
                if let Some(tab) = self.tab_model.data_mut::<Tab>(entity) {
                    tab.location = tab.location.normalize();
                    if location == tab.location {
                        tab.parent_item_opt = parent_item_opt;
                        tab.scan_error_opt = scan_error_opt;
                        tab.set_items(items);
                        let location_str = location.to_string();
                        let sort = self
                            .state
                            .sort_names
                            .get(&location_str)
                            .or_else(|| SORT_OPTION_FALLBACK.get(&location_str))
                            .unwrap_or(&(HeadingOptions::Name, true));

                        tab.sort_name = sort.0;
                        tab.sort_direction = sort.1;

                        let mut tasks = Vec::with_capacity(2);

                        if let Some(selection_paths) = selection_paths {
                            tab.select_paths(selection_paths);

                            // Ensure selected path is scrolled to after redraw
                            tasks.push(Task::done(cosmic::action::app(Message::TabMessage(
                                Some(entity),
                                tab::Message::ScrollToFocused,
                            ))));
                        }

                        tasks.push(clipboard::read_data::<ClipboardPaste>().map(|p| {
                            cosmic::action::app(Message::CutPaths(match p {
                                Some(s) => match s.kind {
                                    ClipboardKind::Copy => Vec::new(),
                                    ClipboardKind::Cut { .. } => s.paths,
                                },
                                None => Vec::new(),
                            }))
                        }));

                        return Task::batch(tasks);
                    }
                }
            }
            Message::TabView(entity_opt, view) => {
                let entity = entity_opt.unwrap_or_else(|| self.tab_model.active());
                if let Some(tab) = self.tab_model.data_mut::<Tab>(entity) {
                    if matches!(tab.mode, tab::Mode::Desktop) {
                        return Task::none();
                    }

                    tab.config.view = view;
                }
                let mut config = self.config.tab;
                config.view = view;
                return self.update(Message::TabConfig(config));
            }
            Message::CutPaths(paths) => {
                if let Some(tab) = self.tab_model.active_data_mut::<Tab>() {
                    tab.refresh_cut(&paths);
                }
            }
            Message::TimeConfigChange(time_config) => {
                self.config.tab.military_time = time_config.military_time;
                return self.update_config();
            }
            Message::ToggleContextPage(context_page) => {
                //TODO: ensure context menus are closed
                if self.context_page == context_page
                    || matches!(self.context_page, ContextPage::Preview(_, _))
                {
                    self.set_show_context(!self.core.window.show_context);
                } else {
                    self.set_show_context(true);
                }
                self.context_page = context_page;
                // Preview status is preserved across restarts
                if matches!(self.context_page, ContextPage::Preview(_, _)) {
                    return cosmic::task::message(cosmic::action::app(Message::SetShowDetails(
                        self.core.window.show_context,
                    )));
                }
            }
            Message::Undo(_id) => {
                // TODO: undo
            }
            Message::UndoTrash(id, recently_trashed) => {
                self.toasts.remove(id);

                let mut paths = Vec::with_capacity(recently_trashed.len());
                let icon_sizes = self.config.tab.icon_sizes;

                return cosmic::task::future(async move {
                    match tokio::task::spawn_blocking(move || Location::Trash.scan(icon_sizes))
                        .await
                    {
                        Ok((_parent_item_opt, items, _scan_error_opt)) => {
                            for path in &*recently_trashed {
                                for item in &items {
                                    if let ItemMetadata::Trash { ref entry, .. } = item.metadata {
                                        let original_path = entry.original_path();
                                        if &original_path == path {
                                            paths.push(entry.clone());
                                        }
                                    }
                                }
                            }
                        }
                        Err(err) => {
                            log::warn!("failed to rescan: {err}");
                        }
                    }

                    Message::UndoTrashStart(paths)
                });
            }
            Message::UndoTrashStart(items) => {
                return self.operation(Operation::Restore { items });
            }
            Message::Quit => {
                return self.update(Message::WindowClose);
            }
            Message::WindowClose => {
                if let Some(window_id) = self.core.main_window_id() {
                    self.core.set_main_window_id(None);
                    return Task::batch([
                        window::close(window_id),
                        Task::future(async move { cosmic::action::app(Message::MaybeExit) }),
                    ]);
                }
                return self.update(Message::MaybeExit);
            }
            Message::WindowCloseRequested(id) => {
                if self.core.main_window_id() == Some(id) {
                    return self.update(Message::WindowClose);
                }
                self.remove_window(&id);
            }
            Message::WindowMaximize(id, maximized) => {
                return window::maximize(id, maximized);
            }
            Message::WindowNew => match env::current_exe() {
                Ok(exe) => {
                    // initialize command to spawn another instance of this application
                    let mut command = process::Command::new(&exe);

                    // make the new window open at the same location as the currently active tab by
                    // passing respective command line arguments
                    let entity = self.tab_model.active();
                    let active_tab_location =
                        self.tab_model.data::<Tab>(entity).map(|tab| &tab.location);
                    match active_tab_location {
                        Some(
                            Location::Desktop(path, ..)
                            | Location::Path(path)
                            | Location::Search(SearchLocation::Path(path), ..),
                        ) => {
                            command.arg(path);
                        }
                        Some(Location::Network(uri, ..)) => {
                            command.arg(uri);
                        }
                        Some(Location::Recents | Location::Search(SearchLocation::Recents, ..)) => {
                            command.arg("--recents");
                        }
                        Some(Location::Trash | Location::Search(SearchLocation::Trash, ..)) => {
                            command.arg("--trash");
                        }
                        Some(Location::Tag(_)) | None => {}
                    };

                    // spawn the new window
                    match command.spawn() {
                        Ok(_child) => {}
                        Err(err) => {
                            log::error!("failed to execute {}: {}", exe.display(), err);
                        }
                    }
                }
                Err(err) => {
                    log::error!("failed to get current executable path: {err}");
                }
            },
            Message::ZoomDefault(entity_opt) => {
                let entity = entity_opt.unwrap_or_else(|| self.tab_model.active());
                let mut config = self.config.tab;
                if let Some(tab) = self.tab_model.data::<Tab>(entity) {
                    zoom_to_default(tab.config.view, &mut config.icon_sizes);
                }
                return self.update(Message::TabConfig(config));
            }
            Message::ZoomIn(entity_opt) => {
                let entity = entity_opt.unwrap_or_else(|| self.tab_model.active());
                let mut config = self.config.tab;
                if let Some(tab) = self.tab_model.data::<Tab>(entity) {
                    zoom_in_view(tab.config.view, &mut config.icon_sizes);
                }
                return self.update(Message::TabConfig(config));
            }
            Message::ZoomOut(entity_opt) => {
                let entity = entity_opt.unwrap_or_else(|| self.tab_model.active());
                let mut config = self.config.tab;
                if let Some(tab) = self.tab_model.data::<Tab>(entity) {
                    zoom_out_view(tab.config.view, &mut config.icon_sizes);
                }
                return self.update(Message::TabConfig(config));
            }
            Message::DndEnterNav(entity) => {
                if let Some(location) = self.nav_model.data::<Location>(entity) {
                    self.nav_dnd_hover = Some((location.clone(), Instant::now()));
                    let location = location.clone();
                    return Task::perform(tokio::time::sleep(HOVER_DURATION), move |()| {
                        cosmic::Action::App(Message::DndHoverLocTimeout(location.clone()))
                    });
                }
            }
            Message::DndExitNav => {
                self.nav_dnd_hover = None;
            }
            Message::DndDropNav(entity, data, action) => {
                self.nav_dnd_hover = None;
                if let Some((location, data)) = self.nav_model.data::<Location>(entity).zip(data) {
                    let kind = match action {
                        DndAction::Move => ClipboardKind::Cut { is_dnd: true },
                        _ => ClipboardKind::Copy,
                    };
                    let ret = match location {
                        Location::Path(p) => self.update(Message::PasteContents(
                            p.clone(),
                            ClipboardPaste {
                                kind,
                                paths: data.paths,
                            },
                        )),
                        Location::Trash
                            if matches!(action, DndAction::Move)
                                || data.paths.iter().all(|path| {
                                    self.applications_dir.is_some()
                                        && path.parent() == self.applications_dir.as_deref()
                                }) =>
                        {
                            self.delete(data.paths)
                        }
                        _ => {
                            log::warn!("Copy to trash is not supported.");
                            Task::none()
                        }
                    };
                    return ret;
                }
            }
            Message::DndHoverLocTimeout(location) => {
                if self
                    .nav_dnd_hover
                    .as_ref()
                    .is_some_and(|(loc, i)| *loc == location && i.elapsed() >= HOVER_DURATION)
                {
                    self.nav_dnd_hover = None;
                    let entity = self.tab_model.active();
                    let title_opt = match self.tab_model.data_mut::<Tab>(entity) {
                        Some(tab) => {
                            tab.change_location(&location, None);
                            Some(tab.title())
                        }
                        None => None,
                    };
                    if let Some(title) = title_opt {
                        self.tab_model.text_set(entity, title);
                        return Task::batch([
                            self.update_title(),
                            self.update_watcher(),
                            self.update_tab(entity, location, None),
                        ]);
                    }
                }
            }
            Message::DndEnterTab(entity, mimes) => {
                if mimes.iter().all(|m| m.as_str() != "x-yuos-files/tab-dnd") {
                    self.tab_dnd_hover = Some((entity, Instant::now()));
                    return Task::perform(tokio::time::sleep(HOVER_DURATION), move |()| {
                        cosmic::Action::App(Message::DndHoverTabTimeout(entity))
                    });
                }
            }
            Message::DndExitTab => {
                self.nav_dnd_hover = None;
            }
            Message::DndDropTab(entity, data, action) => {
                self.nav_dnd_hover = None;
                if let Some((tab, data)) = self.tab_model.data::<Tab>(entity).zip(data) {
                    let kind = match action {
                        DndAction::Move => ClipboardKind::Cut { is_dnd: true },
                        _ => ClipboardKind::Copy,
                    };
                    let ret = match &tab.location {
                        Location::Trash
                            if matches!(action, DndAction::Move)
                                || data.paths.iter().all(|path| {
                                    self.applications_dir.is_some()
                                        && path.parent() == self.applications_dir.as_deref()
                                }) =>
                        {
                            self.delete(data.paths)
                        }
                        _ => {
                            if let Some(path) = tab.location.path_opt() {
                                self.update(Message::PasteContents(
                                    path.clone(),
                                    ClipboardPaste {
                                        kind,
                                        paths: data.paths,
                                    },
                                ))
                            } else {
                                log::warn!("{:?} to {:?} is not supported.", action, tab.location);
                                Task::none()
                            }
                        }
                    };
                    return ret;
                }
            }
            Message::DndHoverTabTimeout(entity) => {
                if self
                    .tab_dnd_hover
                    .as_ref()
                    .is_some_and(|(e, i)| *e == entity && i.elapsed() >= HOVER_DURATION)
                {
                    self.tab_dnd_hover = None;
                    return self.update(Message::TabActivate(entity));
                }
            }
            Message::NavBarClose(entity) => {
                if let Some(data) = self.nav_model.data::<MounterData>(entity)
                    && let Some(mounter) = MOUNTERS.get(&data.0)
                {
                    return mounter
                        .unmount(data.1.clone())
                        .map(|()| cosmic::action::none());
                }
            }
            Message::NavBarContext(entity) => {
                self.nav_bar_context_id = entity;

                let tab_entity = self.tab_model.active();
                if let Some(tab) = self.tab_model.data_mut::<Tab>(tab_entity) {
                    // Close location editing if enabled
                    tab.edit_location = None;
                    // Close other context menus.
                    tab.location_context_menu_index = None;
                    return Task::done(cosmic::Action::App(Message::TabMessage(
                        Some(tab_entity),
                        tab::Message::ContextMenu(None, None),
                    )));
                }
            }
            Message::FinderSidebarAction(action) => match action.kind {
                FinderSidebarActionKind::ClearRecents => {
                    match recently_used_xbel::clear_recently_used() {
                        Ok(()) => return self.rescan_recents(),
                        Err(err) => {
                            log::warn!("failed to clear recents history: {}", err);
                        }
                    }
                }
                FinderSidebarActionKind::EmptyTrash => {
                    return self
                        .push_dialog(DialogPage::EmptyTrash, Some(EMPTY_TRASH_BUTTON_ID.clone()));
                }
                FinderSidebarActionKind::Open => {
                    if let Some(path) = action.location.path_opt().cloned() {
                        return self.open_file(&[path]);
                    }
                }
                FinderSidebarActionKind::OpenWith => {
                    if let Some(path) = action.location.path_opt().cloned() {
                        match tab::item_from_path(&path, IconSizes::default()) {
                            Ok(item) => {
                                return self.push_dialog(
                                    DialogPage::OpenWith {
                                        path,
                                        mime: item.mime,
                                        selected: 0,
                                        store_opt: "x-scheme-handler/mime"
                                            .parse::<mime_guess::Mime>()
                                            .ok()
                                            .and_then(|mime| {
                                                self.mime_app_cache.get(&mime).first().cloned()
                                            }),
                                    },
                                    None,
                                );
                            }
                            Err(err) => {
                                log::warn!(
                                    "failed to get item for path {}: {}",
                                    path.display(),
                                    err
                                );
                            }
                        }
                    }
                }
                FinderSidebarActionKind::OpenInNewTab => {
                    let open_task = match &action.location {
                        Location::Network(uri, display_name, path) => self.open_tab(
                            Location::Network(uri.clone(), display_name.clone(), path.clone()),
                            false,
                            None,
                        ),
                        Location::Path(path) => {
                            self.open_tab(Location::Path(path.clone()), false, None)
                        }
                        Location::Recents => self.open_tab(Location::Recents, false, None),
                        Location::Tag(tag) => {
                            self.open_tab(Location::Tag(tag.clone()), false, None)
                        }
                        Location::Trash => self.open_tab(Location::Trash, false, None),
                        _ => Task::none(),
                    };
                    return Task::batch([self.close_context_menus(), open_task]);
                }
                FinderSidebarActionKind::OpenInNewWindow => match env::current_exe() {
                    Ok(exe) => {
                        let mut command = process::Command::new(&exe);
                        match &action.location {
                            Location::Path(path) => {
                                command.arg(path);
                            }
                            Location::Trash => {
                                command.arg("--trash");
                            }
                            Location::Network(uri, _, Some(_)) => {
                                command.arg(uri);
                            }
                            Location::Network(..) => {
                                command.arg("--network");
                            }
                            Location::Recents => {
                                command.arg("--recents");
                            }
                            _ => {
                                log::error!(
                                    "unsupported location for open in new window: {:?}",
                                    action.location
                                );
                                return Task::none();
                            }
                        }
                        if let Err(err) = command.spawn() {
                            log::error!("failed to execute {}: {}", exe.display(), err);
                        }
                    }
                    Err(err) => {
                        log::error!("failed to get current executable path: {err}");
                    }
                },
                FinderSidebarActionKind::RunContextAction(index) => {
                    if let Some(path) = action.location.path_opt().cloned() {
                        let paths = vec![path];
                        if let Some(preset) = self.config.context_actions.get(index) {
                            if preset.confirm {
                                return self.push_dialog(
                                    DialogPage::RunContextAction {
                                        action: index,
                                        paths: paths.into_boxed_slice(),
                                    },
                                    Some(CONFIRM_CONTEXT_ACTION_BUTTON_ID.clone()),
                                );
                            }
                            context_action::run(&self.config.context_actions, index, &paths);
                        } else {
                            log::warn!("invalid context action index `{index}`");
                        }
                    }
                }
                FinderSidebarActionKind::Preview => {
                    if let Some(path) = action.location.path_opt() {
                        match tab::item_from_path(path, IconSizes::default()) {
                            Ok(item) => {
                                self.context_page = ContextPage::Preview(
                                    None,
                                    PreviewKind::Custom(PreviewItem(Box::new(item))),
                                );
                                self.set_show_context(true);
                            }
                            Err(err) => {
                                log::warn!(
                                    "failed to get item from path {}: {}",
                                    path.display(),
                                    err
                                );
                            }
                        }
                    }
                }
                FinderSidebarActionKind::RemoveFromSidebar => {
                    let favorite_index = self.nav_model.iter().find_map(|entity| {
                        (self.nav_model.data::<Location>(entity) == Some(&action.location))
                            .then(|| self.nav_model.data::<FavoriteIndex>(entity))
                            .flatten()
                            .map(|index| index.0)
                    });
                    if let Some(favorite_i) = favorite_index {
                        let mut favorites = self.config.favorites.clone();
                        favorites.remove(favorite_i);
                        config_set!(favorites, favorites);
                        return self.update_config();
                    }
                }
                FinderSidebarActionKind::RemoveFromRecents => {
                    if let Some(path) = action.location.path_opt() {
                        return self.operation(Operation::RemoveFromRecents {
                            paths: Box::new([path.clone()]),
                        });
                    }
                }
            },
            Message::NavMenuAction(action) => match action {
                NavMenuAction::ClearRecents => match recently_used_xbel::clear_recently_used() {
                    Ok(()) => {}
                    Err(err) => {
                        log::warn!("failed to clear recents history: {}", err);
                    }
                },
                NavMenuAction::EmptyTrash => {
                    return self
                        .push_dialog(DialogPage::EmptyTrash, Some(EMPTY_TRASH_BUTTON_ID.clone()));
                }
                NavMenuAction::Open(entity) => {
                    if let Some(path) = self
                        .nav_model
                        .data::<Location>(entity)
                        .and_then(Location::path_opt)
                        .cloned()
                    {
                        return self.open_file(&[path]);
                    }
                }
                NavMenuAction::OpenWith(entity) => {
                    if let Some(path) = self
                        .nav_model
                        .data::<Location>(entity)
                        .and_then(Location::path_opt)
                        .cloned()
                    {
                        match tab::item_from_path(&path, IconSizes::default()) {
                            Ok(item) => {
                                return self.push_dialog(
                                    DialogPage::OpenWith {
                                        path,
                                        mime: item.mime,
                                        selected: 0,
                                        store_opt: "x-scheme-handler/mime"
                                            .parse::<mime_guess::Mime>()
                                            .ok()
                                            .and_then(|mime| {
                                                self.mime_app_cache.get(&mime).first().cloned()
                                            }),
                                    },
                                    None,
                                );
                            }
                            Err(err) => {
                                log::warn!(
                                    "failed to get item for path {}: {}",
                                    path.display(),
                                    err
                                );
                            }
                        }
                    }
                }
                NavMenuAction::RunContextAction(entity, action) => {
                    if let Some(path) = self
                        .nav_model
                        .data::<Location>(entity)
                        .and_then(Location::path_opt)
                        .cloned()
                    {
                        let paths = vec![path];
                        if let Some(preset) = self.config.context_actions.get(action) {
                            if preset.confirm {
                                return self.push_dialog(
                                    DialogPage::RunContextAction {
                                        action,
                                        paths: paths.into_boxed_slice(),
                                    },
                                    Some(CONFIRM_CONTEXT_ACTION_BUTTON_ID.clone()),
                                );
                            }
                            context_action::run(&self.config.context_actions, action, &paths);
                        } else {
                            log::warn!("invalid context action index `{action}`");
                        }
                    }
                }
                NavMenuAction::OpenInNewTab(entity) => {
                    let open_task = match self.nav_model.data::<Location>(entity) {
                        Some(Location::Network(uri, display_name, path)) => self.open_tab(
                            Location::Network(uri.clone(), display_name.clone(), path.clone()),
                            false,
                            None,
                        ),
                        Some(Location::Path(path)) => {
                            self.open_tab(Location::Path(path.clone()), false, None)
                        }
                        Some(Location::Recents) => self.open_tab(Location::Recents, false, None),
                        Some(Location::Tag(tag)) => {
                            self.open_tab(Location::Tag(tag.clone()), false, None)
                        }
                        Some(Location::Trash) => self.open_tab(Location::Trash, false, None),
                        _ => Task::none(),
                    };

                    return Task::batch([self.close_context_menus(), open_task]);
                }

                // Open the selected path in a new yuos-files window.
                NavMenuAction::OpenInNewWindow(entity) => 'open_in_new_window: {
                    if let Some(location) = self.nav_model.data::<Location>(entity) {
                        match env::current_exe() {
                            Ok(exe) => {
                                let mut command = process::Command::new(&exe);
                                match location {
                                    Location::Path(path) => {
                                        command.arg(path);
                                    }
                                    Location::Trash => {
                                        command.arg("--trash");
                                    }
                                    Location::Network(uri, _, Some(_)) => {
                                        command.arg(uri);
                                    }
                                    Location::Network(..) => {
                                        command.arg("--network");
                                    }
                                    Location::Recents => {
                                        command.arg("--recents");
                                    }
                                    _ => {
                                        log::error!(
                                            "unsupported location for open in new window: {location:?}"
                                        );
                                        break 'open_in_new_window;
                                    }
                                }
                                match command.spawn() {
                                    Ok(_child) => {}
                                    Err(err) => {
                                        log::error!("failed to execute {}: {}", exe.display(), err);
                                    }
                                }
                            }
                            Err(err) => {
                                log::error!("failed to get current executable path: {err}");
                            }
                        }
                    }
                }

                NavMenuAction::Preview(entity) => {
                    if let Some(path) = self
                        .nav_model
                        .data::<Location>(entity)
                        .and_then(Location::path_opt)
                    {
                        match tab::item_from_path(path, IconSizes::default()) {
                            Ok(item) => {
                                self.context_page = ContextPage::Preview(
                                    None,
                                    PreviewKind::Custom(PreviewItem(Box::new(item))),
                                );
                                self.set_show_context(true);
                            }
                            Err(err) => {
                                log::warn!(
                                    "failed to get item from path {}: {}",
                                    path.display(),
                                    err
                                );
                            }
                        }
                    }
                }

                NavMenuAction::RemoveFromSidebar(entity) => {
                    if let Some(FavoriteIndex(favorite_i)) =
                        self.nav_model.data::<FavoriteIndex>(entity)
                    {
                        let mut favorites = self.config.favorites.clone();
                        favorites.remove(*favorite_i);
                        config_set!(favorites, favorites);
                        return self.update_config();
                    }
                }
            },
            Message::Recents => {
                if self.config.show_recents {
                    return self.open_tab(Location::Recents, false, None);
                }
            }
            #[cfg(all(feature = "wayland", feature = "desktop-applet"))]
            Message::OutputEvent(output_event, output) => {
                match output_event {
                    OutputEvent::Created(output_info_opt) => {
                        let output_id = output.id();
                        log::info!("output {output_id}: created");

                        let surface_id = WindowId::unique();
                        if let Some(old_surface_id) =
                            self.surface_ids.insert(output.clone(), surface_id)
                        {
                            //TODO: remove old surface?
                            log::warn!(
                                "output {output_id}: already had surface ID {old_surface_id:?}"
                            );
                        }

                        let display = match output_info_opt {
                            Some(output_info) => match output_info.name {
                                Some(output_name) => {
                                    self.surface_names.insert(surface_id, output_name.clone());
                                    output_name
                                }
                                None => {
                                    log::warn!("output {output_id}: no output name");
                                    String::new()
                                }
                            },
                            None => {
                                log::warn!("output {output_id}: no output info");
                                String::new()
                            }
                        };

                        let (entity, command) = self.open_tab_entity(
                            Location::Desktop(crate::desktop_dir(), display, self.config.desktop),
                            false,
                            None,
                            widget::Id::unique(),
                            Some(surface_id),
                        );
                        self.windows
                            .insert(surface_id, Window::new(WindowKind::Desktop(entity)));
                        return Task::batch([
                            command,
                            get_layer_surface(SctkLayerSurfaceSettings {
                                id: surface_id,
                                layer: Layer::Bottom,
                                keyboard_interactivity: KeyboardInteractivity::OnDemand,
                                input_zone: None,
                                anchor: Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT,
                                output: IcedOutput::Output(output),
                                namespace: "yuos-files-applet".into(),
                                size: Some((None, None)),
                                margin: IcedMargin {
                                    top: 0,
                                    bottom: 0,
                                    left: 0,
                                    right: 0,
                                },
                                exclusive_zone: 0,
                                size_limits: Limits::NONE.min_width(1.0).min_height(1.0),
                            }),
                            #[cfg(all(feature = "wayland", feature = "desktop-applet"))]
                            overlap_notify(surface_id, true),
                        ]);
                    }
                    OutputEvent::Removed => {
                        log::info!("output {}: removed", output.id());
                        match self.surface_ids.remove(&output) {
                            Some(surface_id) => {
                                self.remove_window(&surface_id);
                                self.surface_names.remove(&surface_id);
                                return destroy_layer_surface(surface_id);
                            }
                            None => {
                                log::warn!("output {}: no surface found", output.id());
                            }
                        }
                    }
                    OutputEvent::InfoUpdate(_output_info) => {
                        log::info!("output {}: info update", output.id());
                    }
                }
            }
            Message::Cosmic(cosmic) => {
                // Forward cosmic messages
                return Task::perform(async move { cosmic }, cosmic::action::cosmic);
            }
            Message::None => {}
            #[cfg(all(feature = "wayland", feature = "desktop-applet"))]
            Message::Overlap(w_id, overlap_notify_event) => match overlap_notify_event {
                OverlapNotifyEvent::OverlapLayerAdd {
                    identifier,
                    namespace,
                    logical_rect,
                    exclusive,
                    ..
                } => {
                    if exclusive > 0 || namespace == "Dock" || namespace == "Panel" {
                        self.overlap.insert(identifier, (w_id, logical_rect));
                        self.handle_overlap();
                    }
                }
                OverlapNotifyEvent::OverlapLayerRemove { identifier } => {
                    self.overlap.remove(&identifier);
                    self.handle_overlap();
                }
                _ => {}
            },
            Message::Size(window_id, size) => {
                if self.core.main_window_id() == Some(window_id) {
                    self.size = Some(size);
                    let win_w = size.width.max(520.0);
                    let sb_w = if self.core.nav_bar_active() {
                        self.sidebar_width + 5.0
                    } else {
                        0.0
                    };
                    let max_ai = (win_w - sb_w - 280.0).clamp(216.0, 480.0);
                    self.ai_drawer_width = self.ai_drawer_width.clamp(216.0, max_ai);
                    let ai_w = if self.ai_drawer_open {
                        self.ai_drawer_width + 5.0
                    } else {
                        0.0
                    };
                    let max_sb = (win_w - ai_w - 280.0).clamp(148.0, 280.0);
                    self.sidebar_width = self.sidebar_width.clamp(148.0, max_sb);
                } else {
                    #[cfg(all(feature = "wayland", feature = "desktop-applet"))]
                    self.layer_sizes.insert(window_id, size);
                }
            }
            Message::Eject => {
                #[cfg(feature = "gvfs")]
                {
                    let mut paths = self.selected_paths(None);
                    if let Some(p) = paths.next() {
                        {
                            for (k, mounter_items) in &self.mounter_items {
                                if let Some(mounter) = MOUNTERS.get(k)
                                    && let Some(item) = mounter_items
                                        .iter()
                                        .find(|&item| item.path().is_some_and(|path| path == p))
                                {
                                    return mounter
                                        .unmount(item.clone())
                                        .map(|()| cosmic::action::none());
                                }
                            }
                        }
                    }
                }
            }
            #[cfg(all(feature = "wayland", feature = "desktop-applet"))]
            Message::Focused(id) => {
                if let Some(w) = self.windows.get(&id) {
                    match &w.kind {
                        WindowKind::Desktop(entity) => self.tab_model.activate(*entity),
                        _ => {}
                    };
                }
                // Check clipboard when window gains focus
                // HACK: Wait a moment for the data to be available.
                return cosmic::task::future(async {
                    _ = tokio::time::sleep(Duration::from_millis(300)).await;
                    cosmic::action::app(Message::CheckClipboard)
                });
            }
            Message::Surface(action) => {
                return cosmic::task::message(cosmic::Action::Cosmic(
                    cosmic::app::Action::Surface(action),
                ));
            }
            Message::SaveSortNames => {
                self.must_save_sort_names = false;
                if let Some(state_handler) = self.state_handler.as_ref()
                    && let Err(err) = state_handler
                        .set::<&FxOrderMap<String, (HeadingOptions, bool)>>(
                            "sort_names",
                            &self.state.sort_names,
                        )
                {
                    log::warn!("Failed to save sort names: {err:?}");
                }
            }
            Message::NetworkDriveOpenEntityAfterMount { entity } => {
                return self.on_nav_select(entity);
            }
            Message::NetworkDriveOpenTabAfterMount { location } => {
                return self.open_tab(location, false, None);
            }
            Message::ReorderTab(ReorderEvent {
                dragged,
                target,
                position,
            }) => {
                _ = self.tab_model.reorder(dragged, target, position);
            }
        }

        Task::none()
    }

    fn context_drawer(&self) -> Option<context_drawer::ContextDrawer<'_, Message>> {
        if !self.core.window.show_context {
            return None;
        }

        Some(match &self.context_page {
            ContextPage::About => context_drawer::about(
                &self.about,
                |url| Message::LaunchUrl(url.to_string()),
                Message::ToggleContextPage(ContextPage::About),
            ),
            ContextPage::AiAssist => {
                let text_input =
                    widget::text_input(fl!("ai-assist-search-placeholder"), &self.ai_assist_input)
                        .on_input(Message::AiAssistInput)
                        .on_submit(|_| Message::AiAssistSubmit);
                context_drawer::context_drawer(
                    self.ai_assist(),
                    Message::ToggleContextPage(ContextPage::AiAssist),
                )
                .title(fl!("ai-assist-title"))
                .header(text_input)
                .footer(widget::row::with_children([
                    widget::space::horizontal().into(),
                    widget::button::standard(fl!("ai-assist-search"))
                        .on_press(Message::AiAssistSubmit)
                        .into(),
                ]))
            }
            ContextPage::EditHistory => context_drawer::context_drawer(
                self.edit_history(),
                Message::ToggleContextPage(ContextPage::EditHistory),
            )
            .title(fl!("edit-history")),
            ContextPage::NetworkDrive => {
                let mut text_input =
                    widget::text_input(fl!("enter-server-address"), &self.network_drive_input);
                let button = if self.network_drive_connecting.is_some() {
                    widget::button::standard(fl!("connecting"))
                } else {
                    text_input = text_input
                        .on_input(Message::NetworkDriveInput)
                        .on_submit(|_| Message::NetworkDriveSubmit);
                    widget::button::standard(fl!("connect")).on_press(Message::NetworkDriveSubmit)
                };
                context_drawer::context_drawer(
                    self.network_drive(),
                    Message::ToggleContextPage(ContextPage::NetworkDrive),
                )
                .title(fl!("add-network-drive"))
                .header(text_input)
                .footer(widget::row::with_children([
                    widget::space::horizontal().into(),
                    button.into(),
                ]))
            }
            ContextPage::Preview(entity_opt, kind) => {
                let entity = entity_opt.unwrap_or_else(|| self.tab_model.active());
                let actions = self
                    .tab_model
                    .data::<Tab>(entity)
                    .and_then(|tab| {
                        let mut selected = tab.items_opt()?.iter().filter(|item| item.selected);

                        match (selected.next(), selected.next()) {
                            // Exactly one item
                            (Some(item), None) => Some(
                                item.preview_actions()
                                    .map(move |x| Message::TabMessage(Some(entity), x)),
                            ),
                            // Zero or more than one item
                            _ => None,
                        }
                    })
                    .unwrap_or_else(|| widget::space::horizontal().into());
                context_drawer::context_drawer(
                    self.preview(entity_opt, kind, true)
                        .map(move |x| Message::TabMessage(Some(entity), x)),
                    Message::ToggleContextPage(ContextPage::Preview(Some(entity), kind.clone())),
                )
                .actions(actions)
            }
            ContextPage::Settings => context_drawer::context_drawer(
                self.settings(),
                Message::ToggleContextPage(ContextPage::Settings),
            )
            .title(fl!("settings")),
        })
    }

    fn dialog(&self) -> Option<Element<'_, Message>> {
        //TODO: should gallery view just be a dialog?
        let entity = self.tab_model.active();
        if let Some(tab) = self.tab_model.data::<Tab>(entity)
            && tab.gallery
        {
            return Some(
                tab.gallery_view()
                    .map(move |x| Message::TabMessage(Some(entity), x)),
            );
        }
        let dialog_page = self.dialog_pages.front()?;

        let cosmic_theme::Spacing {
            space_xxs, space_s, ..
        } = theme::spacing();

        let dialog = match dialog_page {
            DialogPage::Compress {
                paths,
                to,
                name,
                archive_type,
                password,
            } => {
                let mut dialog = widget::dialog().title(fl!("create-archive"));

                let complete_maybe = if name.is_empty() {
                    None
                } else if name == "." || name == ".." {
                    dialog = dialog.tertiary_action(widget::text::body(fl!(
                        "name-invalid",
                        filename = name.as_str()
                    )));
                    None
                } else if name.contains('/') {
                    dialog = dialog.tertiary_action(widget::text::body(fl!("name-no-slashes")));
                    None
                } else {
                    let extension = archive_type.extension();
                    let name = format!("{name}{extension}");
                    let path = to.join(&name);
                    if path.exists() {
                        dialog =
                            dialog.tertiary_action(widget::text::body(fl!("file-already-exists")));
                        None
                    } else {
                        if name.starts_with('.') {
                            dialog = dialog.tertiary_action(widget::text::body(fl!("name-hidden")));
                        }
                        Some(Message::DialogComplete)
                    }
                };

                let archive_types = ArchiveType::all();
                let selected = archive_types.iter().position(|&x| x == *archive_type);
                dialog = dialog
                    .primary_action(
                        widget::button::suggested(fl!("create"))
                            .on_press_maybe(complete_maybe.clone()),
                    )
                    .secondary_action(
                        widget::button::standard(fl!("cancel")).on_press(Message::DialogCancel),
                    )
                    .control(
                        widget::column::with_children([
                            widget::text::body(fl!("file-name")).into(),
                            widget::row::with_children([
                                widget::text_input("", name.as_str())
                                    .id(self.dialog_text_input.clone())
                                    .on_input(move |name| {
                                        Message::DialogUpdate(DialogPage::Compress {
                                            paths: paths.clone(),
                                            to: to.clone(),
                                            name,
                                            archive_type: *archive_type,
                                            password: password.clone(),
                                        })
                                    })
                                    .on_submit_maybe(
                                        complete_maybe.clone().map(|maybe| move |_| maybe.clone()),
                                    )
                                    .into(),
                                Element::from(widget::dropdown(
                                    archive_types,
                                    selected,
                                    move |index| index,
                                ))
                                .map(|index| {
                                    Message::DialogUpdate(DialogPage::Compress {
                                        paths: paths.clone(),
                                        to: to.clone(),
                                        name: name.clone(),
                                        archive_type: archive_types[index],
                                        password: password.clone(),
                                    })
                                }),
                            ])
                            .align_y(Alignment::Center)
                            .spacing(space_xxs)
                            .into(),
                        ])
                        .spacing(space_xxs),
                    );

                if *archive_type == ArchiveType::Zip {
                    let password_unwrapped = password.clone().unwrap_or_default();
                    dialog = dialog.control(widget::column::with_children([
                        widget::text::body(fl!("password")).into(),
                        widget::text_input("", password_unwrapped)
                            .password()
                            .on_input(move |password_unwrapped| {
                                Message::DialogUpdate(DialogPage::Compress {
                                    paths: paths.clone(),
                                    to: to.clone(),
                                    name: name.clone(),
                                    archive_type: *archive_type,
                                    password: Some(password_unwrapped),
                                })
                            })
                            .on_submit_maybe(complete_maybe.map(|maybe| move |_| maybe.clone()))
                            .into(),
                    ]));
                }

                dialog
            }
            DialogPage::EmptyTrash => widget::dialog()
                .title(fl!("empty-trash-title"))
                .body(fl!("empty-trash-warning"))
                .primary_action(
                    widget::button::suggested(fl!("empty-trash"))
                        .on_press(Message::DialogComplete)
                        .id(EMPTY_TRASH_BUTTON_ID.clone()),
                )
                .secondary_action(
                    widget::button::standard(fl!("cancel")).on_press(Message::DialogCancel),
                ),
            DialogPage::FailedOperation(id) => {
                //TODO: try next dialog page (making sure index is used by Dialog messages)?
                let (operation, _, err) = self.failed_operations.get(id)?;

                //TODO: nice description of error
                widget::dialog()
                    .title("Failed operation")
                    .body(format!("{operation:#?}\n{err}"))
                    .icon(icon::from_name("dialog-error").size(64))
                    //TODO: retry action
                    .primary_action(
                        widget::button::standard(fl!("cancel")).on_press(Message::DialogCancel),
                    )
            }
            DialogPage::FailedOperations(ids) => {
                let errors: Vec<String> = ids
                    .iter()
                    .filter_map(|id| match self.failed_operations.get(id) {
                        Some((operation, _, err)) => Some(format!("{operation:#?}\n{err}")),
                        _ => None,
                    })
                    .collect();

                //TODO: nice description of error
                widget::dialog()
                    .title("Failed operations")
                    .body(errors.join("\n\n"))
                    .icon(icon::from_name("dialog-error").size(64))
                    //TODO: retry action
                    .primary_action(
                        widget::button::standard(fl!("cancel")).on_press(Message::DialogCancel),
                    )
            }
            DialogPage::ExtractPassword { id, password } => widget::dialog()
                .title(fl!("extract-password-required"))
                .icon(icon::from_name("dialog-error").size(64))
                .control(
                    widget::text_input("", password)
                        .password()
                        .on_input(move |password| {
                            Message::DialogUpdate(DialogPage::ExtractPassword { id: *id, password })
                        })
                        .on_submit(|_| Message::DialogComplete)
                        .id(self.dialog_text_input.clone()),
                )
                .primary_action(
                    widget::button::suggested(fl!("extract-here"))
                        .on_press(Message::DialogComplete),
                )
                .secondary_action(
                    widget::button::standard(fl!("cancel")).on_press(Message::DialogCancel),
                ),
            DialogPage::MountError {
                mounter_key: _,
                item: _,
                error,
            } => widget::dialog()
                .title(fl!("mount-error"))
                .body(error)
                .icon(icon::from_name("dialog-error").size(64))
                .primary_action(
                    widget::button::standard(fl!("try-again"))
                        .on_press(Message::DialogComplete)
                        .id(MOUNT_ERROR_TRY_AGAIN_BUTTON_ID.clone()),
                )
                .secondary_action(
                    widget::button::standard(fl!("cancel")).on_press(Message::DialogCancel),
                ),
            DialogPage::NetworkAuth {
                mounter_key,
                uri,
                auth,
                auth_tx,
            } => {
                //TODO: use URI!
                let mut controls = widget::column::with_capacity(4);
                let mut id_assigned = false;

                if let Some(username) = &auth.username_opt {
                    //TODO: what should submit do?
                    let mut input = widget::text_input(fl!("username"), username)
                        .on_input(move |value| {
                            Message::DialogUpdate(DialogPage::NetworkAuth {
                                mounter_key: *mounter_key,
                                uri: uri.clone(),
                                auth: MounterAuth {
                                    username_opt: Some(value),
                                    ..auth.clone()
                                },
                                auth_tx: auth_tx.clone(),
                            })
                        })
                        .on_submit(|_| Message::DialogComplete);
                    if !id_assigned {
                        input = input.id(self.dialog_text_input.clone());
                        id_assigned = true;
                    }
                    controls = controls.push(input);
                }

                if let Some(domain) = &auth.domain_opt {
                    //TODO: what should submit do?
                    let mut input = widget::text_input(fl!("domain"), domain)
                        .on_input(move |value| {
                            Message::DialogUpdate(DialogPage::NetworkAuth {
                                mounter_key: *mounter_key,
                                uri: uri.clone(),
                                auth: MounterAuth {
                                    domain_opt: Some(value),
                                    ..auth.clone()
                                },
                                auth_tx: auth_tx.clone(),
                            })
                        })
                        .on_submit(|_| Message::DialogComplete);
                    if !id_assigned {
                        input = input.id(self.dialog_text_input.clone());
                        id_assigned = true;
                    }
                    controls = controls.push(input);
                }

                if let Some(password) = &auth.password_opt {
                    //TODO: what should submit do?
                    //TODO: button for showing password
                    let mut input = widget::secure_input(fl!("password"), password, None, true)
                        .on_input(move |value| {
                            Message::DialogUpdate(DialogPage::NetworkAuth {
                                mounter_key: *mounter_key,
                                uri: uri.clone(),
                                auth: MounterAuth {
                                    password_opt: Some(value),
                                    ..auth.clone()
                                },
                                auth_tx: auth_tx.clone(),
                            })
                        })
                        .on_submit(|_| Message::DialogComplete);
                    if !id_assigned {
                        input = input.id(self.dialog_text_input.clone());
                    }
                    controls = controls.push(input);
                }

                if let Some(remember) = &auth.remember_opt {
                    //TODO: what should submit do?
                    //TODO: button for showing password
                    controls = controls.push(
                        widget::checkbox(*remember)
                            .label(fl!("remember-password"))
                            .on_toggle(move |value| {
                                Message::DialogUpdate(DialogPage::NetworkAuth {
                                    mounter_key: *mounter_key,
                                    uri: uri.clone(),
                                    auth: MounterAuth {
                                        remember_opt: Some(value),
                                        ..auth.clone()
                                    },
                                    auth_tx: auth_tx.clone(),
                                })
                            }),
                    );
                }

                let mut parts = auth.message.splitn(2, '\n');
                let title = parts.next().unwrap_or_default();
                let body = parts.next().unwrap_or_default();

                let mut widget = widget::dialog()
                    .title(title)
                    .body(body)
                    .control(controls.spacing(space_s))
                    .primary_action(
                        widget::button::suggested(fl!("connect")).on_press(Message::DialogComplete),
                    )
                    .secondary_action(
                        widget::button::standard(fl!("cancel")).on_press(Message::DialogCancel),
                    );

                if let Some(_anonymous) = &auth.anonymous_opt {
                    widget = widget.tertiary_action(
                        widget::button::text(fl!("connect-anonymously")).on_press(
                            Message::DialogUpdateComplete(DialogPage::NetworkAuth {
                                mounter_key: *mounter_key,
                                uri: uri.clone(),
                                auth: MounterAuth {
                                    anonymous_opt: Some(true),
                                    ..auth.clone()
                                },
                                auth_tx: auth_tx.clone(),
                            }),
                        ),
                    );
                }

                widget
            }
            DialogPage::NetworkError {
                mounter_key: _,
                uri: _,
                error,
            } => widget::dialog()
                .title(fl!("network-drive-error"))
                .body(error)
                .icon(icon::from_name("dialog-error").size(64))
                .primary_action(
                    widget::button::standard(fl!("try-again")).on_press(Message::DialogComplete),
                )
                .secondary_action(
                    widget::button::standard(fl!("cancel")).on_press(Message::DialogCancel),
                ),
            DialogPage::NewItem { parent, name, dir } => {
                let mut dialog = widget::dialog().title(if *dir {
                    fl!("create-new-folder")
                } else {
                    fl!("create-new-file")
                });

                let complete_maybe = if name.is_empty() {
                    None
                } else if name == "." || name == ".." {
                    dialog = dialog.tertiary_action(widget::text::body(fl!(
                        "name-invalid",
                        filename = name.as_str()
                    )));
                    None
                } else if name.contains('/') {
                    dialog = dialog.tertiary_action(widget::text::body(fl!("name-no-slashes")));
                    None
                } else {
                    let path = parent.join(name);
                    if path.exists() {
                        if path.is_dir() {
                            dialog = dialog
                                .tertiary_action(widget::text::body(fl!("folder-already-exists")));
                        } else {
                            dialog = dialog
                                .tertiary_action(widget::text::body(fl!("file-already-exists")));
                        }
                        None
                    } else {
                        if name.starts_with('.') {
                            dialog = dialog.tertiary_action(widget::text::body(fl!("name-hidden")));
                        }
                        Some(Message::DialogComplete)
                    }
                };

                dialog
                    .primary_action(
                        widget::button::suggested(fl!("save"))
                            .on_press_maybe(complete_maybe.clone()),
                    )
                    .secondary_action(
                        widget::button::standard(fl!("cancel")).on_press(Message::DialogCancel),
                    )
                    .control(
                        widget::column::with_children([
                            widget::text::body(if *dir {
                                fl!("folder-name")
                            } else {
                                fl!("file-name")
                            })
                            .into(),
                            widget::text_input("", name.as_str())
                                .id(self.dialog_text_input.clone())
                                .on_input(move |name| {
                                    Message::DialogUpdate(DialogPage::NewItem {
                                        parent: parent.clone(),
                                        name,
                                        dir: *dir,
                                    })
                                })
                                .on_submit_maybe(complete_maybe.map(|maybe| move |_| maybe.clone()))
                                .into(),
                        ])
                        .spacing(space_xxs),
                    )
            }
            DialogPage::NewTag {
                name,
                color,
                apply_to,
            } => {
                use crate::yuos_glue::tags::{self, TagColor};

                let trimmed = name.trim();
                let duplicate = !trimmed.is_empty()
                    && tags::all_tags()
                        .iter()
                        .any(|t| t.name.eq_ignore_ascii_case(trimmed));
                let complete_maybe = (!trimmed.is_empty()).then_some(Message::DialogComplete);

                let mut swatches: Vec<Element<'_, Message>> =
                    Vec::with_capacity(TagColor::ALL.len());
                for c in TagColor::ALL {
                    let selected = *color == c;
                    let mark = if selected { "✓" } else { "" };
                    let cur_name = name.clone();
                    let cur_paths = apply_to.clone();
                    swatches.push(
                        widget::button::custom(
                            widget::container(widget::text::text(mark).size(10))
                                .width(Length::Fill)
                                .height(Length::Fill)
                                .align_x(Alignment::Center)
                                .align_y(Alignment::Center),
                        )
                        .width(Length::Fixed(20.0))
                        .height(Length::Fixed(20.0))
                        .padding(0)
                        .class(crate::glass::tag_swatch_button(c.rgb(), selected))
                        .on_press(Message::DialogUpdate(DialogPage::NewTag {
                            name: cur_name,
                            color: c,
                            apply_to: cur_paths,
                        }))
                        .into(),
                    );
                }

                let mut dialog = widget::dialog().title("New Tag");
                if duplicate {
                    dialog = dialog.tertiary_action(widget::text::body(
                        "Updates existing tag color and applies it",
                    ));
                }
                let cur_color = *color;
                let cur_paths = apply_to.clone();
                dialog
                    .primary_action(
                        widget::button::suggested(fl!("save"))
                            .on_press_maybe(complete_maybe.clone()),
                    )
                    .secondary_action(
                        widget::button::standard(fl!("cancel")).on_press(Message::DialogCancel),
                    )
                    .control(
                        widget::column::with_children([
                            widget::text_input("Tag name", name.as_str())
                                .id(self.dialog_text_input.clone())
                                .on_input(move |next_name| {
                                    Message::DialogUpdate(DialogPage::NewTag {
                                        name: next_name,
                                        color: cur_color,
                                        apply_to: cur_paths.clone(),
                                    })
                                })
                                .on_submit_maybe(complete_maybe.map(|maybe| move |_| maybe.clone()))
                                .into(),
                            widget::row::with_children(swatches)
                                .align_y(Alignment::Center)
                                .spacing(8)
                                .into(),
                        ])
                        .spacing(12),
                    )
            }
            DialogPage::RenameTag {
                old_name,
                name,
                color,
            } => {
                use crate::yuos_glue::tags::{self, TagColor};

                let trimmed = name.trim();
                let conflict = !trimmed.is_empty()
                    && trimmed != old_name
                    && tags::all_tags().iter().any(|t| t.name == trimmed);
                let mut dialog = widget::dialog().title(format!("Edit Tag \"{old_name}\""));
                if conflict {
                    dialog = dialog.tertiary_action(widget::text::body("Tag already exists"));
                } else {
                    dialog = dialog.tertiary_action(
                        widget::button::destructive("Delete")
                            .on_press(Message::DialogDeleteTag(old_name.clone())),
                    );
                }
                let complete_maybe =
                    (!trimmed.is_empty() && !conflict).then_some(Message::DialogComplete);

                let mut swatches: Vec<Element<'_, Message>> =
                    Vec::with_capacity(TagColor::ALL.len());
                for c in TagColor::ALL {
                    let selected = *color == c;
                    let mark = if selected { "✓" } else { "" };
                    let orig = old_name.clone();
                    let cur_name = name.clone();
                    swatches.push(
                        widget::button::custom(
                            widget::container(widget::text::text(mark).size(10))
                                .width(Length::Fill)
                                .height(Length::Fill)
                                .align_x(Alignment::Center)
                                .align_y(Alignment::Center),
                        )
                        .width(Length::Fixed(20.0))
                        .height(Length::Fixed(20.0))
                        .padding(0)
                        .class(crate::glass::tag_swatch_button(c.rgb(), selected))
                        .on_press(Message::DialogUpdate(DialogPage::RenameTag {
                            old_name: orig,
                            name: cur_name,
                            color: c,
                        }))
                        .into(),
                    );
                }

                let orig = old_name.clone();
                let cur_color = *color;
                dialog
                    .primary_action(
                        widget::button::suggested(fl!("save"))
                            .on_press_maybe(complete_maybe.clone()),
                    )
                    .secondary_action(
                        widget::button::standard(fl!("cancel")).on_press(Message::DialogCancel),
                    )
                    .control(
                        widget::column::with_children([
                            widget::text_input("Tag name", name.as_str())
                                .id(self.dialog_text_input.clone())
                                .on_input(move |next_name| {
                                    Message::DialogUpdate(DialogPage::RenameTag {
                                        old_name: orig.clone(),
                                        name: next_name,
                                        color: cur_color,
                                    })
                                })
                                .on_submit_maybe(complete_maybe.map(|maybe| move |_| maybe.clone()))
                                .into(),
                            widget::row::with_children(swatches)
                                .align_y(Alignment::Center)
                                .spacing(8)
                                .into(),
                        ])
                        .spacing(12),
                    )
            }
            DialogPage::NewWorkspace { name, paths } => {
                let trimmed = name.trim();
                let complete_maybe = (!trimmed.is_empty()).then_some(Message::DialogComplete);
                let cur_paths = paths.clone();
                widget::dialog()
                    .title("New Workspace")
                    .primary_action(
                        widget::button::suggested("Create")
                            .on_press_maybe(complete_maybe.clone()),
                    )
                    .secondary_action(
                        widget::button::standard(fl!("cancel")).on_press(Message::DialogCancel),
                    )
                    .control(
                        widget::column::with_children([widget::text_input(
                            "Workspace name",
                            name.as_str(),
                        )
                        .id(self.dialog_text_input.clone())
                        .on_input(move |next_name| {
                            Message::DialogUpdate(DialogPage::NewWorkspace {
                                name: next_name,
                                paths: cur_paths.clone(),
                            })
                        })
                        .on_submit_maybe(complete_maybe.map(|maybe| move |_| maybe.clone()))
                        .into()])
                        .spacing(space_xxs),
                    )
            }
            DialogPage::RunContextAction { action, paths } => {
                let name = self
                    .config
                    .context_actions
                    .get(*action)
                    .map_or_else(|| fl!("context-action"), |preset| preset.name.clone());

                widget::dialog()
                    .title(fl!("context-action-confirm-title", name = name))
                    .body(fl!("context-action-confirm-warning", items = paths.len()))
                    .icon(icon::from_name("dialog-error").size(64))
                    .primary_action(
                        widget::button::suggested(fl!("run"))
                            .on_press(Message::DialogComplete)
                            .id(CONFIRM_CONTEXT_ACTION_BUTTON_ID.clone()),
                    )
                    .secondary_action(
                        widget::button::standard(fl!("cancel")).on_press(Message::DialogCancel),
                    )
            }
            DialogPage::OpenWith {
                path,
                mime,
                selected,
                store_opt,
                ..
            } => {
                let name = match path.file_name() {
                    Some(file_name) => file_name.to_str(),
                    None => path.as_os_str().to_str(),
                };

                let mut column = widget::list_column();
                let available_apps = self.get_apps_for_mime(mime);
                let item_height = 32.0;
                let mut displayed_default = false;
                let mut last_kind = MimeAppMatch::Exact;
                for (i, &(app, kind)) in available_apps.iter().enumerate() {
                    if kind != last_kind {
                        match kind {
                            MimeAppMatch::Related => {
                                column = column.add(widget::text::heading(fl!("related-apps")));
                            }
                            MimeAppMatch::Other => {
                                column = column.add(widget::text::heading(fl!("other-apps")));
                            }
                            _ => {}
                        }
                        last_kind = kind;
                    }
                    column = column.add(
                        widget::mouse_area(
                            widget::button::custom(
                                widget::row::with_children([
                                    icon(app.icon.clone()).size(32).into(),
                                    if app.is_default && !displayed_default {
                                        displayed_default = true;
                                        widget::text::body(fl!(
                                            "default-app",
                                            name = Some(app.name.as_str())
                                        ))
                                        .into()
                                    } else {
                                        widget::text::body(app.name.clone()).into()
                                    },
                                    widget::space::horizontal().into(),
                                    if *selected == i {
                                        icon::from_name("checkbox-checked-symbolic").size(16).into()
                                    } else {
                                        widget::space::horizontal()
                                            .width(Length::Fixed(16.0))
                                            .into()
                                    },
                                ])
                                .spacing(space_s)
                                .height(Length::Fixed(item_height))
                                .align_y(Alignment::Center),
                            )
                            .width(Length::Fill)
                            .class(theme::Button::MenuItem)
                            .force_enabled(true),
                        )
                        .on_press(Message::OpenWithSelection(i))
                        .on_double_press(Message::DialogComplete),
                    );
                }

                let mut dialog = widget::dialog()
                    .title(fl!("open-with-title", name = name))
                    .primary_action(
                        widget::button::suggested(fl!("open"))
                            .on_press(Message::DialogComplete)
                            .id(CONFIRM_OPEN_WITH_BUTTON_ID.clone()),
                    )
                    .secondary_action(
                        widget::button::standard(fl!("cancel")).on_press(Message::DialogCancel),
                    )
                    .control(widget::scrollable(column).height({
                        let max_size = self
                            .size
                            .map_or(480.0, |size| (size.height - 256.0).min(480.0));
                        // (32 (item_height) + 5.0 (custom button padding)) + (space_xxs (list item spacing) * 2)
                        let scrollable_height = available_apps.len() as f32
                            * f32::from(space_xxs).mul_add(2.0, item_height + 5.0);

                        if scrollable_height > max_size {
                            Length::Fixed(max_size)
                        } else {
                            Length::Shrink
                        }
                    }));

                if let Some(app) = store_opt {
                    dialog = dialog.tertiary_action(
                        widget::button::text(fl!("browse-store", store = app.name.as_str()))
                            .on_press(Message::OpenWithBrowse),
                    );
                }

                dialog
            }
            DialogPage::PermanentlyDelete { paths } => {
                let target = if paths.len() == 1 {
                    format!(
                        "\"{}\"",
                        paths[0].file_name().map_or_else(
                            || paths[0].to_string_lossy(),
                            std::ffi::OsStr::to_string_lossy
                        )
                    )
                } else {
                    fl!("selected-items", items = paths.len())
                };

                widget::dialog()
                    .title(fl!("permanently-delete-question"))
                    .primary_action(
                        widget::button::destructive(fl!("delete"))
                            .on_press(Message::DialogComplete)
                            .id(PERMANENT_DELETE_BUTTON_ID.clone()),
                    )
                    .secondary_action(
                        widget::button::standard(fl!("cancel")).on_press(Message::DialogCancel),
                    )
                    .control(widget::text(fl!(
                        "permanently-delete-warning",
                        target = target
                    )))
            }
            DialogPage::UninstallApp { name, error: None, .. } => widget::dialog()
                .title(fl!("uninstall-app-question", name = name.as_str()))
                .primary_action(
                    widget::button::destructive(fl!("uninstall-app"))
                        .on_press(Message::DialogComplete),
                )
                .secondary_action(
                    widget::button::standard(fl!("cancel")).on_press(Message::DialogCancel),
                )
                .control(widget::text(fl!("uninstall-app-warning", name = name.as_str()))),
            DialogPage::UninstallApp { name, error: Some(error), .. } => widget::dialog()
                .title(fl!("uninstall-app-failed", name = name.as_str()))
                .primary_action(
                    widget::button::standard(fl!("close")).on_press(Message::DialogCancel),
                )
                .control(widget::text(error.as_str())),
            DialogPage::DeleteTrash { items } => {
                let target = if items.len() == 1 {
                    format!("\"{}\"", items[0].name.to_string_lossy())
                } else {
                    fl!("selected-items", items = items.len())
                };

                widget::dialog()
                    .title(fl!("permanently-delete-question"))
                    .primary_action(
                        widget::button::destructive(fl!("delete"))
                            .on_press(Message::DialogComplete)
                            .id(DELETE_TRASH_BUTTON_ID.clone()),
                    )
                    .secondary_action(
                        widget::button::standard(fl!("cancel")).on_press(Message::DialogCancel),
                    )
                    .control(widget::text(fl!(
                        "permanently-delete-warning",
                        target = target
                    )))
            }
            DialogPage::RenameItem {
                from,
                parent,
                name,
                dir,
            } => {
                //TODO: combine logic with NewItem
                let mut dialog = widget::dialog().title(if *dir {
                    fl!("rename-folder")
                } else {
                    fl!("rename-file")
                });

                let complete_maybe = if name.is_empty() {
                    None
                } else if name == "." || name == ".." {
                    dialog = dialog.tertiary_action(widget::text::body(fl!(
                        "name-invalid",
                        filename = name.as_str()
                    )));
                    None
                } else if name.contains('/') {
                    dialog = dialog.tertiary_action(widget::text::body(fl!("name-no-slashes")));
                    None
                } else {
                    let path = parent.join(name);
                    if *from != path && path.exists() {
                        if path.is_dir() {
                            dialog = dialog
                                .tertiary_action(widget::text::body(fl!("folder-already-exists")));
                        } else {
                            dialog = dialog
                                .tertiary_action(widget::text::body(fl!("file-already-exists")));
                        }
                        None
                    } else {
                        if name.starts_with('.') {
                            dialog = dialog.tertiary_action(widget::text::body(fl!("name-hidden")));
                        }
                        Some(Message::DialogComplete)
                    }
                };

                dialog
                    .primary_action(
                        widget::button::suggested(fl!("rename-confirm"))
                            .on_press_maybe(complete_maybe.clone()),
                    )
                    .secondary_action(
                        widget::button::standard(fl!("cancel")).on_press(Message::DialogCancel),
                    )
                    .control(
                        widget::column::with_children([
                            widget::text::body(if *dir {
                                fl!("folder-name")
                            } else {
                                fl!("file-name")
                            })
                            .into(),
                            widget::text_input("", name.as_str())
                                .id(self.dialog_text_input.clone())
                                .double_click_select_delimiter('.')
                                .on_input(move |name| {
                                    Message::DialogUpdate(DialogPage::RenameItem {
                                        from: from.clone(),
                                        parent: parent.clone(),
                                        name,
                                        dir: *dir,
                                    })
                                })
                                .on_submit_maybe(complete_maybe.map(|maybe| move |_| maybe.clone()))
                                .into(),
                        ])
                        .spacing(space_xxs),
                    )
            }
            DialogPage::Replace {
                from,
                to,
                multiple,
                apply_to_all,
                conflict_count,
                tx,
            } => {
                let military_time = self.config.tab.military_time;
                let dialog = widget::dialog()
                    .title(fl!("replace-title", filename = to.name.as_str()))
                    .body(fl!("replace-warning-operation"))
                    .control(
                        to.replace_view(fl!("original-file"), military_time)
                            .map(|x| Message::TabMessage(None, x)),
                    )
                    .control(
                        from.replace_view(fl!("replace-with"), military_time)
                            .map(|x| Message::TabMessage(None, x)),
                    )
                    .primary_action(
                        widget::button::suggested(fl!("replace"))
                            .on_press(Message::ReplaceResult(ReplaceResult::Replace(
                                *apply_to_all,
                            )))
                            .id(REPLACE_BUTTON_ID.clone()),
                    );
                if *multiple {
                    dialog
                        .control(
                            widget::checkbox(*apply_to_all)
                                .label(format!("{} ({})", fl!("apply-to-all"), *conflict_count))
                                .on_toggle(|apply_to_all| {
                                    Message::DialogUpdate(DialogPage::Replace {
                                        from: from.clone(),
                                        to: to.clone(),
                                        multiple: *multiple,
                                        apply_to_all,
                                        conflict_count: *conflict_count,
                                        tx: tx.clone(),
                                    })
                                }),
                        )
                        .secondary_action(
                            widget::button::standard(fl!("skip")).on_press(Message::ReplaceResult(
                                ReplaceResult::Skip(*apply_to_all),
                            )),
                        )
                        .tertiary_action(
                            widget::button::text(fl!("cancel"))
                                .on_press(Message::ReplaceResult(ReplaceResult::Cancel)),
                        )
                } else {
                    dialog
                        .secondary_action(
                            widget::button::standard(fl!("cancel"))
                                .on_press(Message::ReplaceResult(ReplaceResult::Cancel)),
                        )
                        .tertiary_action(
                            widget::button::text(fl!("keep-both"))
                                .on_press(Message::ReplaceResult(ReplaceResult::KeepBoth)),
                        )
                }
            }
            DialogPage::SetExecutableAndLaunch { path } => {
                let name = match path.file_name() {
                    Some(file_name) => file_name.to_str(),
                    None => path.as_os_str().to_str(),
                };
                widget::dialog()
                    .title(fl!("set-executable-and-launch"))
                    .primary_action(
                        widget::button::text(fl!("set-and-launch"))
                            .class(theme::Button::Suggested)
                            .on_press(Message::DialogComplete)
                            .id(SET_EXECUTABLE_AND_LAUNCH_CONFIRM_BUTTON_ID.clone()),
                    )
                    .secondary_action(
                        widget::button::text(fl!("cancel"))
                            .class(theme::Button::Standard)
                            .on_press(Message::DialogCancel),
                    )
                    .control(widget::text::text(fl!(
                        "set-executable-and-launch-description",
                        name = name
                    )))
            }
            DialogPage::FavoritePathError { path, .. } => widget::dialog()
                .title(fl!("favorite-path-error"))
                .body(fl!(
                    "favorite-path-error-description",
                    path = path.as_os_str().to_str()
                ))
                .icon(icon::from_name("dialog-error").size(64))
                .primary_action(
                    widget::button::destructive(fl!("remove"))
                        .on_press(Message::DialogComplete)
                        .id(FAVORITE_PATH_ERROR_REMOVE_BUTTON_ID.clone()),
                )
                .secondary_action(
                    widget::button::standard(fl!("keep")).on_press(Message::DialogCancel),
                ),
            DialogPage::AiSummary { path, status } => {
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .to_string();
                let body: Element<Message> = match status {
                    AiSummaryStatus::Loading => widget::column::with_children(vec![
                        widget::text::body(fl!("ai-summarizing")).into(),
                    ])
                    .spacing(space_xxs)
                    .into(),
                    AiSummaryStatus::Ready(text) => {
                        widget::scrollable(widget::text::body(text.clone()).width(Length::Fill))
                            .height(Length::Fixed(320.0))
                            .into()
                    }
                    AiSummaryStatus::Error(err) => widget::column::with_children(vec![
                        widget::text::body(fl!("ai-summary-error")).into(),
                        widget::text::body(err.clone()).into(),
                    ])
                    .spacing(space_xxs)
                    .into(),
                };
                widget::dialog()
                    .title(fl!("ai-summary-title", name = name))
                    .icon(icon::from_name("dialog-information").size(48))
                    .primary_action(
                        widget::button::suggested(fl!("close")).on_press(Message::DialogCancel),
                    )
                    .control(body)
            }
            DialogPage::AiExplain { path, status } => {
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .to_string();
                let body: Element<Message> = match status {
                    AiSummaryStatus::Loading => widget::column::with_children(vec![
                        widget::text::body(fl!("ai-explaining")).into(),
                    ])
                    .spacing(space_xxs)
                    .into(),
                    AiSummaryStatus::Ready(text) => {
                        widget::scrollable(widget::text::body(text.clone()).width(Length::Fill))
                            .height(Length::Fixed(320.0))
                            .into()
                    }
                    AiSummaryStatus::Error(err) => widget::column::with_children(vec![
                        widget::text::body(fl!("ai-explain-error")).into(),
                        widget::text::body(err.clone()).into(),
                    ])
                    .spacing(space_xxs)
                    .into(),
                };
                widget::dialog()
                    .title(fl!("ai-explain-title", name = name))
                    .icon(icon::from_name("dialog-information").size(48))
                    .primary_action(
                        widget::button::suggested(fl!("close")).on_press(Message::DialogCancel),
                    )
                    .control(body)
            }
            DialogPage::AiRewrite {
                path,
                instruction,
                stage,
            } => {
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .to_string();
                match stage {
                    AiRewriteStage::Editing => {
                        let complete_maybe = if instruction.trim().is_empty() {
                            None
                        } else {
                            Some(Message::AiRewriteSubmit)
                        };
                        widget::dialog()
                            .title(fl!("ai-rewrite-title", name = name))
                            .icon(icon::from_name("dialog-information").size(48))
                            .control(
                                widget::column::with_children([
                                    widget::text::body(fl!("ai-rewrite-instruction")).into(),
                                    widget::text_input(
                                        fl!("ai-rewrite-placeholder"),
                                        instruction.as_str(),
                                    )
                                    .id(self.dialog_text_input.clone())
                                    .on_input(Message::AiRewriteInput)
                                    .on_submit_maybe(
                                        complete_maybe.clone().map(|m| move |_| m.clone()),
                                    )
                                    .into(),
                                ])
                                .spacing(space_xxs),
                            )
                            .primary_action(
                                widget::button::suggested(fl!("ai-rewrite-submit"))
                                    .on_press_maybe(complete_maybe),
                            )
                            .secondary_action(
                                widget::button::standard(fl!("cancel"))
                                    .on_press(Message::DialogCancel),
                            )
                    }
                    AiRewriteStage::Loading => widget::dialog()
                        .title(fl!("ai-rewrite-title", name = name))
                        .icon(icon::from_name("dialog-information").size(48))
                        .control(widget::text::body(fl!("ai-rewriting")))
                        .primary_action(
                            widget::button::standard(fl!("cancel")).on_press(Message::DialogCancel),
                        ),
                    AiRewriteStage::Ready(text) => widget::dialog()
                        .title(fl!("ai-rewrite-title", name = name))
                        .icon(icon::from_name("dialog-information").size(48))
                        .control(
                            widget::scrollable(
                                widget::text::body(text.clone()).width(Length::Fill),
                            )
                            .height(Length::Fixed(320.0)),
                        )
                        .primary_action(
                            widget::button::suggested(fl!("ai-rewrite-copy"))
                                .on_press(Message::AiRewriteCopy),
                        )
                        .secondary_action(
                            widget::button::standard(fl!("close")).on_press(Message::DialogCancel),
                        ),
                    AiRewriteStage::Error(err) => widget::dialog()
                        .title(fl!("ai-rewrite-title", name = name))
                        .icon(icon::from_name("dialog-error").size(48))
                        .control(
                            widget::column::with_children(vec![
                                widget::text::body(fl!("ai-rewrite-error")).into(),
                                widget::text::body(err.clone()).into(),
                            ])
                            .spacing(space_xxs),
                        )
                        .primary_action(
                            widget::button::suggested(fl!("close")).on_press(Message::DialogCancel),
                        ),
                }
            }
        };
        Some(dialog.into())
    }

    fn footer(&self) -> Option<Element<'_, Message>> {
        let has_ops = !self.progress_operations.is_empty();
        if !has_ops {
            return None;
        }
        let path_bar: Option<Element<'_, Message>> = None;
        let status_bar: Option<Element<'_, Message>> = None;

        let cosmic_theme::Spacing {
            space_xs, space_s, ..
        } = theme::spacing();

        let mut rows: Vec<Element<'_, Message>> = Vec::new();

        if has_ops {
            let mut title = String::new();
            let mut total_progress = 0.0;
            let mut count = 0;
            let mut all_paused = true;
            for (op, controller) in self.pending_operations.values() {
                if !controller.is_paused() {
                    all_paused = false;
                }
                if op.show_progress_notification() {
                    let progress = controller.progress();
                    if title.is_empty() {
                        title = op.pending_text(progress, controller.state());
                    }
                    total_progress += progress;
                    count += 1;
                }
            }
            let running = count;
            // Adjust the progress bar so it does not jump around when operations finish
            for id in &self.progress_operations {
                if self.complete_operations.contains_key(id) {
                    total_progress += 1.0;
                    count += 1;
                }
            }
            let finished = count - running;
            total_progress /= count as f32;
            if running >= 1 && (running > 1 || finished > 0) {
                if finished > 0 {
                    title = fl!(
                        "operations-running-finished",
                        running = running,
                        finished = finished,
                        percent = ((total_progress * 100.0) as i32)
                    );
                } else {
                    title = fl!(
                        "operations-running",
                        running = running,
                        percent = ((total_progress * 100.0) as i32)
                    );
                }
            }

            //TODO: get height from theme?
            let progress_bar_height = Length::Fixed(4.0);
            let progress_bar = widget::determinate_linear(total_progress)
                .width(Length::Fill)
                .girth(progress_bar_height);

            rows.push(
                widget::row::with_children([
                    progress_bar.into(),
                    if all_paused {
                        widget::tooltip(
                            widget::button::icon(icon::from_name("media-playback-start-symbolic"))
                                .on_press(Message::PendingPauseAll(false))
                                .padding(8),
                            widget::text::body(fl!("resume")),
                            widget::tooltip::Position::Top,
                        )
                        .into()
                    } else {
                        widget::tooltip(
                            widget::button::icon(icon::from_name("media-playback-pause-symbolic"))
                                .on_press(Message::PendingPauseAll(true))
                                .padding(8),
                            widget::text::body(fl!("pause")),
                            widget::tooltip::Position::Top,
                        )
                        .into()
                    },
                    widget::tooltip(
                        widget::button::icon(icon::from_name("window-close-symbolic"))
                            .on_press(Message::PendingCancelAll)
                            .padding(8),
                        widget::text::body(fl!("cancel")),
                        widget::tooltip::Position::Top,
                    )
                    .into(),
                ])
                .align_y(Alignment::Center)
                .into(),
            );
            rows.push(widget::text::body(title).into());
            rows.push(widget::space::vertical().height(space_s).into());
            rows.push(
                widget::row::with_children([
                    widget::button::link(fl!("details"))
                        .on_press(Message::ToggleContextPage(ContextPage::EditHistory))
                        .padding(0)
                        .trailing_icon(true)
                        .into(),
                    widget::space::horizontal().into(),
                    widget::button::standard(fl!("dismiss"))
                        .on_press(Message::PendingDismiss)
                        .into(),
                ])
                .align_y(Alignment::Center)
                .into(),
            );
        } else {
            if let Some(bar) = path_bar {
                rows.push(bar);
            }
            if let Some(bar) = status_bar {
                rows.push(bar);
            }
        }

        let container = widget::layer_container(widget::column::with_children(rows))
            .padding([8, space_xs])
            .layer(cosmic_theme::Layer::Primary)
            .class(theme::Container::custom(crate::glass::toolbar));

        // Yu OS Glass: brand-blue translucent hairline above the footer status/path bar.
        let hairline = cosmic::iced::widget::rule::horizontal(1).class(theme::Rule::Custom(
            Box::new(|theme| cosmic::iced::widget::rule::Style {
                color: {
                    let mut c = theme.cosmic().accent_color();
                    c.alpha = 0.20;
                    c.into()
                },
                radius: 0.0.into(),
                fill_mode: cosmic::iced::widget::rule::FillMode::Full,
                snap: true,
            }),
        ));

        Some(
            widget::column::with_children([hairline.into(), container.into()])
                .width(Length::Fill)
                .into(),
        )
    }

    fn header_start(&self) -> Vec<Element<'_, Self::Message>> {
        Vec::new()
    }

    fn header_end(&self) -> Vec<Element<'_, Self::Message>> {
        Vec::new()
    }

    /// Creates a view after each update.
    fn view(&self) -> Element<'_, Self::Message> {
        let cosmic_theme::Spacing {
            space_xxs, space_s, ..
        } = theme::spacing();

        let mut main_pane = widget::column::with_capacity(6)
            .width(Length::Fill)
            .height(Length::Fill);

        // 1. Unified Top Toolbar
        main_pane = main_pane.push(self.finder_toolbar());

        if self.tab_model.len() > 1 {
            main_pane = main_pane.push(
                widget::container(
                    widget::tab_bar::horizontal(&self.tab_model)
                        .button_height(28)
                        .button_spacing(space_xxs)
                        .enable_tab_drag(String::from("x-yuos-files/tab-dnd"))
                        .on_reorder(Message::ReorderTab)
                        .tab_drag_threshold(25.)
                        .on_activate(Message::TabActivate)
                        .on_close(|entity| Message::TabClose(Some(entity)))
                        .on_dnd_enter(Message::DndEnterTab)
                        .on_dnd_leave(|_| Message::DndExitTab)
                        .on_dnd_drop(|entity, data, action| {
                            Message::DndDropTab(entity, data, action)
                        })
                        .drag_id(self.tab_drag_id),
                )
                .class(theme::Container::custom(crate::glass::tab_strip))
                .width(Length::Fill)
                .padding([0, space_s]),
            );
        }

        // 2. Secondary Compact Action Strip
        main_pane = main_pane.push(self.finder_action_strip());

        // 3. Edge-to-Edge Content Area + Optional Right-Side AI Drawer
        let entity = self.tab_model.active();
        if let Some(tab) = self.tab_model.data::<Tab>(entity) {
            let files: Element<'_, Self::Message> = tab
                .view(
                    &self.modifiers,
                    self.clipboard_has_content(),
                    &self.config.context_actions,
                )
                .map(move |message| Message::TabMessage(Some(entity), message));

            let mut split_row = widget::row::with_capacity(2)
                .width(Length::Fill)
                .height(Length::Fill)
                .push(files);
            if self.ai_drawer_open {
                split_row = split_row.push(self.finder_ai_drawer());
            }
            main_pane = main_pane.push(split_row);
        }

        // 4. Single Compact Bottom Status & Breadcrumb Bar
        main_pane = main_pane.push(self.finder_bottom_bar());

        // The toaster is added on top of an empty element to ensure that it does not override context menus
        main_pane = main_pane.push(widget::toaster(&self.toasts, widget::space::horizontal()));

        let root: Element<'_, Self::Message> =
            if matches!(self.mode, Mode::App) && self.core.nav_bar_active() {
                widget::row::with_children([self.finder_sidebar(), main_pane.into()])
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into()
            } else {
                main_pane.into()
            };

        let mut pop = widget::popover(root);
        if let Some((ref tag_name, point)) = self.sidebar_tag_menu {
            pop = pop
                .popup(self.sidebar_tag_popover(tag_name))
                .position(widget::popover::Position::Point(point));
        }
        pop.into()
    }

    fn view_window(&self, id: WindowId) -> Element<'_, Self::Message> {
        let content = match self.windows.get(&id) {
            Some(window) => match &window.kind {
                WindowKind::ContextMenu(entity, id) => match self.tab_model.data::<Tab>(*entity) {
                    Some(tab) => {
                        return widget::autosize::autosize(
                            menu::context_menu(
                                tab,
                                &window.modifiers,
                                self.clipboard_has_content(),
                                &self.config.context_actions,
                            )
                            .map(|x| Message::TabMessage(Some(*entity), x)),
                            id.clone(),
                        )
                        .into();
                    }
                    None => widget::text("Unknown tab ID").into(),
                },
                WindowKind::Desktop(entity) => {
                    let mut tab_column = widget::column::with_capacity(3);

                    let tab_view = match self.tab_model.data::<Tab>(*entity) {
                        Some(tab) => tab
                            .view(
                                &window.modifiers,
                                self.clipboard_has_content(),
                                &self.config.context_actions,
                            )
                            .map(move |message| Message::TabMessage(Some(*entity), message)),
                        None => widget::space::vertical().into(),
                    };

                    tab_column = tab_column.push(tab_view);

                    // The toaster is added on top of an empty element to ensure that it does not override context menus
                    tab_column =
                        tab_column.push(widget::toaster(&self.toasts, widget::space::horizontal()));
                    return if let Some(margin) = self.margin.get(&id) {
                        if margin.0 >= 0. || margin.2 >= 0. {
                            tab_column = widget::column::with_children([
                                space::vertical().height(margin.0).into(),
                                tab_column.into(),
                                space::vertical().height(margin.2).into(),
                            ]);
                        }
                        if margin.1 >= 0. || margin.3 >= 0. {
                            Element::from(widget::row::with_children([
                                space::horizontal().width(margin.1).into(),
                                tab_column.into(),
                                space::horizontal().width(margin.3).into(),
                            ]))
                        } else {
                            tab_column.into()
                        }
                    } else {
                        tab_column.into()
                    };
                }
                WindowKind::DesktopViewOptions => self.desktop_view_options(),
                WindowKind::Dialogs(id) => match self.dialog() {
                    Some(element) => return widget::autosize::autosize(element, id.clone()).into(),
                    None => widget::space::horizontal().into(),
                },
                WindowKind::Preview(entity_opt, kind) => self
                    .preview(entity_opt, kind, false)
                    .map(|x| Message::TabMessage(*entity_opt, x)),
                WindowKind::FileDialog(..) => match &self.file_dialog_opt {
                    Some(dialog) => return dialog.view(id),
                    None => widget::text("Unknown window ID").into(),
                },
            },
            None => {
                //TODO: distinct views per monitor in desktop mode
                return self.view_main().map(|message| match message {
                    cosmic::Action::App(app) => app,
                    cosmic::Action::Cosmic(cosmic) => Message::Cosmic(cosmic),
                    cosmic::Action::None => Message::None,
                });
            }
        };

        widget::container(widget::id_container(
            widget::scrollable(content),
            widget::Id::new("main container for files"),
        ))
        .width(Length::Fill)
        .height(Length::Fill)
        .class(theme::Container::WindowBackground)
        .into()
    }

    fn system_theme_update(
        &mut self,
        _keys: &[&'static str],
        _new_theme: &cosmic::cosmic_theme::Theme,
    ) -> Task<Self::Message> {
        self.update(Message::SystemThemeModeChange)
    }

    fn subscription(&self) -> Subscription<Self::Message> {
        struct WatcherSubscription;
        struct TrashWatcherSubscription;
        struct TimeSubscription;
        #[cfg(all(
            not(feature = "desktop-applet"),
            not(target_os = "ios"),
            not(target_os = "android")
        ))]
        struct RecentsWatcherSubscription;

        let mut subscriptions = vec![
            //TODO: filter more events by window id
            event::listen_with(|event, status, window_id| match event {
                Event::Mouse(mouse::Event::ButtonPressed(button)) => match status {
                    event::Status::Ignored => Some(Message::Mouse(window_id, button)),
                    event::Status::Captured => None,
                },
                Event::Keyboard(KeyEvent::KeyPressed {
                    key,
                    modifiers,
                    text,
                    ..
                }) => match status {
                    event::Status::Ignored => Some(Message::Key(window_id, modifiers, key, text)),
                    event::Status::Captured => None,
                },
                Event::Keyboard(KeyEvent::ModifiersChanged(modifiers)) => {
                    Some(Message::ModifiersChanged(window_id, modifiers))
                }
                #[cfg(all(feature = "wayland", feature = "desktop-applet"))]
                Event::Window(WindowEvent::Focused) => Some(Message::Focused(window_id)),
                #[cfg(not(all(feature = "wayland", feature = "desktop-applet")))]
                Event::Window(WindowEvent::Focused) => Some(Message::CheckClipboard),
                Event::Window(WindowEvent::CloseRequested) => Some(Message::WindowCloseRequested(window_id)),
                Event::Window(WindowEvent::Opened { position: _, size }) => {
                    Some(Message::Size(window_id, size))
                }
                Event::Window(WindowEvent::Resized(s)) => Some(Message::Size(window_id, s)),
                #[cfg(all(feature = "wayland", feature = "desktop-applet"))]
                Event::PlatformSpecific(event::PlatformSpecific::Wayland(wayland_event)) => {
                    match wayland_event {
                        WaylandEvent::Output(output_event, output) => {
                            Some(Message::OutputEvent(output_event, output))
                        }
                        #[cfg(feature = "desktop")]
                        WaylandEvent::OverlapNotify(event, ..) => {
                            Some(Message::Overlap(window_id, event))
                        }
                        _ => None,
                    }
                }
                _ => None,
            }),
            if self.active_splitter.is_some() {
                event::listen_with(|event, _status, _window_id| match event {
                    Event::Mouse(mouse::Event::CursorMoved { position }) => {
                        Some(Message::SplitterMove(position.x))
                    }
                    Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                        Some(Message::SplitterRelease)
                    }
                    _ => None,
                })
            } else {
                Subscription::none()
            },
            Config::subscription().map(|update| {
                if !update.errors.is_empty() {
                    log::info!(
                        "errors loading config {:?}: {:?}",
                        update.keys,
                        update.errors
                    );
                }
                Message::Config(update.config)
            }),
            cosmic_config::config_subscription::<_, TimeConfig>(
                TypeId::of::<TimeSubscription>(),
                TIME_CONFIG_ID.into(),
                1,
            )
            .map(|update| {
                if !update.errors.is_empty() {
                    log::info!(
                        "errors loading time config {:?}: {:?}",
                        update.keys,
                        update.errors
                    );
                }
                Message::TimeConfigChange(update.config)
            }),
            Subscription::run_with(TypeId::of::<WatcherSubscription>(), |_| {
                stream::channel(
                    100,
                    |mut output: futures::channel::mpsc::Sender<Message>| async move {
                        let watcher_res = {
                            let mut output = output.clone();
                            new_debouncer(
                                time::Duration::from_millis(250),
                                Some(time::Duration::from_millis(250)),
                                move |events_res: notify_debouncer_full::DebounceEventResult| {
                                    match events_res {
                                        Ok(mut events) => {
                                            log::debug!("{events:?}");

                                            events.retain(|event| {
                                            match &event.kind {
                                                notify::EventKind::Access(_) => {
                                                    // Data not mutated
                                                    false
                                                }
                                                notify::EventKind::Modify(
                                                    notify::event::ModifyKind::Metadata(e),
                                                ) if (*e != notify::event::MetadataKind::Any
                                                    && *e
                                                        != notify::event::MetadataKind::WriteTime) =>
                                                {
                                                    // Data not mutated nor modify time changed
                                                    false
                                                }
                                                _ => true
                                            }
                                        });

                                            if !events.is_empty() {
                                                match futures::executor::block_on(async {
                                                    output.send(Message::NotifyEvents(events)).await
                                                }) {
                                                    Ok(()) => {}
                                                    Err(err) => {
                                                        log::warn!(
                                                            "failed to send notify events: {err:?}"
                                                        );
                                                    }
                                                }
                                            }
                                        }
                                        Err(err) => {
                                            log::warn!("failed to watch files: {err:?}");
                                        }
                                    }
                                },
                            )
                        };

                        match watcher_res {
                            Ok(watcher) => {
                                match output
                                    .send(Message::NotifyWatcher(WatcherWrapper {
                                        watcher_opt: Some(watcher),
                                    }))
                                    .await
                                {
                                    Ok(()) => {}
                                    Err(err) => {
                                        log::warn!("failed to send notify watcher: {err:?}");
                                    }
                                }
                            }
                            Err(err) => {
                                log::warn!("failed to create file watcher: {err:?}");
                            }
                        }

                        std::future::pending().await
                    },
                )
            }),
            Subscription::run_with(TypeId::of::<TrashWatcherSubscription>(), |_| {
                stream::channel(
                    1,
                    |mut output: futures::channel::mpsc::Sender<Message>| async move {
                        let watcher_res = new_debouncer(
                            time::Duration::from_millis(250),
                            Some(time::Duration::from_millis(250)),
                            move |event_res: notify_debouncer_full::DebounceEventResult| {
                                match event_res {
                                    Ok(events) => {
                                        // Rescan on any event. We don't need to evaluate each event
                                        // because as long as the trash changed in any way we need to
                                        // rescan.
                                        let should_rescan =
                                            events.iter().any(|event| !event.kind.is_access());

                                        if should_rescan
                                            && let Err(e) = futures::executor::block_on(async {
                                                output.send(Message::RescanTrash).await
                                            })
                                        {
                                            log::warn!(
                                                "trash needs to be rescanned but sending message failed: {e:?}"
                                            );
                                        }
                                    }
                                    Err(e) => {
                                        log::warn!("failed to watch trash bin for changes: {e:?}");
                                    }
                                }
                            },
                        );

                        match (watcher_res, Trash::folders()) {
                            (Ok(mut watcher), Ok(trash_bins)) => {
                                // Watch the "bins" themselves as well as the files folder where
                                // trashed items are placed. This allows us to avoid recursively
                                // watching the trash which is slow but also properly get events.
                                let trash_paths = trash_bins
                                    .into_iter()
                                    .flat_map(|path| [path.join("files"), path]);
                                for path in trash_paths {
                                    if let Err(e) =
                                        watcher.watch(&path, notify::RecursiveMode::NonRecursive)
                                    {
                                        log::warn!(
                                            "failed to add trash bin `{}` to watcher: {e:?}",
                                            path.display()
                                        );
                                    }
                                }

                                // Don't drop the watcher
                                std::future::pending().await
                            }
                            (Err(e), _) => {
                                log::warn!("failed to create new watcher for trash bin: {e:?}");
                            }
                            (_, Err(e)) => {
                                log::warn!("could not find any valid trash bins to watch: {e:?}");
                            }
                        }

                        std::future::pending().await
                    },
                )
            }),
            #[cfg(all(
                not(feature = "desktop-applet"),
                not(target_os = "ios"),
                not(target_os = "android")
            ))]
            Subscription::run_with(TypeId::of::<RecentsWatcherSubscription>(), |_| {
                stream::channel(
                    1,
                    |mut output: futures::channel::mpsc::Sender<Message>| async move {
                        let Some(recents_path) = recently_used_xbel::dir() else {
                            log::warn!(
                                "failed to watch recents changes: .recently_used.xbel does not exist"
                            );
                            return std::future::pending().await;
                        };

                        let watcher_res = new_debouncer(
                            time::Duration::from_millis(250),
                            Some(time::Duration::from_millis(250)),
                            move |event_res: notify_debouncer_full::DebounceEventResult| {
                                match event_res {
                                    Ok(events) => {
                                        // Programs differ in how they modify the recents file so the
                                        // rescan is triggered on any event but access.
                                        if events.iter().any(|event| {
                                            let kind = event.kind;
                                            kind.is_create()
                                                || kind.is_modify()
                                                || kind.is_remove()
                                                || kind.is_other()
                                        }) && let Err(e) = futures::executor::block_on(async {
                                            output.send(Message::RescanRecents).await
                                        }) {
                                            log::warn!(
                                                "open recents tabs need to be updated but sending message failed: {e:?}"
                                            );
                                        }
                                    }
                                    Err(e) => {
                                        log::warn!(
                                            "failed to watch recents file for changes: {e:?}"
                                        )
                                    }
                                }
                            },
                        );

                        match watcher_res {
                            Ok(mut watcher) => {
                                if let Err(e) = watcher
                                    .watch(&recents_path, notify::RecursiveMode::NonRecursive)
                                {
                                    log::warn!(
                                        "failed to add recents file `{}` to watcher: {}",
                                        recents_path.display(),
                                        e
                                    );
                                }

                                // Don't drop the watcher.
                                std::future::pending::<()>().await;
                            }
                            Err(e) => {
                                log::warn!("failed to create new watcher for recents file: {e:?}")
                            }
                        }

                        std::future::pending().await
                    },
                )
            }),
        ];

        if let Some(scroll_speed) = self.auto_scroll_speed {
            subscriptions.push(
                iced::time::every(time::Duration::from_millis(10))
                    .with(scroll_speed)
                    .map(|(scroll_speed, _)| Message::ScrollTab(scroll_speed)),
            );
        }

        if self.home_dashboard_active() {
            subscriptions.push(
                iced::time::every(Duration::from_secs(30)).map(|_| Message::HomeDashboardRefresh),
            );
        }

        subscriptions.extend(MOUNTERS.iter().map(|(key, mounter)| {
            mounter
                .subscription()
                .with(*key)
                .map(|(key, mounter_message)| match mounter_message {
                    MounterMessage::Items(items) => Message::MounterItems(key, items),
                    MounterMessage::MountResult(item, res) => Message::MountResult(key, item, res),
                    MounterMessage::NetworkAuth(uri, auth, auth_tx) => {
                        Message::NetworkAuth(key, uri, auth, auth_tx)
                    }
                    MounterMessage::NetworkResult(uri, res) => {
                        Message::NetworkResult(key, uri, res)
                    }
                })
        }));

        if !self.pending_operations.is_empty() {
            //TODO: inhibit suspend/shutdown?

            if self.core.main_window_id().is_some() {
                // Force refresh the UI every 100ms while an operation is active.
                if self
                    .pending_operations
                    .values()
                    .any(|(_, controller)| !controller.is_paused())
                {
                    subscriptions.push(
                        cosmic::iced::time::every(Duration::from_millis(100))
                            .map(|_| Message::None),
                    );
                }
            } else {
                // Handle notification when window is closed and operations are in progress
                #[cfg(feature = "notify")]
                {
                    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
                    struct NotificationSubscription;
                    subscriptions.push(Subscription::run_with(
                        TypeId::of::<NotificationSubscription>(),
                        |_| {
                            stream::channel(
                                1,
                                move |mut msg_tx: futures::channel::mpsc::Sender<_>| async move {
                                    tokio::task::spawn_blocking(move || {
                                        match notify_rust::Notification::new()
                                            .summary(&fl!("notification-in-progress"))
                                            .timeout(notify_rust::Timeout::Never)
                                            .show()
                                        {
                                            Ok(notification) => {
                                                let _ = futures::executor::block_on(async {
                                                    msg_tx
                                                        .send(Message::Notification(Arc::new(
                                                            Mutex::new(notification),
                                                        )))
                                                        .await
                                                });
                                            }
                                            Err(err) => {
                                                log::warn!("failed to create notification: {err}");
                                            }
                                        }
                                    })
                                    .await
                                    .unwrap();

                                    std::future::pending().await
                                },
                            )
                        },
                    ));
                }
            }
        }

        let mut selected_previews = Vec::new();
        match self.mode {
            Mode::App => {
                if self.core.window.show_context
                    && let ContextPage::Preview(entity_opt, PreviewKind::Selected) =
                        self.context_page
                {
                    selected_previews
                        .push(Some(entity_opt.unwrap_or_else(|| self.tab_model.active())));
                }
            }
            Mode::Desktop => {
                for window_kind in self.windows.values().map(|window| &window.kind) {
                    if let WindowKind::Preview(entity_opt, _) = window_kind {
                        selected_previews
                            .push(Some(entity_opt.unwrap_or_else(|| self.tab_model.active())));
                    }
                }
            }
        }

        subscriptions.extend(self.tab_model.iter().filter_map(|entity| {
            let tab = self.tab_model.data::<Tab>(entity)?;
            Some(
                tab.subscription(
                    selected_previews
                        .iter()
                        .any(|preview| preview.as_ref() == Some(entity).as_ref()),
                )
                .with(entity)
                .map(|(entity, tab_msg)| Message::TabMessage(Some(entity), tab_msg)),
            )
        }));

        Subscription::batch(subscriptions)
    }
}

// Utilities to build a temporary file hierarchy for tests.
//
// Ideally, tests would use the cap-std crate which limits path traversal.
#[cfg(test)]
pub(crate) mod test_utils {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/test/unit/app/test_utils.rs"
    ));
}
