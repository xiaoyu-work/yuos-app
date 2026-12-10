// SPDX-License-Identifier: GPL-3.0-only

use crate::backend::{self, Account, Folder, FullMessage, MessageSummary, OAuthStatuses};
use crate::glass;
use cosmic::app::{Core, Task};
use cosmic::iced::alignment::{Horizontal, Vertical};
use cosmic::iced::core::text::{Ellipsize, EllipsizeHeightLimit};
use cosmic::iced::keyboard::{Event as KeyEvent, Key};
use cosmic::iced::widget::{
    Column, column, container, mouse_area, row, scrollable, stack, text_editor,
};
use cosmic::iced::{Alignment, Event, Length, Padding, Subscription, event, window};
use cosmic::widget::space::{horizontal as horizontal_space, vertical as vertical_space};
use cosmic::widget::{button, dropdown, icon, text, text_input};
use cosmic::{Application, ApplicationExt, Apply, Element, action, font, theme};

const APP_ICON_SVG: &[u8] = include_bytes!("../data/com.yuos.Mail.svg");
const WINDOW_MINIMIZE_SVG: &[u8] = include_bytes!("../res/icons/window-minimize-symbolic.svg");
const WINDOW_MAXIMIZE_SVG: &[u8] = include_bytes!("../res/icons/window-maximize-symbolic.svg");
const WINDOW_RESTORE_SVG: &[u8] = include_bytes!("../res/icons/window-restore-symbolic.svg");
const WINDOW_CLOSE_SVG: &[u8] = include_bytes!("../res/icons/window-close-symbolic.svg");

// Crisp 24x24 Lucide-style symbolic SVGs so every icon renders razor-sharp at any HiDPI scale.
const ICON_INBOX: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="22 12 16 12 14 15 10 15 8 12 2 12"/><path d="M5.45 5.11 2 12v6a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-6l-3.45-6.89A2 2 0 0 0 16.76 4H7.24a2 2 0 0 0-1.79 1.11z"/></svg>"#;
const ICON_DRAFTS: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 20h9"/><path d="M16.5 3.5a2.12 2.12 0 0 1 3 3L7 19l-4 1 1-4Z"/></svg>"#;
const ICON_SENT: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m22 2-7 20-4-9-9-4Z"/><path d="M22 2 11 13"/></svg>"#;
const ICON_ARCHIVE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect width="20" height="5" x="2" y="3" rx="1"/><path d="M4 8v11a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8"/><path d="M10 12h4"/></svg>"#;
const ICON_TRASH: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 6h18"/><path d="M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6"/><path d="M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2"/></svg>"#;
const ICON_FOLDER: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4 20h16a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.93a2 2 0 0 1-1.66-.9l-.82-1.2A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13c0 1.1.9 2 2 2Z"/></svg>"#;
const ICON_PLUS: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M5 12h14"/><path d="M12 5v14"/></svg>"#;
const ICON_REFRESH: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12a9 9 0 1 1-9-9c2.52 0 4.93 1 6.74 2.74L21 8"/><path d="M21 3v5h-5"/></svg>"#;
const ICON_FILTER: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><path d="M8 12h8"/><path d="M10 16h4"/><path d="M7 8h10"/></svg>"#;
const ICON_REPLY: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="9 17 4 12 9 7"/><path d="M20 18v-2a4 4 0 0 0-4-4H4"/></svg>"#;
const ICON_FORWARD: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="15 17 20 12 15 7"/><path d="M4 18v-2a4 4 0 0 1 4-4h12"/></svg>"#;
const ICON_AI: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m12 3-1.9 5.8a2 2 0 0 1-1.3 1.3L3 12l5.8 1.9a2 2 0 0 1 1.3 1.3L12 21l1.9-5.8a2 2 0 0 1 1.3-1.3L21 12l-5.8-1.9a2 2 0 0 1-1.3-1.3Z"/></svg>"#;

