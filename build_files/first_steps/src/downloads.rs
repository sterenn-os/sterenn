// Downloads: every file of the account's downloads in one list, sorted by
// kind, by day, findable by a word of its name or its site. The files come
// through the engine (sterenn-downloads-engine, its own program): links
// pasted here now, the browsers' downloads with their extension later.
//
//   sterenn-downloads           the window
//   sterenn-downloads --check   every text has its translations
//
// The window's look: downloads_view.rs, its dialogs: downloads_dialogs.rs,
// speaking to the engine and sorting its list: downloads_client.rs.

use cosmic::app::{Core, Settings, Task};
use cosmic::iced::{Event, Limits, Subscription, event, keyboard, window};
use cosmic::widget::{self, text_editor};
use cosmic::{Application, ApplicationExt, Element, executor};
use downloads_add::{Adding, VideoAdd, VideoMessage};
use downloads_add_torrent::{TorrentFile, TorrentMessage};
use downloads_client::{Line, Looked, Page, Snapshot, Sort, Watched};
use serde_json::{Value, json};
use std::path::PathBuf;
use sterenn_apps::downloads_browser_list as browser_list;
use sterenn_apps::downloads_list::{self as list, Kind, State};
use sterenn_apps::failure::{self, Card, CardAction, CardMessage};
use sterenn_apps::menu_keys::{self, MenuKey};
use sterenn_apps::page_keys::{self, PageKey};
use sterenn_apps::toasts::Toasts;
use sterenn_apps::{i18n, process, units};

mod downloads_add;
mod downloads_add_torrent;
mod downloads_add_video;
mod downloads_asks;
mod downloads_band;
mod downloads_client;
mod downloads_dialogs;
mod downloads_folder;
mod downloads_menu;
mod downloads_notices;
mod downloads_panels;
mod downloads_trash;
mod downloads_view;
mod downloads_words;

use i18n::{fill, tr};

/// The Control Center page that frees up space
const TOOLS: &str = "/usr/libexec/sterenn-tools";

pub const TEXTS: &[&str] = &[
    "Downloads",
    "All downloads",
    "Videos",
    "Music",
    "Pictures",
    "Documents",
    "Other files",
    "Settings",
    "Help on this app",
    "Search a file or a site",
    "Removed from the list.",
    "Undo",
    "Undo (Ctrl + Z)",
    "Moved to the trash.",
    "Address copied.",
    "The downloads could not be reached.",
    "Move to the trash",
    // {} is a browser's name
    "{} could not be opened.",
    "Not allowed for this account",
    "A parent can allow it in Parental controls.",
    // (the shared style's name of a chosen entry)
    "{}, current choice",
];

/// The window's default size (docs/interface.md)
const SIZE: (f32, f32) = (1000.0, 760.0);

/// The app, run as sterenn-downloads (multicall.rs starts it)
pub fn main() -> Result<(), Box<dyn std::error::Error>> {
    i18n::init(&i18n::DOWNLOADS);
    if std::env::args().skip(1).any(|arg| arg == "--check") {
        std::process::exit(if checked() { 0 } else { 1 });
    }
    let settings = Settings::default()
        .size(cosmic::iced::Size::new(SIZE.0, SIZE.1))
        .size_limits(Limits::NONE.min_width(640.0).min_height(480.0));
    // Started again (the browser's button, a notification's Open, a
    // torrent clicked in the browser): the window already open comes to
    // the front instead of a second one, with the torrent in Add links
    cosmic::app::run_single_instance::<App>(settings, Flags::from_args())?;
    Ok(())
}

/// Every text of the window and the engine is in the catalog, translated
fn checked() -> bool {
    let texts: Vec<&str> = [
        TEXTS,
        downloads_view::TEXTS,
        downloads_band::TEXTS,
        downloads_words::TEXTS,
        downloads_dialogs::TEXTS,
        downloads_add::TEXTS,
        downloads_add_torrent::TEXTS,
        downloads_notices::TEXTS,
        downloads_folder::TEXTS,
        list::ENGINE_TEXTS,
        failure::TEXTS,
        units::TEXTS,
        sterenn_apps::days::TEXTS,
        &sterenn_apps::calendar::MONTHS,
    ]
    .concat();
    i18n::check(&i18n::DOWNLOADS, &texts)
}

/// What can be done to a line
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Open,
    ShowInFolder,
    Pause,
    Resume,
    First,
    /// Asks first: "Stop and delete"
    Stop,
    Forget,
    Trash,
    Again,
    CopyLink,
    /// Opens the link in the browser (a page, a site that wants you signed in)
    OpenLink,
    /// An expired link: "Add links" for the new one
    NewLink,
    FreeSpace,
}

/// The dialogs of the window, one at a time
pub enum Dialog {
    /// "Add links": the links typed, what the engine found at them
    Add(Box<Adding>),
    /// Saving the videos of web pages, asked once: from Add links (back to
    /// it after the answer) or from Settings
    Videos(Option<Box<Adding>>),
    /// The question about torrents, asked once: opened from Add links,
    /// which comes back after the answer
    Torrents(Option<Box<Adding>>),
    /// Some of the files or videos are already here (the torrents come
    /// with the others): over Add links, which comes back with Cancel
    Duplicate {
        looked: Vec<Looked>,
        videos: Vec<VideoAdd>,
        torrents: Vec<Value>,
        adding: Box<Adding>,
    },
    /// "Stop and delete" a download under way
    Stop(u64),
    /// "Clear the list" of the files arrived
    Clear,
}

#[derive(Clone, Debug)]
pub enum Message {
    Watched(Watched),
    Search(String),
    FocusSearch,
    /// The "?": this window's part of the guide
    Help,
    Sort(usize),
    Row(u64, Act),
    /// A line's menu, open or closed
    Menu(Option<u64>),
    /// A key while it is open
    MenuKey(MenuKey),
    Details(Option<u64>),
    Technical(bool),
    PauseAll(bool),
    /// The band at the foot of the menu: All downloads
    ShowAll,
    /// "Add links", with what is already in the field
    AddLinks(String),
    Paste,
    Pasted(Option<String>),
    Dropped(Vec<u8>),
    Edit(text_editor::Action),
    Look(u64),
    Looked(u64, Result<Vec<Looked>, String>),
    Download,
    /// What the video tool found, the question, the choices
    Video(VideoMessage),
    /// Torrents: what the engine found, the question, the files chosen
    Torrent(TorrentMessage),
    /// The video tool, from Settings: "get" or "now"
    Tool(&'static str),
    ShowDuplicate,
    DownloadAgain,
    StopConfirmed,
    ClearAsk,
    ClearConfirmed,
    Room(bool),
    Awake(bool),
    Take(bool),
    Minimum(usize),
    TellStart(bool),
    TellArrival(bool),
    Folder(downloads_folder::FolderMessage),
    /// "Private browsing too"
    Private(bool),
    /// "Connect…" on a browser's row (its Flatpak id), and the engine's answer
    Connect(String),
    Connected(String, bool),
    /// "Also send torrent pieces"
    Send(bool),
    CloseDialog,
    /// The engine's answer to a request
    Answered(Result<Value, String>),
    /// The links that did not come, and why when it is not for want of room
    Added(Vec<String>, Option<String>),
    Trashed(u64, Result<(), String>),
    Undo(widget::ToastId, u64),
    /// Undo of Move to the trash: the file back, then its line
    Untrash(widget::ToastId, u64, PathBuf),
    CloseToast(widget::ToastId),
    Keys(PageKey),
    Card(CardMessage),
    /// The engine is lost with nothing to show: how systemd sees it, what
    /// is done in the page's card, "Try again"
    Lost(String),
    LostCard(CardMessage),
    Restart,
    /// Alt + Left, the mouse's back button
    Back,
}

pub struct App {
    pub(crate) core: Core,
    nav: widget::nav_bar::Model,
    pub(crate) page: Page,
    pub(crate) query: String,
    pub(crate) sort: Sort,
    /// The engine's list (None until it answered)
    pub(crate) snapshot: Option<Snapshot>,
    pub(crate) lost: bool,
    /// ... and nothing to show instead: what the page says, with "Try again"
    pub(crate) lost_card: Option<Card<Message>>,
    pub(crate) menu: Option<u64>,
    /// Its entry that has the keyboard
    pub(crate) menu_at: usize,
    pub(crate) details: Option<u64>,
    pub(crate) technical: bool,
    pub(crate) dialog: Option<Dialog>,
    toasts: Toasts<Message>,
    cards: Vec<Card<Message>>,
    /// The time zone, for the days of the list
    pub(crate) offset: i64,
    /// The window's width, for the rows of a narrow window
    pub(crate) width: f32,
    /// The files of the torrent whose details are open (its line's number)
    pub(crate) torrent_files: Option<(u64, Vec<TorrentFile>)>,
    /// The browsers whose "Connect…" was pressed while Browsers stays open
    pub(crate) connecting: Vec<String>,
    /// Settings' Change… was given a folder that may not take the files.
    /// The folder Add links sends its files to, until they are added
    pub(crate) folder_refused: bool,
    pub(crate) add_folder: Option<String>,
}

fn search_id() -> widget::Id {
    widget::Id::new("downloads-search")
}

impl App {
    pub(crate) fn lines(&self) -> &[Line] {
        self.snapshot
            .as_ref()
            .map_or(&[], |snapshot| snapshot.lines.as_slice())
    }