const AI_STYLES: [&str; 3] = ["Formal", "Casual", "Short"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provider {
    Google,
    Outlook,
    ICloud,
    Qq,
    NetEase163,
    Imap,
}

impl Provider {
    fn title(self) -> &'static str {
        match self {
            Self::Google => "Google",
            Self::Outlook => "Outlook",
            Self::ICloud => "iCloud",
            Self::Qq => "QQ Mail",
            Self::NetEase163 => "163 Mail",
            Self::Imap => "IMAP",
        }
    }

    fn subtitle(self) -> &'static str {
        match self {
            Self::Google => "Gmail",
            Self::Outlook => "Microsoft 365",
            Self::ICloud => "iCloud Mail",
            Self::Qq => "qq.com",
            Self::NetEase163 => "163.com",
            Self::Imap => "Custom",
        }
    }

    fn default_endpoints(self) -> (&'static str, &'static str) {
        match self {
            Self::Google => ("imap.gmail.com:993", "smtp.gmail.com:587"),
            Self::Outlook => ("outlook.office365.com:993", "smtp.office365.com:587"),
            Self::ICloud => ("imap.mail.me.com:993", "smtp.mail.me.com:587"),
            Self::Qq => ("imap.qq.com:993", "smtp.qq.com:465"),
            Self::NetEase163 => ("imap.163.com:993", "smtp.163.com:465"),
            Self::Imap => ("", ""),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AiAction {
    Summarize,
    SmartReply,
    TranslateEn,
    TranslateZh,
}

#[derive(Debug)]
struct AddAccountState {
    provider: Provider,
    force_imap: bool,
    email: String,
    password: String,
    name: String,
    imap: String,
    smtp: String,
    busy: bool,
    error: Option<String>,
}

impl Default for AddAccountState {
    fn default() -> Self {
        let (imap, smtp) = Provider::Google.default_endpoints();
        Self {
            provider: Provider::Google,
            force_imap: false,
            email: String::new(),
            password: String::new(),
            name: String::new(),
            imap: imap.to_string(),
            smtp: smtp.to_string(),
            busy: false,
            error: None,
        }
    }
}

#[derive(Debug)]
struct ComposeState {
    to: String,
    cc: String,
    subject: String,
    body: text_editor::Content,
    draft_id: Option<String>,
    show_ai: bool,
    ai_intent: String,
    ai_style: usize,
    busy: bool,
    error: Option<String>,
}

impl ComposeState {
    fn new(to: String, cc: String, subject: String, body: &str, draft_id: Option<String>) -> Self {
        Self {
            to,
            cc,
            subject,
            body: text_editor::Content::with_text(body),
            draft_id,
            show_ai: false,
            ai_intent: String::new(),
            ai_style: 0,
            busy: false,
            error: None,
        }
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    Noop,
    WindowDrag,
    WindowMinimize,
    WindowToggleMaximize,
    WindowClose,
    AccountsLoaded(Result<Vec<Account>, String>, Option<String>),
    OAuthStatusesLoaded(Result<OAuthStatuses, String>),
    AccountSelected(usize),
    FoldersLoaded(Result<Vec<Folder>, String>),
    FolderSelected(String),
    SearchChanged(String),
    SearchClear,
    ToggleUnreadOnly,
    SyncClicked,
    SyncFinished(Result<(), String>),
    MessagesLoaded(Result<Vec<MessageSummary>, String>),
    MessageSelected(String),
    MessageLoaded(Result<FullMessage, String>),
    DeepLinkMessageLoaded(Result<FullMessage, String>),
    MoveSelected(String),
    MoveFinished(Result<(), String>),
    OpenAddAccount,
    CloseModal,
    SelectProvider(Provider),
    ToggleProviderImap,
    AddEmailChanged(String),
    AddPasswordChanged(String),
    AddNameChanged(String),
    AddImapChanged(String),
    AddSmtpChanged(String),
    SubmitImapAccount,
    SubmitOAuthAccount(Provider),
    AccountConnected(Result<String, String>),
    OpenCompose,
    ReplySelected,
    ForwardSelected,
    EditSelectedDraft,
    SendSelectedDraft,
    ComposeToChanged(String),
    ComposeCcChanged(String),
    ComposeSubjectChanged(String),
    ComposeBodyAction(text_editor::Action),
    ComposeToggleAi,
    ComposeAiIntentChanged(String),
    ComposeAiStyleChanged(usize),
    ComposeAiGenerate,
    ComposeAiDone(Result<(Option<String>, String), String>),
    ComposeSaveDraft,
    ComposeSend,
    ComposeDone(Result<(), String>),
    ToggleAiMenu,
    RunAi(AiAction),
    AiFinished(Result<String, String>),
    CloseAiPanel,
}

pub struct MailApp {
    core: Core,
    accounts: Vec<Account>,
    account_labels: Vec<String>,
    active_account: Option<String>,
    folders: Vec<Folder>,
    active_folder: String,
    messages: Vec<MessageSummary>,
    selected_id: Option<String>,
    selected_message: Option<FullMessage>,
    unread_only: bool,
    search_query: String,
    syncing: bool,
    loading_accounts: bool,
    notice: Option<String>,
    oauth: OAuthStatuses,
    ai_menu_open: bool,
    ai_loading: bool,
    ai_output: Option<String>,
    add_account: Option<AddAccountState>,
    compose: Option<ComposeState>,
}

fn sym_icon(bytes: &'static [u8], size: u16) -> icon::Icon {
    icon::icon(icon::from_svg_bytes(bytes).symbolic(true)).size(size)
}

fn folder_svg(folder: &Folder) -> &'static [u8] {
    for u in &folder.special_use {
        match u.as_str() {
            "inbox" => return ICON_INBOX,
            "drafts" => return ICON_DRAFTS,
            "sent" => return ICON_SENT,
            "archives" => return ICON_ARCHIVE,
            "trash" => return ICON_TRASH,
            _ => {}
        }
    }
    match folder.id.to_ascii_lowercase().as_str() {
        "inbox" => ICON_INBOX,
        "drafts" => ICON_DRAFTS,
        "sent" => ICON_SENT,
        "archive" => ICON_ARCHIVE,
        "trash" => ICON_TRASH,
        _ => ICON_FOLDER,
    }
}

fn parse_sender(raw: &str) -> (String, String) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return ("Unknown".into(), String::new());
    }
    if let (Some(lt), Some(gt)) = (trimmed.find('<'), trimmed.rfind('>'))
        && lt < gt
    {
        let name = trimmed[..lt].trim().trim_matches('"');
        let addr = trimmed[lt + 1..gt].trim();
        let display = if name.is_empty() { addr } else { name };
        return (display.to_string(), addr.to_string());
    }
    let addr = if trimmed.contains('@') {
        trimmed.to_string()
    } else {
        String::new()
    };
    (trimmed.to_string(), addr)
}

fn short_date(iso: &str) -> String {
    if iso.len() >= 16 && iso.contains('T') {
        let date = &iso[5..10];
        let time = &iso[11..16];
        format!("{date} {time}")
    } else {
        iso.chars().take(10).collect()
    }
}

fn format_recipients(val: &serde_json::Value) -> String {
    match val {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Array(items) => items
            .iter()
            .filter_map(|v| v.as_str())
            .collect::<Vec<_>>()
            .join(", "),
        _ => String::new(),
    }
}

impl MailApp {
    fn active_folder_name(&self) -> String {
        if !self.search_query.trim().is_empty() {
            return "Search".into();
        }
        self.folders
            .iter()
            .find(|f| f.id == self.active_folder)
            .map(|f| {
                if f.name.is_empty() {
                    f.id.clone()
                } else {
                    f.name.clone()
                }
            })
            .unwrap_or_else(|| self.active_folder.clone())
    }

    fn reload_accounts(&mut self, select: Option<String>) -> Task<Message> {
        self.loading_accounts = true;
        Task::perform(backend::list_accounts(), move |res| {
            action::app(Message::AccountsLoaded(res, select.clone()))
        })
    }

    fn reload_folders(&self) -> Task<Message> {
        let Some(acct) = self.active_account.clone() else {
            return Task::none();
        };
        Task::perform(backend::list_folders(acct), |res| {
            action::app(Message::FoldersLoaded(res))
        })
    }

    fn reload_messages(&self) -> Task<Message> {
        let Some(acct) = self.active_account.clone() else {
            return Task::none();
        };
        let folder = self.active_folder.clone();
        let unread = self.unread_only;
        let query = self.search_query.clone();
        Task::perform(backend::list_messages(acct, folder, unread, query), |res| {
            action::app(Message::MessagesLoaded(res))
        })
    }