    /// The engine works for this account (a parent's rules may leave the app out)
    pub(crate) fn allowed(&self) -> bool {
        self.snapshot
            .as_ref()
            .is_none_or(|snapshot| snapshot.allowed)
    }

    pub(crate) fn line(&self, id: u64) -> Option<&Line> {
        self.lines().iter().find(|line| line.item.id == id)
    }

    /// Sends a request to the engine. Its answer comes back as Answered
    fn ask(request: Value) -> Task<Message> {
        Task::perform(downloads_client::ask(request), |answer| {
            cosmic::Action::App(Message::Answered(answer))
        })
    }

    fn toast(&mut self, text: &str, undo: Option<u64>) -> Task<Message> {
        let mut toast = widget::toaster::Toast::new(text.to_owned());
        if let Some(id) = undo {
            toast = self
                .toasts
                .with_undo(toast, move |toast| Message::Undo(toast, id));
        }
        self.toasts.push(toast).map(cosmic::Action::App)
    }

    fn failed(&mut self, error: &str) {
        eprintln!("Downloads: {error}");
        if self.cards.is_empty() {
            self.cards.push(Card::new(
                tr("Downloads"),
                failure::known(tr("The downloads could not be reached.").to_owned()),
                Message::CloseDialog,
            ));
        }
    }

    fn act(&mut self, id: u64, act: Act) -> Task<Message> {
        self.menu = None;
        let Some(line) = self.line(id).cloned() else {
            return Task::none();
        };
        let path = line.item.path();
        match act {
            Act::Open => list::open_file(&path),
            Act::ShowInFolder => list::show_in_folder(&path),
            Act::Pause => return App::ask(downloads_client::command("pause", id)),
            Act::Resume => return App::ask(downloads_client::command("resume", id)),
            Act::First => return App::ask(downloads_client::command("first", id)),
            // A torrent that arrived then went: Add links, to look at it again
            Act::Again if line.item.torrent.is_some() && line.item.state == State::Done => {
                return downloads_add::open(self, &line.item.link);
            }
            Act::Again => return App::ask(downloads_client::command("again", id)),
            Act::Stop => {
                if line.item.state == State::Running || line.item.got > 0 {
                    self.dialog = Some(Dialog::Stop(id));
                } else {
                    return App::ask(downloads_client::command("stop", id));
                }
            }
            Act::Forget => {
                if self.details == Some(id) {
                    self.details = None;
                    self.set_show_context(false);
                }
                let forget = App::ask(downloads_client::command("forget", id));
                let toast = self.toast(tr("Removed from the list."), Some(id));
                return Task::batch([forget, toast]);
            }
            Act::Trash => {
                let target = path.clone();
                return Task::perform(trash(target), move |result| {
                    cosmic::Action::App(Message::Trashed(id, result))
                });
            }
            Act::CopyLink => {
                let copy = cosmic::iced::clipboard::write(line.item.link.clone());
                let toast = self.toast(tr("Address copied."), None);
                return Task::batch([copy, toast]);
            }
            Act::OpenLink => process::spawn("xdg-open", &[&line.item.link]),
            Act::NewLink => return downloads_add::open(self, ""),
            Act::FreeSpace => process::spawn(TOOLS, &["--tool", "space"]),
        }
        Task::none()
    }

    /// Torrents from the browser or Files, and a browser's link when Add
    /// links asks where to save it: in Add links, after the links already
    /// typed there
    fn open_links(&mut self, links: &[String]) -> Task<Message> {
        if links.is_empty() {
            return Task::none();
        }
        let mut text =
            downloads_add::adding(self, None).map_or(String::new(), |adding| adding.links.text());
        for link in links {
            text.push('\n');
            text.push_str(link);
        }
        downloads_add::open(self, &text)
    }

    /// Escape and Cancel. On a question asked over Add links, back to its
    /// links (Escape on the one about videos is Not now)
    fn close_dialog(&mut self) {
        self.dialog = match self.dialog.take() {
            Some(Dialog::Videos(Some(mut adding))) => {
                adding.declined = true;
                Some(Dialog::Add(adding))
            }
            Some(Dialog::Duplicate { adding, .. }) => Some(Dialog::Add(adding)),
            _ => None,
        };
    }

    fn select(&mut self, page: Page) {
        self.page = page;
        self.connecting.clear();
        self.sort = Sort::Newest;
        let entry = self
            .nav
            .iter()
            .find(|&id| self.nav.data::<Page>(id) == Some(&page));
        if let Some(entry) = entry {
            self.nav.activate(entry);
        }
    }
}

/// To the trash, never deleted: it can come back from there
async fn trash(path: PathBuf) -> Result<(), String> {
    let output = tokio::process::Command::new("gio")
        .arg("trash")
        .arg("--")
        .arg(&path)
        .output()
        .await
        .map_err(|error| error.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

fn menu() -> widget::nav_bar::Model {
    let mut model = widget::nav_bar::Model::default();
    for (page, title, icon, apart) in [
        (
            Page::All,
            "All downloads",
            "folder-download-symbolic",
            false,
        ),
        (
            Page::Kind(Kind::Video),
            "Videos",
            "video-x-generic-symbolic",
            true,
        ),
        (
            Page::Kind(Kind::Music),
            "Music",
            "audio-x-generic-symbolic",
            false,
        ),
        (
            Page::Kind(Kind::Picture),
            "Pictures",
            "image-x-generic-symbolic",
            false,
        ),
        (
            Page::Kind(Kind::Document),
            "Documents",
            "x-office-document-symbolic",
            false,
        ),
        (
            Page::Kind(Kind::Other),
            "Other files",
            "package-x-generic-symbolic",
            false,
        ),
        (Page::Browsers, "Browsers", "web-browser-symbolic", true),
        (
            Page::Notifications,
            "Notifications",
            "notification-symbolic",
            false,
        ),
        (
            Page::Settings,
            "Settings",
            "preferences-system-symbolic",
            false,
        ),
    ] {
        let entry = model
            .insert()
            .text(tr(title))
            .icon(widget::icon::from_name(icon).size(16).icon())
            .data(page)
            .divider_above(apart);
        if page == Page::All {
            entry.activate();
        }
    }
    model
}

/// A magnet link or a .torrent the app was started with (from the
/// browser, or a file opened in Files). Nothing else is taken
#[derive(Clone, Debug, Default)]
pub struct Flags {
    open: Option<String>,
    links: Vec<String>,
}

impl Flags {
    fn from_args() -> Flags {
        let links: Vec<String> = std::env::args()
            .skip(1)
            .map(|arg| downloads_client::torrent_link(&arg))
            .filter(|link| downloads_client::is_torrent(link) || list::is_web_link(link))
            .take(MOST_OPENED)
            .collect();
        Flags {
            open: (!links.is_empty()).then(|| OPEN.to_owned()),
            links,
        }
    }
}

/// The action that brings links to the window already open, and how
/// many it takes (as many as the engine looks at)
const OPEN: &str = "open";
const MOST_OPENED: usize = 50;

impl cosmic::app::CosmicFlags for Flags {
    type SubCommand = String;
    type Args = Vec<String>;

    fn action(&self) -> Option<&String> {
        self.open.as_ref()
    }

    fn args(&self) -> Vec<&str> {
        self.links.iter().map(String::as_str).collect()
    }
}

impl Application for App {
    type Executor = executor::Default;
    type Flags = Flags;
    type Message = Message;
    const APP_ID: &'static str = list::APP_ID;

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(core: Core, flags: Flags) -> (Self, Task<Message>) {
        let mut app = App {
            core,
            nav: menu(),
            page: Page::All,
            query: String::new(),
            sort: Sort::Newest,
            snapshot: None,
            lost: false,
            lost_card: None,
            menu: None,
            menu_at: 0,
            details: None,
            technical: false,
            dialog: None,
            toasts: Toasts::new(Message::CloseToast),
            cards: Vec::new(),
            offset: downloads_client::utc_offset(),
            width: 1000.0,
            torrent_files: None,
            connecting: Vec::new(),
            folder_refused: false,
            add_folder: None,
        };
        app.set_header_title(tr("Downloads").to_owned());
        let title = match app.core.main_window_id() {
            Some(id) => app.set_window_title(tr("Downloads").to_owned(), id),
            None => Task::none(),
        };
        if flags.links.is_empty() {
            return (app, title);
        }
        let open = downloads_add::open(&mut app, &flags.links.join("\n"));
        (app, Task::batch([title, open]))
    }

    /// Escape: closes the line's menu, a dialog, the details
    fn on_escape(&mut self) -> Task<Message> {
        if self.menu.is_some() {
            self.menu = None;
        } else if !self.cards.is_empty() {
            // (the dialog under it stays, with what was typed)
            failure::step_back(&mut self.cards);
        } else if matches!(self.dialog, Some(Dialog::Torrents(Some(_)))) {
            // As "Not now": back to Add links, the torrents aside
            return downloads_add_torrent::update(self, TorrentMessage::Answer(false));
        } else if self.dialog.is_some() {
            self.close_dialog();
        } else if self.details.is_some() {
            self.details = None;
            self.set_show_context(false);
        } else if !self.query.is_empty() {
            self.query.clear();
        }
        Task::none()
    }

    fn on_close_requested(&self, id: window::Id) -> Option<Message> {
        sterenn_apps::quit_if_main(&self.core, id);
        None
    }

    fn nav_model(&self) -> Option<&widget::nav_bar::Model> {
        Some(&self.nav)
    }

    /// Another start of the app: the window comes to the front, with the
    /// torrents it was started with in Add links
    fn dbus_activation(&mut self, message: cosmic::dbus_activation::Message) -> Task<Message> {
        use cosmic::dbus_activation::Details;
        let links: Vec<String> = match message.msg {
            Details::ActivateAction { action, args } if action == OPEN => args,
            Details::Open { url } => url.into_iter().map(String::from).collect(),
            _ => Vec::new(),
        };
        let links: Vec<String> = links
            .iter()
            .map(|link| downloads_client::torrent_link(link))
            .filter(|link| downloads_client::is_torrent(link) || list::is_web_link(link))
            .take(MOST_OPENED)
            .collect();
        let open = self.open_links(&links);
        Task::batch([
            open,
            sterenn_apps::front::to_front(&self.core, Self::APP_ID),
        ])
    }

    fn on_window_resize(&mut self, id: window::Id, width: f32, _height: f32) {
        if self.core.main_window_is(id) {
            self.width = width;
        }
    }

    fn nav_bar(&self) -> Option<Element<'_, cosmic::Action<Message>>> {
        downloads_view::nav_bar(self, &self.nav)
    }

    fn on_nav_select(&mut self, id: widget::nav_bar::Id) -> Task<Message> {
        if let Some(page) = self.nav.data::<Page>(id).copied() {
            self.query.clear();
            self.select(page);
            self.menu = None;
        }
        page_keys::scroll(PageKey::Home, Message::Keys)
    }

    fn header_center(&self) -> Vec<Element<'_, Message>> {
        vec![sterenn_apps::space_key::text_field(
            widget::search_input(tr("Search a file or a site"), self.query.as_str())
                .id(search_id())
                .on_input(Message::Search)
                .on_clear(Message::Search(String::new()))
                .width(cosmic::iced::Length::Fixed(340.0))
                .into(),
        )]
    }

    fn context_drawer(&self) -> Option<cosmic::app::context_drawer::ContextDrawer<'_, Message>> {
        let id = self.details?;
        let line = self.line(id)?;
        Some(
            cosmic::app::context_drawer::context_drawer(
                downloads_panels::details(self, line),
                Message::Details(None),
            )
            .title(tr("Details")),
        )
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        let menu = self.menu;
        let task = self.handle(message);
        downloads_menu::after(self, menu, task)
    }