    fn window_controls(&self) -> Element<'_, Message> {
        let win_btn = |bytes: &'static [u8], msg: Message, close: bool| {
            button::custom(sym_icon(bytes, 16))
                .padding(8)
                .class(if close {
                    glass::close_tool()
                } else {
                    glass::tool()
                })
                .on_press(msg)
        };
        row![
            win_btn(WINDOW_MINIMIZE_SVG, Message::WindowMinimize, false),
            win_btn(
                if self.core.window.is_maximized {
                    WINDOW_RESTORE_SVG
                } else {
                    WINDOW_MAXIMIZE_SVG
                },
                Message::WindowToggleMaximize,
                false,
            ),
            win_btn(WINDOW_CLOSE_SVG, Message::WindowClose, true),
        ]
        .spacing(2)
        .align_y(Alignment::Center)
        .into()
    }

    fn sidebar_view(&self) -> Element<'_, Message> {
        let brand = mouse_area(
            container(
                row![
                    icon::icon(icon::from_svg_bytes(APP_ICON_SVG)).size(24),
                    text::body("Email").size(15).font(font::semibold()),
                ]
                .spacing(9)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .height(Length::Fixed(52.0))
            .padding([0, 14])
            .align_y(Vertical::Center),
        )
        .on_drag(Message::WindowDrag)
        .on_double_click(Message::WindowToggleMaximize);

        let mut col = Column::new().spacing(3).padding([0, 10, 12, 10]);

        if !self.accounts.is_empty() {
            let selected_idx = self
                .active_account
                .as_ref()
                .and_then(|id| self.accounts.iter().position(|a| &a.id == id));
            col = col.push(
                container(
                    dropdown(&self.account_labels, selected_idx, Message::AccountSelected)
                        .width(Length::Fill),
                )
                .padding([2, 2, 10, 2]),
            );

            for folder in &self.folders {
                let active = folder.id == self.active_folder && self.search_query.trim().is_empty();
                let label = if folder.name.is_empty() {
                    folder.id.clone()
                } else {
                    folder.name.clone()
                };
                let mut item_row = row![
                    sym_icon(folder_svg(folder), 15),
                    text::body(label)
                        .size(13.5)
                        .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)))
                        .width(Length::Fill),
                ]
                .spacing(9)
                .align_y(Alignment::Center);
                if folder.unread_count > 0 {
                    item_row = item_row.push(
                        container(text::caption(folder.unread_count.to_string()).size(11))
                            .padding([1, 6])
                            .class(theme::Container::custom(glass::badge)),
                    );
                }
                col = col.push(
                    button::custom(item_row)
                        .width(Length::Fill)
                        .padding([7, 10])
                        .class(glass::sidebar_item(active))
                        .on_press(Message::FolderSelected(folder.id.clone())),
                );
            }
        }

        let add_btn = container(
            button::custom(
                row![
                    sym_icon(ICON_PLUS, 15),
                    text::body("Add Account").size(13.5),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([8, 10])
            .class(glass::tool())
            .on_press(Message::OpenAddAccount),
        )
        .padding([8, 10, 12, 10]);

        let body = column![
            brand,
            scrollable(col).height(Length::Fill),
            glass::hairline(),
            add_btn,
        ]
        .width(Length::Fill)
        .height(Length::Fill);

        container(body)
            .width(Length::Fixed(216.0))
            .height(Length::Fill)
            .class(theme::Container::custom(glass::sidebar))
            .into()
    }

    fn message_list_view(&self) -> Element<'_, Message> {
        let header_title = mouse_area(
            container(
                text::body(self.active_folder_name())
                    .size(14.5)
                    .font(font::semibold())
                    .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1))),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .align_y(Vertical::Center),
        )
        .on_drag(Message::WindowDrag)
        .on_double_click(Message::WindowToggleMaximize);

        let top_bar = container(
            row![
                header_title,
                button::custom(sym_icon(ICON_FILTER, 15))
                    .padding(7)
                    .class(glass::tool_active(self.unread_only))
                    .on_press(Message::ToggleUnreadOnly),
                button::custom(sym_icon(ICON_REFRESH, 15))
                    .padding(7)
                    .class(glass::tool())
                    .on_press_maybe((!self.syncing).then_some(Message::SyncClicked)),
            ]
            .spacing(2)
            .align_y(Alignment::Center),
        )
        .height(Length::Fixed(52.0))
        .padding([0, 8, 0, 14]);

        let mut search = text_input::search_input("Search", &self.search_query)
            .on_input(Message::SearchChanged)
            .width(Length::Fill);
        if !self.search_query.is_empty() {
            search = search.on_clear(Message::SearchClear);
        }

        let mut rows = Column::new().spacing(2).padding([6, 8, 12, 8]);
        for msg in &self.messages {
            let selected = self.selected_id.as_deref() == Some(msg.id.as_str());
            let (sender_name, _) = parse_sender(&msg.sender);
            let subject = if msg.subject.trim().is_empty() {
                "(No subject)".to_string()
            } else {
                msg.subject.clone()
            };

            let dot: Element<'_, Message> = if msg.unread {
                container(vertical_space().height(Length::Fixed(7.0)))
                    .width(Length::Fixed(7.0))
                    .height(Length::Fixed(7.0))
                    .class(theme::Container::custom(glass::unread_dot))
                    .into()
            } else {
                horizontal_space().width(Length::Fixed(7.0)).into()
            };

            let sender_txt = if msg.unread {
                text::body(sender_name).size(13.5).font(font::semibold())
            } else {
                text::body(sender_name).size(13.5)
            }
            .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)))
            .width(Length::Fill);

            let top = row![
                sender_txt,
                text::caption(short_date(&msg.date))
                    .size(11.5)
                    .class(glass::secondary_text()),
            ]
            .spacing(6)
            .align_y(Alignment::Center);

            let body_col = column![
                top,
                text::body(subject)
                    .size(13.0)
                    .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1))),
                text::caption(msg.snippet.clone())
                    .size(12.0)
                    .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)))
                    .class(glass::secondary_text()),
            ]
            .spacing(2)
            .width(Length::Fill);

            let row_btn = button::custom(
                row![
                    container(dot).padding(Padding {
                        top: 5.0,
                        right: 0.0,
                        bottom: 0.0,
                        left: 0.0,
                    }),
                    body_col,
                ]
                .spacing(8),
            )
            .width(Length::Fill)
            .padding([8, 9])
            .class(glass::msg_row(selected))
            .on_press(Message::MessageSelected(msg.id.clone()));

            rows = rows.push(row_btn);
        }

        let content = column![
            top_bar,
            container(search).padding([0, 10, 10, 10]),
            glass::hairline(),
            scrollable(rows).height(Length::Fill),
        ]
        .width(Length::Fill)
        .height(Length::Fill);

        container(content)
            .width(Length::Fixed(292.0))
            .height(Length::Fill)
            .class(theme::Container::custom(glass::content))
            .into()
    }

    fn reader_toolbar(&self) -> Element<'_, Message> {
        let mut left = row![].spacing(4).align_y(Alignment::Center);

        if !self.accounts.is_empty() {
            left = left.push(
                button::custom(
                    row![sym_icon(ICON_DRAFTS, 14), text::body("Compose").size(13.0)]
                        .spacing(6)
                        .align_y(Alignment::Center),
                )
                .padding([6, 12])
                .class(glass::primary_button())
                .on_press(Message::OpenCompose),
            );
        }

        if self.selected_message.is_some() {
            left = left
                .push(horizontal_space().width(Length::Fixed(6.0)))
                .push(
                    button::custom(sym_icon(ICON_REPLY, 15))
                        .padding(7)
                        .class(glass::tool())
                        .on_press(Message::ReplySelected),
                )
                .push(
                    button::custom(sym_icon(ICON_FORWARD, 15))
                        .padding(7)
                        .class(glass::tool())
                        .on_press(Message::ForwardSelected),
                )
                .push(
                    button::custom(sym_icon(ICON_ARCHIVE, 15))
                        .padding(7)
                        .class(glass::tool())
                        .on_press(Message::MoveSelected("Archive".into())),
                )
                .push(
                    button::custom(sym_icon(ICON_TRASH, 15))
                        .padding(7)
                        .class(glass::tool())
                        .on_press(Message::MoveSelected("Trash".into())),
                )
                .push(
                    button::custom(
                        row![sym_icon(ICON_AI, 14), text::body("Yu AI").size(13.0)]
                            .spacing(5)
                            .align_y(Alignment::Center),
                    )
                    .padding([6, 9])
                    .class(glass::tool_active(self.ai_menu_open))
                    .on_press(Message::ToggleAiMenu),
                );
        }

        let drag_spacer = mouse_area(
            container(horizontal_space().width(Length::Fill))
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .on_drag(Message::WindowDrag)
        .on_double_click(Message::WindowToggleMaximize);

        container(
            row![
                left,
                drag_spacer,
                container(glass::v_hairline())
                    .height(Length::Fixed(18.0))
                    .padding([0, 6]),
                self.window_controls(),
            ]
            .align_y(Alignment::Center),
        )
        .height(Length::Fixed(52.0))
        .padding([0, 10, 0, 14])
        .into()
    }

    fn reader_body(&self) -> Element<'_, Message> {
        let mut outer = Column::new().width(Length::Fill).height(Length::Fill);

        if let Some(err) = &self.notice {
            outer = outer.push(
                container(text::caption(err.clone()).class(glass::danger_text())).padding([8, 20]),
            );
        }

        if self.ai_menu_open && self.selected_message.is_some() {
            let chip = |label: &'static str, act: AiAction| {
                button::custom(text::caption(label).size(12.5))
                    .padding([5, 10])
                    .class(glass::secondary_button())
                    .on_press(Message::RunAi(act))
            };
            outer = outer
                .push(
                    container(
                        row![
                            chip("Summarize", AiAction::Summarize),
                            chip("Smart Reply", AiAction::SmartReply),
                            chip("Translate EN", AiAction::TranslateEn),
                            chip("Translate 中文", AiAction::TranslateZh),
                        ]
                        .spacing(6),
                    )
                    .padding([8, 20]),
                )
                .push(glass::hairline());
        }

        if let Some(msg) = &self.selected_message {
            let (sender_name, sender_addr) = parse_sender(&msg.sender);
            let initial = sender_name
                .chars()
                .next()
                .unwrap_or('?')
                .to_uppercase()
                .to_string();
            let to_str = format_recipients(&msg.recipients);
            let meta_sub = if !sender_addr.is_empty() && !to_str.is_empty() {
                format!("{sender_addr}  →  {to_str}")
            } else if !sender_addr.is_empty() {
                sender_addr
            } else {
                to_str
            };

            let mut content = column![
                text::body(if msg.subject.trim().is_empty() {
                    "(No subject)".to_string()
                } else {
                    msg.subject.clone()
                })
                .size(19.0)
                .font(font::semibold()),
                row![
                    container(
                        text::body(initial)
                            .size(14.0)
                            .font(font::semibold())
                            .class(glass::accent_text()),
                    )
                    .width(Length::Fixed(34.0))
                    .height(Length::Fixed(34.0))
                    .center_x(Length::Fixed(34.0))
                    .center_y(Length::Fixed(34.0))
                    .class(theme::Container::custom(glass::avatar)),
                    column![
                        text::body(sender_name).size(14.0).font(font::semibold()),
                        text::caption(meta_sub)
                            .size(12.0)
                            .class(glass::secondary_text()),
                    ]
                    .spacing(1)
                    .width(Length::Fill),
                    text::caption(short_date(&msg.date))
                        .size(12.0)
                        .class(glass::secondary_text()),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
            ]
            .spacing(14)
            .padding([20, 24, 24, 24])
            .width(Length::Fill);

            if self.ai_loading || self.ai_output.is_some() {
                let ai_body = if self.ai_loading {
                    "Thinking…".to_string()
                } else {
                    self.ai_output.clone().unwrap_or_default()
                };
                let card = container(
                    column![
                        row![
                            sym_icon(ICON_AI, 14),
                            text::body("Yu AI")
                                .size(13.0)
                                .font(font::semibold())
                                .class(glass::accent_text())
                                .width(Length::Fill),
                            button::custom(sym_icon(WINDOW_CLOSE_SVG, 13))
                                .padding(4)
                                .class(glass::tool())
                                .on_press(Message::CloseAiPanel),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                        text::body(ai_body).size(13.5),
                    ]
                    .spacing(8),
                )
                .padding([12, 14])
                .width(Length::Fill)
                .class(theme::Container::custom(glass::ai_card));
                content = content.push(card);
            }

            content = content.push(glass::hairline()).push(
                text::body(if msg.body.trim().is_empty() {
                    msg.snippet.clone()
                } else {
                    msg.body.clone()
                })
                .size(14.0),
            );

            if self.active_folder == "Drafts" {
                content = content.push(
                    row![
                        button::custom(text::body("Edit Draft").size(13.0))
                            .padding([7, 14])
                            .class(glass::secondary_button())
                            .on_press(Message::EditSelectedDraft),
                        button::custom(text::body("Send").size(13.0))
                            .padding([7, 14])
                            .class(glass::primary_button())
                            .on_press(Message::SendSelectedDraft),
                    ]
                    .spacing(8),
                );
            }

            outer = outer.push(scrollable(content).height(Length::Fill));
        } else {
            outer = outer.push(
                container(
                    icon::icon(icon::from_svg_bytes(ICON_INBOX).symbolic(true))
                        .size(36)
                        .class(theme::Svg::Custom(std::rc::Rc::new(|t| {
                            cosmic::iced::widget::svg::Style {
                                color: Some(glass::tertiary(t)),
                            }
                        }))),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill)
                .center_y(Length::Fill),
            );
        }

        outer.into()
    }

    fn empty_welcome_view(&self) -> Element<'_, Message> {
        let top_bar = container(
            row![
                mouse_area(
                    container(
                        row![
                            icon::icon(icon::from_svg_bytes(APP_ICON_SVG)).size(24),
                            text::body("Email").size(15).font(font::semibold()),
                        ]
                        .spacing(9)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .padding([0, 16])
                    .align_y(Vertical::Center),
                )
                .on_drag(Message::WindowDrag)
                .on_double_click(Message::WindowToggleMaximize),
                self.window_controls(),
            ]
            .align_y(Alignment::Center),
        )
        .height(Length::Fixed(52.0))
        .padding([0, 10, 0, 0]);

        let center = container(
            column![
                icon::icon(icon::from_svg_bytes(APP_ICON_SVG)).size(64),
                text::body("Email").size(20.0).font(font::semibold()),
                button::custom(
                    row![
                        sym_icon(ICON_PLUS, 15),
                        text::body("Add Account").size(14.0)
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .padding([9, 18])
                .class(glass::primary_button())
                .on_press(Message::OpenAddAccount),
            ]
            .spacing(16)
            .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill);

        container(
            column![top_bar, center]
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .class(theme::Container::custom(glass::content))
        .into()
    }

    fn add_account_modal<'a>(&'a self, state: &'a AddAccountState) -> Element<'a, Message> {
        let header = row![
            text::body("Add Account")
                .size(16.0)
                .font(font::semibold())
                .width(Length::Fill),
            button::custom(sym_icon(WINDOW_CLOSE_SVG, 15))
                .padding(6)
                .class(glass::tool())
                .on_press(Message::CloseModal),
        ]
        .align_y(Alignment::Center);

        let card_btn = |p: Provider| {
            let selected = state.provider == p;
            button::custom(
                column![
                    text::body(p.title()).size(13.5).font(font::semibold()),
                    text::caption(p.subtitle())
                        .size(11.5)
                        .class(glass::secondary_text()),
                ]
                .spacing(2),
            )
            .width(Length::Fill)
            .padding([10, 12])
            .class(glass::provider_card(selected))
            .on_press(Message::SelectProvider(p))
        };

        let grid = column![
            row![
                card_btn(Provider::Google),
                card_btn(Provider::Outlook),
                card_btn(Provider::ICloud),
            ]
            .spacing(8),
            row![
                card_btn(Provider::Qq),
                card_btn(Provider::NetEase163),
                card_btn(Provider::Imap),
            ]
            .spacing(8),
        ]
        .spacing(8);

        let oauth_ready = match state.provider {
            Provider::Google => self.oauth.google.client_configured || self.oauth.google.signed_in,
            Provider::Outlook => {
                self.oauth.microsoft.client_configured || self.oauth.microsoft.signed_in
            }
            _ => false,
        };

        let mut form = Column::new().spacing(10).width(Length::Fill);

        if oauth_ready && !state.force_imap {
            let label = match state.provider {
                Provider::Google if self.oauth.google.signed_in => "Connect Google",
                Provider::Google => "Sign in with Google",
                Provider::Outlook if self.oauth.microsoft.signed_in => "Connect Outlook",
                _ => "Sign in with Microsoft",
            };
            form = form.push(
                button::custom(
                    text::body(if state.busy { "Signing in…" } else { label })
                        .size(14.0)
                        .align_x(Horizontal::Center)
                        .width(Length::Fill),
                )
                .width(Length::Fill)
                .padding([10, 14])
                .class(glass::primary_button())
                .on_press_maybe(
                    (!state.busy).then_some(Message::SubmitOAuthAccount(state.provider)),
                ),
            );
            if state.provider == Provider::Google {
                form = form.push(
                    button::custom(
                        text::caption("Use App Password")
                            .align_x(Horizontal::Center)
                            .width(Length::Fill),
                    )
                    .width(Length::Fill)
                    .padding([6, 10])
                    .class(glass::tool())
                    .on_press(Message::ToggleProviderImap),
                );
            }
        } else {
            form = form
                .push(
                    text_input::text_input("Email address", &state.email)
                        .on_input(Message::AddEmailChanged)
                        .width(Length::Fill),
                )
                .push(
                    text_input::text_input("App password", &state.password)
                        .password()
                        .on_input(Message::AddPasswordChanged)
                        .on_submit(|_| Message::SubmitImapAccount)
                        .width(Length::Fill),
                )
                .push(
                    text_input::text_input("Display name", &state.name)
                        .on_input(Message::AddNameChanged)
                        .width(Length::Fill),
                );

            if state.provider == Provider::Imap {
                form = form.push(
                    row![
                        text_input::text_input("IMAP host:993", &state.imap)
                            .on_input(Message::AddImapChanged)
                            .width(Length::Fill),
                        text_input::text_input("SMTP host:587", &state.smtp)
                            .on_input(Message::AddSmtpChanged)
                            .width(Length::Fill),
                    ]
                    .spacing(8),
                );
            }

            form = form.push(
                button::custom(
                    text::body(if state.busy {
                        "Connecting…"
                    } else {
                        "Connect"
                    })
                    .size(14.0)
                    .align_x(Horizontal::Center)
                    .width(Length::Fill),
                )
                .width(Length::Fill)
                .padding([9, 14])
                .class(glass::primary_button())
                .on_press_maybe((!state.busy).then_some(Message::SubmitImapAccount)),
            );
        }

        if let Some(err) = &state.error {
            form = form.push(text::caption(err.clone()).class(glass::danger_text()));
        }

        let card = mouse_area(
            container(column![header, grid, form].spacing(14))
                .width(Length::Fixed(430.0))
                .padding(20)
                .class(theme::Container::custom(glass::modal_card)),
        )
        .on_press(Message::Noop);

        mouse_area(
            container(card)
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill)
                .center_y(Length::Fill)
                .class(theme::Container::custom(glass::modal_backdrop)),
        )
        .on_press(Message::CloseModal)
        .into()
    }

    fn compose_modal<'a>(&'a self, state: &'a ComposeState) -> Element<'a, Message> {
        let header = row![
            text::body("New Message")
                .size(15.5)
                .font(font::semibold())
                .width(Length::Fill),
            button::custom(
                row![sym_icon(ICON_AI, 14), text::body("Yu AI").size(12.5)]
                    .spacing(5)
                    .align_y(Alignment::Center),
            )
            .padding([5, 9])
            .class(glass::tool_active(state.show_ai))
            .on_press(Message::ComposeToggleAi),
            button::custom(sym_icon(WINDOW_CLOSE_SVG, 15))
                .padding(6)
                .class(glass::tool())
                .on_press(Message::CloseModal),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let mut col = column![
            header,
            text_input::text_input("To", &state.to)
                .on_input(Message::ComposeToChanged)
                .width(Length::Fill),
            text_input::text_input("Cc", &state.cc)
                .on_input(Message::ComposeCcChanged)
                .width(Length::Fill),
            text_input::text_input("Subject", &state.subject)
                .on_input(Message::ComposeSubjectChanged)
                .width(Length::Fill),
        ]
        .spacing(8);

        if state.show_ai {
            col = col.push(
                row![
                    text_input::text_input("What should Yu write?", &state.ai_intent)
                        .on_input(Message::ComposeAiIntentChanged)
                        .on_submit(|_| Message::ComposeAiGenerate)
                        .width(Length::Fill),
                    dropdown(
                        &AI_STYLES,
                        Some(state.ai_style),
                        Message::ComposeAiStyleChanged,
                    ),
                    button::custom(text::body("Generate").size(13.0))
                        .padding([6, 12])
                        .class(glass::primary_button())
                        .on_press_maybe((!state.busy).then_some(Message::ComposeAiGenerate)),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            );
        }

        col = col.push(
            text_editor(&state.body)
                .placeholder("Write your message…")
                .on_action(Message::ComposeBodyAction)
                .height(Length::Fixed(240.0)),
        );

        if let Some(err) = &state.error {
            col = col.push(text::caption(err.clone()).class(glass::danger_text()));
        }

        col = col.push(
            row![
                horizontal_space().width(Length::Fill),
                button::custom(text::body("Save Draft").size(13.0))
                    .padding([7, 14])
                    .class(glass::secondary_button())
                    .on_press_maybe((!state.busy).then_some(Message::ComposeSaveDraft)),
                button::custom(
                    text::body(if state.busy { "Sending…" } else { "Send" }).size(13.0),
                )
                .padding([7, 16])
                .class(glass::primary_button())
                .on_press_maybe((!state.busy).then_some(Message::ComposeSend)),
            ]
            .spacing(8),
        );

        let card = mouse_area(
            container(col)
                .width(Length::Fixed(580.0))
                .padding(20)
                .class(theme::Container::custom(glass::modal_card)),
        )
        .on_press(Message::Noop);

        mouse_area(
            container(card)
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill)
                .center_y(Length::Fill)
                .class(theme::Container::custom(glass::modal_backdrop)),
        )
        .on_press(Message::CloseModal)
        .into()
    }
}

impl Application for MailApp {
    type Executor = cosmic::executor::Default;
    type Flags = Option<String>;
    type Message = Message;
    const APP_ID: &'static str = "com.yuos.Mail";

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(mut core: Core, open_uri: Self::Flags) -> (Self, Task<Self::Message>) {
        core.window.show_headerbar = false;
        core.window.content_container = false;
        core.window.show_window_menu = false;

        let mut app = Self {
            core,
            accounts: Vec::new(),
            account_labels: Vec::new(),
            active_account: None,
            folders: Vec::new(),
            active_folder: "INBOX".into(),
            messages: Vec::new(),
            selected_id: None,
            selected_message: None,
            unread_only: false,
            search_query: String::new(),
            syncing: false,
            loading_accounts: true,
            notice: None,
            oauth: OAuthStatuses::default(),
            ai_menu_open: false,
            ai_loading: false,
            ai_output: None,
            add_account: None,
            compose: None,
        };

        let title_task = if let Some(id) = app.core.main_window_id() {
            app.set_window_title("Email".to_string(), id)
        } else {
            Task::none()
        };

        let init_tasks = Task::batch([
            title_task,
            app.reload_accounts(None),
            Task::perform(backend::oauth_statuses(), |res| {
                action::app(Message::OAuthStatusesLoaded(res))
            }),
            match open_uri.as_deref() {
                Some("yuos-app://email/compose") => Task::done(action::app(Message::OpenCompose)),
                Some(uri) => match yuos_sdk::objects::parse_reference(uri) {
                    Ok(reference)
                        if reference.app_id == "email"
                            && reference.object_type == "mail-message" =>
                    {
                        Task::perform(
                            backend::read_message_reference(reference.object_id),
                            |res| action::app(Message::DeepLinkMessageLoaded(res)),
                        )
                    }
                    _ => Task::none(),
                },
                None => Task::none(),
            },
        ]);
        (app, init_tasks)
    }

    fn update(&mut self, message: Self::Message) -> Task<Self::Message> {
        match message {
            Message::Noop => {}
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
            Message::OAuthStatusesLoaded(Ok(st)) => {
                self.oauth = st;
            }
            Message::OAuthStatusesLoaded(Err(_)) => {}
            Message::AccountsLoaded(Ok(accounts), select) => {
                self.loading_accounts = false;
                self.notice = None;
                self.accounts = accounts;
                self.account_labels = self
                    .accounts
                    .iter()
                    .map(|a| {
                        if !a.email.is_empty() {
                            a.email.clone()
                        } else {
                            a.name.clone()
                        }
                    })
                    .collect();

                let desired = select.or_else(|| self.active_account.clone());
                self.active_account = desired
                    .filter(|id| self.accounts.iter().any(|a| &a.id == id))
                    .or_else(|| self.accounts.first().map(|a| a.id.clone()));

                if self.active_account.is_some() {
                    return self.reload_folders();
                } else {
                    self.folders.clear();
                    self.messages.clear();
                    self.selected_id = None;
                    self.selected_message = None;
                }
            }
            Message::AccountsLoaded(Err(err), _) => {
                self.loading_accounts = false;
                self.notice = Some(err);
            }
            Message::AccountSelected(idx) => {
                if let Some(acct) = self.accounts.get(idx) {
                    self.active_account = Some(acct.id.clone());
                    self.active_folder = "INBOX".into();
                    self.selected_id = None;
                    self.selected_message = None;
                    self.ai_output = None;
                    self.ai_menu_open = false;
                    return self.reload_folders();
                }
            }
            Message::FoldersLoaded(Ok(folders)) => {
                self.folders = folders;
                if !self.folders.iter().any(|f| f.id == self.active_folder)
                    && let Some(first) = self.folders.first()
                {
                    self.active_folder = first.id.clone();
                }
                return self.reload_messages();
            }
            Message::FoldersLoaded(Err(err)) => {
                self.notice = Some(err);
            }
            Message::FolderSelected(id) => {
                self.active_folder = id;
                self.search_query.clear();
                self.selected_id = None;
                self.selected_message = None;
                self.ai_output = None;
                self.ai_menu_open = false;
                return self.reload_messages();
            }
            Message::SearchChanged(q) => {
                self.search_query = q;
                return self.reload_messages();
            }
            Message::SearchClear => {
                self.search_query.clear();
                return self.reload_messages();
            }
            Message::ToggleUnreadOnly => {
                self.unread_only = !self.unread_only;
                return self.reload_messages();
            }
            Message::SyncClicked => {
                if let Some(acct) = self.active_account.clone() {
                    self.syncing = true;
                    self.notice = None;
                    return Task::perform(backend::sync_account(acct), |res| {
                        action::app(Message::SyncFinished(res))
                    });
                }
            }
            Message::SyncFinished(res) => {
                self.syncing = false;
                if let Err(err) = res {
                    self.notice = Some(err);
                } else {
                    return self.reload_folders();
                }
            }
            Message::MessagesLoaded(Ok(messages)) => {
                self.messages = messages;
            }
            Message::MessagesLoaded(Err(err)) => {
                self.notice = Some(err);
            }
            Message::MessageSelected(id) => {
                let Some(acct) = self.active_account.clone() else {
                    return Task::none();
                };
                self.selected_id = Some(id.clone());
                self.ai_output = None;
                self.ai_menu_open = false;
                return Task::perform(backend::read_message(acct, id), |res| {
                    action::app(Message::MessageLoaded(res))
                });
            }
            Message::MessageLoaded(Ok(msg)) => {
                self.selected_message = Some(msg);
            }
            Message::MessageLoaded(Err(err)) => {
                self.notice = Some(err);
            }
            Message::DeepLinkMessageLoaded(Ok(message)) => {
                self.active_account = Some(message.account.clone());
                self.active_folder = message.folder.clone();
                self.selected_id = Some(message.id.clone());
                self.selected_message = Some(message);
                return self.reload_folders();
            }
            Message::DeepLinkMessageLoaded(Err(err)) => {
                self.notice = Some(err);
            }
            Message::MoveSelected(folder) => {
                if let (Some(acct), Some(id)) =
                    (self.active_account.clone(), self.selected_id.clone())
                {
                    return Task::perform(backend::move_message(acct, id, folder), |res| {
                        action::app(Message::MoveFinished(res))
                    });
                }
            }
            Message::MoveFinished(Ok(())) => {
                self.selected_id = None;
                self.selected_message = None;
                self.ai_output = None;
                self.ai_menu_open = false;
                return self.reload_folders();
            }
            Message::MoveFinished(Err(err)) => {
                self.notice = Some(err);
            }
            Message::OpenAddAccount => {
                self.compose = None;
                self.add_account = Some(AddAccountState::default());
                return Task::perform(backend::oauth_statuses(), |res| {
                    action::app(Message::OAuthStatusesLoaded(res))
                });
            }
            Message::CloseModal => {
                self.add_account = None;
                self.compose = None;
            }
            Message::SelectProvider(p) => {
                if let Some(st) = &mut self.add_account {
                    st.provider = p;
                    st.force_imap = false;
                    let (imap, smtp) = p.default_endpoints();
                    st.imap = imap.to_string();
                    st.smtp = smtp.to_string();
                    st.error = None;
                }
            }
            Message::ToggleProviderImap => {
                if let Some(st) = &mut self.add_account {
                    st.force_imap = true;
                    st.error = None;
                }
            }
            Message::AddEmailChanged(v) => {
                if let Some(st) = &mut self.add_account {
                    st.email = v;
                }
            }
            Message::AddPasswordChanged(v) => {
                if let Some(st) = &mut self.add_account {
                    st.password = v;
                }
            }
            Message::AddNameChanged(v) => {
                if let Some(st) = &mut self.add_account {
                    st.name = v;
                }
            }
            Message::AddImapChanged(v) => {
                if let Some(st) = &mut self.add_account {
                    st.imap = v;
                }
            }
            Message::AddSmtpChanged(v) => {
                if let Some(st) = &mut self.add_account {
                    st.smtp = v;
                }
            }
            Message::SubmitOAuthAccount(provider) => {
                if let Some(st) = &mut self.add_account {
                    st.busy = true;
                    st.error = None;
                }
                let key = match provider {
                    Provider::Google => "google",
                    _ => "microsoft",
                };
                return Task::perform(backend::oauth_connect(key.into()), |res| {
                    action::app(Message::AccountConnected(res))
                });
            }
            Message::SubmitImapAccount => {
                let Some(st) = &mut self.add_account else {
                    return Task::none();
                };
                if st.email.trim().is_empty()
                    || st.password.is_empty()
                    || st.imap.trim().is_empty()
                    || st.smtp.trim().is_empty()
                {
                    st.error = Some("Enter email, app password, and server addresses.".into());
                    return Task::none();
                }
                st.busy = true;
                st.error = None;
                let (email, password, name, imap, smtp) = (
                    st.email.trim().to_string(),
                    st.password.clone(),
                    st.name.trim().to_string(),
                    st.imap.trim().to_string(),
                    st.smtp.trim().to_string(),
                );
                return Task::perform(
                    backend::connect_imap_account(email, password, name, imap, smtp),
                    |res| action::app(Message::AccountConnected(res)),
                );
            }
            Message::AccountConnected(Ok(acct_id)) => {
                self.add_account = None;
                let select = (!acct_id.is_empty()).then_some(acct_id);
                return self.reload_accounts(select);
            }
            Message::AccountConnected(Err(err)) => {
                if let Some(st) = &mut self.add_account {
                    st.busy = false;
                    st.error = Some(err);
                }
            }
            Message::OpenCompose => {
                self.add_account = None;
                self.compose = Some(ComposeState::new(
                    String::new(),
                    String::new(),
                    String::new(),
                    "",
                    None,
                ));
            }
            Message::ReplySelected => {
                if let Some(msg) = &self.selected_message {
                    let (_, addr) = parse_sender(&msg.sender);
                    let subj = if msg.subject.to_ascii_lowercase().starts_with("re:") {
                        msg.subject.clone()
                    } else {
                        format!("Re: {}", msg.subject)
                    };
                    self.compose = Some(ComposeState::new(addr, String::new(), subj, "", None));
                }
            }
            Message::ForwardSelected => {
                if let Some(msg) = &self.selected_message {
                    let subj = if msg.subject.to_ascii_lowercase().starts_with("fwd:") {
                        msg.subject.clone()
                    } else {
                        format!("Fwd: {}", msg.subject)
                    };
                    let body = format!("\n\n--- Forwarded ---\n{}", msg.body);
                    self.compose = Some(ComposeState::new(
                        String::new(),
                        String::new(),
                        subj,
                        &body,
                        None,
                    ));
                }
            }
            Message::EditSelectedDraft => {
                if let Some(msg) = &self.selected_message {
                    self.compose = Some(ComposeState::new(
                        format_recipients(&msg.recipients),
                        format_recipients(&msg.cc),
                        msg.subject.clone(),
                        &msg.body,
                        Some(msg.id.clone()),
                    ));
                }
            }
            Message::SendSelectedDraft => {
                if let (Some(acct), Some(id)) =
                    (self.active_account.clone(), self.selected_id.clone())
                {
                    return Task::perform(backend::send_draft(acct, id), |res| {
                        action::app(Message::MoveFinished(res))
                    });
                }
            }
            Message::ComposeToChanged(v) => {
                if let Some(c) = &mut self.compose {
                    c.to = v;
                }
            }
            Message::ComposeCcChanged(v) => {
                if let Some(c) = &mut self.compose {
                    c.cc = v;
                }
            }
            Message::ComposeSubjectChanged(v) => {
                if let Some(c) = &mut self.compose {
                    c.subject = v;
                }
            }
            Message::ComposeBodyAction(act) => {
                if let Some(c) = &mut self.compose {
                    c.body.perform(act);
                }
            }
            Message::ComposeToggleAi => {
                if let Some(c) = &mut self.compose {
                    c.show_ai = !c.show_ai;
                }
            }
            Message::ComposeAiIntentChanged(v) => {
                if let Some(c) = &mut self.compose {
                    c.ai_intent = v;
                }
            }
            Message::ComposeAiStyleChanged(i) => {
                if let Some(c) = &mut self.compose {
                    c.ai_style = i;
                }
            }
            Message::ComposeAiGenerate => {
                let Some(c) = &mut self.compose else {
                    return Task::none();
                };
                if c.ai_intent.trim().is_empty() {
                    return Task::none();
                }
                c.busy = true;
                c.error = None;
                let style = match c.ai_style {
                    1 => "casual",
                    2 => "short",
                    _ => "formal",
                };
                let (intent, subject, body) = (
                    c.ai_intent.trim().to_string(),
                    c.subject.trim().to_string(),
                    c.body.text(),
                );
                return Task::perform(
                    backend::ai_compose(intent, style.into(), subject, body),
                    |res| action::app(Message::ComposeAiDone(res)),
                );
            }
            Message::ComposeAiDone(Ok((subj, body))) => {
                if let Some(c) = &mut self.compose {
                    c.busy = false;
                    if let Some(s) = subj
                        && c.subject.trim().is_empty()
                    {
                        c.subject = s;
                    }
                    if !body.is_empty() {
                        c.body = text_editor::Content::with_text(&body);
                    }
                }
            }
            Message::ComposeAiDone(Err(err)) => {
                if let Some(c) = &mut self.compose {
                    c.busy = false;
                    c.error = Some(err);
                }
            }
            Message::ComposeSaveDraft => {
                let Some(acct) = self.active_account.clone() else {
                    return Task::none();
                };
                let Some(c) = &mut self.compose else {
                    return Task::none();
                };
                if c.to.trim().is_empty() || c.subject.trim().is_empty() {
                    c.error = Some("To and Subject are required.".into());
                    return Task::none();
                }
                c.busy = true;
                c.error = None;
                let (to, cc, subject, body, draft_id) = (
                    c.to.trim().to_string(),
                    c.cc.trim().to_string(),
                    c.subject.trim().to_string(),
                    c.body.text(),
                    c.draft_id.clone(),
                );
                return Task::perform(
                    backend::save_draft(acct, to, cc, subject, body, draft_id),
                    |res| action::app(Message::ComposeDone(res)),
                );
            }
            Message::ComposeSend => {
                let Some(acct) = self.active_account.clone() else {
                    return Task::none();
                };
                let Some(c) = &mut self.compose else {
                    return Task::none();
                };
                let body = c.body.text();
                if c.to.trim().is_empty() || c.subject.trim().is_empty() || body.trim().is_empty() {
                    c.error = Some("To, Subject, and message body are required.".into());
                    return Task::none();
                }
                c.busy = true;
                c.error = None;
                let (to, cc, subject) = (
                    c.to.trim().to_string(),
                    c.cc.trim().to_string(),
                    c.subject.trim().to_string(),
                );
                return Task::perform(backend::send_message(acct, to, cc, subject, body), |res| {
                    action::app(Message::ComposeDone(res))
                });
            }
            Message::ComposeDone(Ok(())) => {
                self.compose = None;
                return self.reload_folders();
            }
            Message::ComposeDone(Err(err)) => {
                if let Some(c) = &mut self.compose {
                    c.busy = false;
                    c.error = Some(err);
                }
            }
            Message::ToggleAiMenu => {
                self.ai_menu_open = !self.ai_menu_open;
            }
            Message::RunAi(act) => {
                let Some(msg) = &self.selected_message else {
                    return Task::none();
                };
                self.ai_menu_open = false;
                self.ai_loading = true;
                self.ai_output = None;
                let (kind, target) = match act {
                    AiAction::Summarize => ("summarize", None),
                    AiAction::SmartReply => ("smart_reply", None),
                    AiAction::TranslateEn => ("translate", Some("English".into())),
                    AiAction::TranslateZh => ("translate", Some("Simplified Chinese".into())),
                };
                let body = if msg.body.trim().is_empty() {
                    msg.snippet.clone()
                } else {
                    msg.body.clone()
                };
                return Task::perform(
                    backend::run_ai(
                        kind.into(),
                        msg.subject.clone(),
                        msg.sender.clone(),
                        body,
                        target,
                    ),
                    |res| action::app(Message::AiFinished(res)),
                );
            }
            Message::AiFinished(res) => {
                self.ai_loading = false;
                self.ai_output = Some(match res {
                    Ok(text) => text,
                    Err(err) => err,
                });
            }
            Message::CloseAiPanel => {
                self.ai_loading = false;
                self.ai_output = None;
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Self::Message> {
        let base: Element<'_, Message> = if self.accounts.is_empty() && !self.loading_accounts {
            self.empty_welcome_view()
        } else {
            let reader_pane = container(
                column![self.reader_toolbar(), glass::hairline(), self.reader_body(),]
                    .width(Length::Fill)
                    .height(Length::Fill),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .class(theme::Container::custom(glass::content));

            row![
                self.sidebar_view(),
                glass::v_hairline(),
                self.message_list_view(),
                glass::v_hairline(),
                reader_pane,
            ]
            .width(Length::Fill)
            .height(Length::Fill)
            .apply(container)
            .width(Length::Fill)
            .height(Length::Fill)
            .class(theme::Container::custom(glass::content))
            .into()
        };

        if let Some(st) = &self.add_account {
            stack![base, self.add_account_modal(st)].into()
        } else if let Some(c) = &self.compose {
            stack![base, self.compose_modal(c)].into()
        } else {
            base
        }
    }

    fn subscription(&self) -> Subscription<Self::Message> {
        event::listen_with(|ev, status, _id| match ev {
            Event::Window(window::Event::CloseRequested) => Some(Message::WindowClose),
            Event::Keyboard(KeyEvent::KeyPressed {
                key: Key::Named(cosmic::iced::keyboard::key::Named::Escape),
                ..
            }) => Some(Message::CloseModal),
            Event::Keyboard(KeyEvent::KeyPressed {
                key: Key::Character(ref c),
                modifiers,
                ..
            }) if matches!(status, event::Status::Ignored) && modifiers.control() => {
                match c.as_str() {
                    "q" => Some(Message::WindowClose),
                    "n" => Some(Message::OpenCompose),
                    _ => None,
                }
            }
            _ => None,
        })
    }
}