    fn subscription(&self) -> Subscription<Message> {
        // Ctrl + F searches, Ctrl + V adds the links copied. Back as in a web
        // browser
        let keys = event::listen_with(|event, status, _| match event {
            _ if page_keys::is_back(&event, status) => Some(Message::Back),
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Character(key),
                modifiers,
                ..
            }) if modifiers.control() && status == event::Status::Ignored => match key.as_str() {
                "f" => Some(Message::FocusSearch),
                "v" => Some(Message::Paste),
                _ => None,
            },
            _ => None,
        });
        Subscription::batch([
            Subscription::run(downloads_client::watch).map(Message::Watched),
            keys,
            page_keys::keys().map(Message::Keys),
            match self.menu {
                Some(_) => menu_keys::keys().map(Message::MenuKey),
                None => Subscription::none(),
            },
        ])
    }

    fn view(&self) -> Element<'_, Message> {
        let page = downloads_view::page(self);
        let page = widget::dnd_destination::dnd_destination(
            page,
            vec![
                "text/uri-list".into(),
                "text/x-moz-url".into(),
                "text/plain;charset=utf-8".into(),
                "text/plain".into(),
            ],
        )
        .on_finish(|_, data, _, _, _| Message::Dropped(data));
        self.toasts.over(page)
    }

    fn dialog(&self) -> Option<Element<'_, Message>> {
        let dialog = match self.cards.first() {
            Some(card) => Some(card.dialog(Message::Card)),
            None => downloads_dialogs::dialog(self),
        };
        dialog.map(sterenn_apps::space_key::in_dialog)
    }
}

impl App {
    /// What each message does (update(): then the keyboard of a line's menu)
    fn handle(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Watched(Watched::List(snapshot)) => {
                let entries = downloads_menu::labels(self);
                self.snapshot = Some(*snapshot);
                self.lost = false;
                self.lost_card = None;
                // A line removed by the engine takes its menu and details
                // along. So does one whose menu changes, as when its download
                // ends: libcosmic loses the state of buttons with an id when
                // their list changes, and the window ends
                if downloads_menu::labels(self) != entries {
                    self.menu = None;
                }
                if self.details.is_some_and(|id| self.line(id).is_none()) {
                    self.details = None;
                    self.set_show_context(false);
                }
            }
            Message::Watched(Watched::Lost) => {
                self.lost = true;
                if self.snapshot.is_none() && self.lost_card.is_none() {
                    return Task::perform(downloads_client::state(), |state| {
                        cosmic::Action::App(Message::Lost(state))
                    });
                }
            }
            Message::Lost(state) => {
                if self.lost && self.snapshot.is_none() {
                    self.lost_card.get_or_insert_with(|| {
                        Card::new(tr("Downloads"), failure::local(&state), Message::Restart)
                    });
                }
            }
            Message::Restart => {
                (self.lost, self.lost_card) = (false, None);
                return Task::perform(downloads_client::restart(), |()| cosmic::Action::None);
            }
            Message::LostCard(message) => {
                let action = self.lost_card.as_mut().map(|card| card.update(message));
                if let Some(CardAction::Retry(retry)) = action {
                    return self.handle(retry);
                }
            }
            Message::Search(words) => {
                self.query = words;
                self.menu = None;
            }
            Message::FocusSearch => return widget::text_input::focus(search_id()),
            Message::Help => sterenn_apps::open_guide("docs/apps/#downloads"),
            Message::Sort(n) => {
                self.sort = [Sort::Newest, Sort::Largest, Sort::Name]
                    .get(n)
                    .copied()
                    .unwrap_or(Sort::Newest);
            }
            Message::Row(id, act) => return self.act(id, act),
            Message::Menu(id) => self.menu = id,
            Message::MenuKey(key) => return downloads_menu::key(self, key),
            Message::Details(id) => {
                self.menu = None;
                self.details = id;
                self.technical = false;
                self.set_show_context(id.is_some());
                if let Some(id) = id {
                    return downloads_add_torrent::details_opened(self, id);
                }
            }
            Message::Technical(on) => self.technical = on,
            Message::PauseAll(pause) => {
                let what = if pause { "pause_all" } else { "resume_all" };
                return App::ask(json!({ "do": what }));
            }
            Message::ShowAll => {
                self.query.clear();
                self.menu = None;
                self.select(Page::All);
                return page_keys::scroll(PageKey::Home, Message::Keys);
            }
            Message::AddLinks(text) => return downloads_add::open(self, &text),
            Message::Paste => {
                if self.dialog.is_some() {
                    return Task::none();
                }
                return cosmic::iced::clipboard::read()
                    .map(|text| cosmic::Action::App(Message::Pasted(text)));
            }
            Message::Pasted(Some(text)) if !downloads_client::links_in(&text).is_empty() => {
                return downloads_add::open(self, &text);
            }
            Message::Pasted(_) => {}
            Message::Dropped(data) => {
                // A link dropped from a browser (text/uri-list, or text)
                let text = String::from_utf8_lossy(&data).into_owned();
                if self.dialog.is_none() && !downloads_client::links_in(&text).is_empty() {
                    return downloads_add::open(self, &text);
                }
            }
            Message::Edit(_)
            | Message::Look(_)
            | Message::Looked(..)
            | Message::Download
            | Message::Video(_)
            | Message::ShowDuplicate
            | Message::DownloadAgain => return downloads_add::update(self, message),
            Message::Torrent(message) => return downloads_add_torrent::update(self, message),
            Message::Tool(why) => {
                let allowed = self
                    .snapshot
                    .as_ref()
                    .is_some_and(|snapshot| snapshot.settings.videos);
                if !allowed {
                    self.dialog = Some(Dialog::Videos(None));
                    return Task::none();
                }
                return Task::perform(
                    downloads_client::ask_waiting(
                        json!({ "do": "tool", "why": why }),
                        downloads_add::FETCH_WAIT,
                    ),
                    |answer| cosmic::Action::App(Message::Answered(answer)),
                );
            }
            Message::StopConfirmed => {
                if let Some(Dialog::Stop(id)) = self.dialog {
                    self.close_dialog();
                    return App::ask(downloads_client::command("stop", id));
                }
            }
            Message::ClearAsk => self.dialog = Some(Dialog::Clear),
            Message::ClearConfirmed => {
                self.close_dialog();
                return App::ask(json!({ "do": "clear" }));
            }
            Message::Room(on) => return App::ask(json!({ "do": "set", "room": on })),
            Message::Awake(on) => return App::ask(json!({ "do": "set", "awake": on })),
            Message::Take(on) => return App::ask(json!({ "do": "set", "take": on })),
            Message::Minimum(at) => {
                return App::ask(json!({ "do": "set", "minimum": list::MINIMUMS[at] }));
            }
            Message::Folder(message) => return downloads_folder::update(self, message),
            Message::TellStart(on) => return App::ask(json!({ "do": "set", "tell_start": on })),
            Message::TellArrival(on) => {
                return App::ask(json!({ "do": "set", "tell_arrival": on }));
            }
            Message::Private(on) => return App::ask(json!({ "do": "set", "private": on })),
            Message::Connect(browser) => {
                let request = json!({ "do": "connect", "browser": browser });
                return Task::perform(downloads_client::ask(request), move |answer| {
                    let ok = answer.is_ok_and(|answer| answer["ok"] == true);
                    cosmic::Action::App(Message::Connected(browser.clone(), ok))
                });
            }
            Message::Connected(browser, ok) => {
                if !ok {
                    self.connecting.retain(|id| *id != browser);
                    // (the card every window uses, Try again connects again)
                    let name = browser_list::browser_name(&browser);
                    self.cards.push(Card::new(
                        tr("Connect…"),
                        failure::known(fill(tr("{} could not be opened."), name)),
                        Message::Connect(browser),
                    ));
                    return Task::none();
                }
                if !self.connecting.contains(&browser) {
                    self.connecting.push(browser);
                }
            }
            Message::Send(on) => return App::ask(json!({ "do": "set", "send": on })),
            Message::CloseDialog => self.close_dialog(),
            Message::Answered(Ok(_)) => {}
            Message::Added(left, failed) => {
                downloads_add::left_aside(self, &left, failed.as_deref());
            }
            Message::Answered(Err(error)) => self.failed(&error),
            Message::Trashed(id, Ok(())) => {
                let forget = App::ask(downloads_client::command("forget", id));
                let path = self.line(id).map(|line| line.item.path());
                let mut toast = widget::toaster::Toast::new(tr("Moved to the trash."));
                if let Some(path) = path {
                    toast = self.toasts.with_undo(toast, move |toast| {
                        Message::Untrash(toast, id, path.clone())
                    });
                }
                let toast = self.toasts.push(toast).map(cosmic::Action::App);
                return Task::batch([forget, toast]);
            }
            Message::Untrash(toast, id, path) => {
                self.toasts.remove(toast);
                match downloads_trash::restore(&path) {
                    Ok(()) => return App::ask(downloads_client::command("restore", id)),
                    Err(error) => self.cards.push(Card::new(
                        tr("Undo"),
                        failure::local(&error),
                        Message::CloseDialog,
                    )),
                }
            }
            Message::Trashed(_, Err(error)) => {
                self.cards.push(Card::new(
                    tr("Move to the trash"),
                    failure::local(&error),
                    Message::CloseDialog,
                ));
            }
            Message::Undo(toast, id) => {
                self.toasts.remove(toast);
                return App::ask(downloads_client::command("restore", id));
            }
            Message::CloseToast(id) => self.toasts.remove(id),
            Message::Keys(key) => return page_keys::scroll(key, Message::Keys),
            // Back: what Escape closes first, then the list of everything
            Message::Back => {
                if self.menu.is_none()
                    && self.dialog.is_none()
                    && self.cards.is_empty()
                    && self.details.is_none()
                    && self.query.is_empty()
                {
                    self.select(Page::All);
                    return Task::none();
                }
                return self.on_escape();
            }
            Message::Card(message) => {
                let Some(card) = self.cards.first_mut() else {
                    return Task::none();
                };
                match card.update(message) {
                    CardAction::None => {}
                    CardAction::Close | CardAction::Retry(Message::CloseDialog) => {
                        self.cards.remove(0);
                    }
                    CardAction::Retry(retry) => {
                        self.cards.remove(0);
                        return self.handle(retry);
                    }
                }
            }
        }
        Task::none()
    }
}

#[cfg(test)]
mod fits_check;
#[cfg(test)]
mod press_check;
#[cfg(test)]
mod use_check;

#[cfg(test)]
#[path = "downloads_fits_tests.rs"]
mod fits_tests;

#[cfg(test)]
#[path = "downloads_use_tests.rs"]
mod use_tests;
