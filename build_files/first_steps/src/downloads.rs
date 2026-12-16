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
use cosmic::iced::{Event, Limits, Subscription, event, keyboard, mouse, window};
use cosmic::widget::{self, text_editor, toaster::Toasts};
use cosmic::{Application, ApplicationExt, Element, executor};
use downloads_client::{Line, Looked, Page, Snapshot, Sort, Watched};
use serde_json::{Value, json};
use std::path::PathBuf;
use sterenn_apps::downloads_list::{self as list, Kind, State};
use sterenn_apps::failure::{self, Card, CardAction, CardMessage};
use sterenn_apps::page_keys::{self, PageKey};
use sterenn_apps::{i18n, process, units};

mod downloads_client;
mod downloads_dialogs;
mod downloads_menu;
mod downloads_panels;
mod downloads_view;

use i18n::tr;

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
    "Search a file or a site",
    "Removed from the list.",
    "Undo",
    "Moved to the trash.",
    "Address copied.",
    "The downloads could not be reached.",
    "Move to the trash",
    // (the shared style's name of a chosen entry)
    "{}, current choice",
];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    i18n::init(&i18n::DOWNLOADS);
    if std::env::args().skip(1).any(|arg| arg == "--check") {
        std::process::exit(if checked() { 0 } else { 1 });
    }
    let settings = Settings::default()
        .size(cosmic::iced::Size::new(1000.0, 760.0))
        .size_limits(Limits::NONE.min_width(640.0).min_height(480.0));
    cosmic::app::run::<App>(settings, ())?;
    Ok(())
}

/// Every text of the window and the engine is in the catalog, translated
fn checked() -> bool {
    let texts: Vec<&str> = [
        TEXTS,
        downloads_view::TEXTS,
        downloads_dialogs::TEXTS,
        list::ENGINE_TEXTS,
        failure::TEXTS,
        units::TEXTS,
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
    Add {
        links: text_editor::Content<cosmic::Renderer>,
        /// Grows with each change of the text: only the last look counts
        typed: u64,
        looked: Option<Vec<Looked>>,
        looking: bool,
    },
    /// Some of the files are already here
    Duplicate { looked: Vec<Looked> },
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
    Sort(usize),
    Row(u64, Act),
    /// A line's menu, open or closed
    Menu(Option<u64>),
    Details(Option<u64>),
    Technical(bool),
    PauseAll(bool),
    /// "Add links", with what is already in the field
    AddLinks(String),
    Paste,
    Pasted(Option<String>),
    Dropped(Vec<u8>),
    Edit(text_editor::Action),
    Look(u64),
    Looked(u64, Result<Vec<Looked>, String>),
    Download,
    ShowDuplicate,
    DownloadAgain,
    StopConfirmed,
    ClearAsk,
    ClearConfirmed,
    Room(bool),
    Awake(bool),
    Take(bool),
    CloseDialog,
    /// The engine's answer to a request
    Answered(Result<Value, String>),
    Trashed(u64, Result<(), String>),
    Undo(widget::ToastId, u64),
    CloseToast(widget::ToastId),
    Keys(PageKey),
    Card(CardMessage),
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
    pub(crate) menu: Option<u64>,
    pub(crate) details: Option<u64>,
    pub(crate) technical: bool,
    pub(crate) dialog: Option<Dialog>,
    toasts: Toasts<Message>,
    cards: Vec<Card<Message>>,
    /// The time zone, for the days of the list
    pub(crate) offset: i64,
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

    pub(crate) fn line(&self, id: u64) -> Option<&Line> {
        self.lines().iter().find(|line| line.item.id == id)
    }

    /// Sends a request to the engine; its answer comes back as Answered
    fn ask(request: Value) -> Task<Message> {
        Task::perform(downloads_client::ask(request), |answer| {
            cosmic::Action::App(Message::Answered(answer))
        })
    }

    fn toast(&mut self, text: &str, undo: Option<u64>) -> Task<Message> {
        let mut toast = widget::toaster::Toast::new(text.to_owned());
        if let Some(id) = undo {
            toast = toast
                .action(tr("Undo").to_owned(), move |toast| Message::Undo(toast, id))
                .duration(widget::toaster::Duration::Long);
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

    fn open_add(&mut self, text: &str) -> Task<Message> {
        let links = downloads_client::links_in(text);
        let typed = links.join("\n");
        let content = text_editor::Content::with_text(&typed);
        self.dialog = Some(Dialog::Add {
            links: content,
            typed: 1,
            looked: None,
            looking: false,
        });
        let focus = cosmic::iced::widget::operation::focus(cosmic::widget::Id::new(
            downloads_dialogs::LINKS,
        ));
        if links.is_empty() {
            focus
        } else {
            Task::batch([focus, self.look_soon(1)])
        }
    }

    /// Looks at the links once the typing stops
    fn look_soon(&self, typed: u64) -> Task<Message> {
        Task::perform(
            tokio::time::sleep(std::time::Duration::from_millis(600)),
            move |()| cosmic::Action::App(Message::Look(typed)),
        )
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
            Act::NewLink => return self.open_add(""),
            Act::FreeSpace => process::spawn(TOOLS, &["--tool", "space"]),
        }
        Task::none()
    }

    fn close_dialog(&mut self) {
        self.dialog = None;
    }

    /// "Download" in Add links: the files already here ask first
    fn download(&mut self) -> Task<Message> {
        let Some(Dialog::Add {
            looked: Some(looked),
            ..
        }) = &self.dialog
        else {
            return Task::none();
        };
        let looked: Vec<Looked> = looked
            .iter()
            .filter(|look| look.problem.is_empty() || look.problem == downloads_dialogs::OFFLINE)
            .cloned()
            .collect();
        if looked.iter().any(|look| look.duplicate.is_some()) {
            self.dialog = Some(Dialog::Duplicate { looked });
            return Task::none();
        }
        self.add(looked.iter().map(|look| look.link.clone()).collect())
    }

    fn add(&mut self, links: Vec<String>) -> Task<Message> {
        self.close_dialog();
        if links.is_empty() {
            return Task::none();
        }
        // Back to the list, where the new lines show
        self.query.clear();
        self.select(Page::All);
        App::ask(json!({ "do": "add", "links": links }))
    }

    fn select(&mut self, page: Page) {
        self.page = page;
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
        (
            Page::Settings,
            "Settings",
            "preferences-system-symbolic",
            true,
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

impl Application for App {
    type Executor = executor::Default;
    type Flags = ();
    type Message = Message;
    const APP_ID: &'static str = list::APP_ID;

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(core: Core, _: ()) -> (Self, Task<Message>) {
        let mut app = App {
            core,
            nav: menu(),
            page: Page::All,
            query: String::new(),
            sort: Sort::Newest,
            snapshot: None,
            lost: false,
            menu: None,
            details: None,
            technical: false,
            dialog: None,
            toasts: Toasts::new(Message::CloseToast),
            cards: Vec::new(),
            offset: downloads_client::utc_offset(),
        };
        app.set_header_title(tr("Downloads").to_owned());
        let title = match app.core.main_window_id() {
            Some(id) => app.set_window_title(tr("Downloads").to_owned(), id),
            None => Task::none(),
        };
        (app, title)
    }

    /// Escape: closes the line's menu, a dialog, the details
    fn on_escape(&mut self) -> Task<Message> {
        if self.menu.is_some() {
            self.menu = None;
        } else if !self.cards.is_empty() || self.dialog.is_some() {
            self.cards.clear();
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

    fn nav_bar(&self) -> Option<Element<'_, cosmic::Action<Message>>> {
        downloads_view::nav_bar(self, &self.nav)
    }

    fn on_nav_select(&mut self, id: widget::nav_bar::Id) -> Task<Message> {
        if let Some(page) = self.nav.data::<Page>(id).copied() {
            self.query.clear();
            self.select(page);
            self.menu = None;
        }
        page_keys::scroll(PageKey::Home)
    }

    fn header_center(&self) -> Vec<Element<'_, Message>> {
        vec![
            widget::search_input(tr("Search a file or a site"), self.query.as_str())
                .id(search_id())
                .on_input(Message::Search)
                .on_clear(Message::Search(String::new()))
                .width(cosmic::iced::Length::Fixed(340.0))
                .into(),
        ]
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
        match message {
            Message::Watched(Watched::List(snapshot)) => {
                self.snapshot = Some(*snapshot);
                self.lost = false;
                // A line removed by the engine takes its menu and details along
                if self.menu.is_some_and(|id| self.line(id).is_none()) {
                    self.menu = None;
                }
                if self.details.is_some_and(|id| self.line(id).is_none()) {
                    self.details = None;
                    self.set_show_context(false);
                }
            }
            Message::Watched(Watched::Lost) => self.lost = true,
            Message::Search(words) => {
                self.query = words;
                self.menu = None;
            }
            Message::FocusSearch => return widget::text_input::focus(search_id()),
            Message::Sort(n) => {
                self.sort = [Sort::Newest, Sort::Largest, Sort::Name]
                    .get(n)
                    .copied()
                    .unwrap_or(Sort::Newest);
            }
            Message::Row(id, act) => return self.act(id, act),
            Message::Menu(id) => self.menu = id,
            Message::Details(id) => {
                self.menu = None;
                self.details = id;
                self.technical = false;
                self.set_show_context(id.is_some());
            }
            Message::Technical(on) => self.technical = on,
            Message::PauseAll(pause) => {
                let what = if pause { "pause_all" } else { "resume_all" };
                return App::ask(json!({ "do": what }));
            }
            Message::AddLinks(text) => return self.open_add(&text),
            Message::Paste => {
                if self.dialog.is_some() {
                    return Task::none();
                }
                return cosmic::iced::clipboard::read()
                    .map(|text| cosmic::Action::App(Message::Pasted(text)));
            }
            Message::Pasted(Some(text)) if !downloads_client::links_in(&text).is_empty() => {
                return self.open_add(&text);
            }
            Message::Pasted(_) => {}
            Message::Dropped(data) => {
                // A link dropped from a browser (text/uri-list, or text)
                let text = String::from_utf8_lossy(&data).into_owned();
                if self.dialog.is_none() && !downloads_client::links_in(&text).is_empty() {
                    return self.open_add(&text);
                }
            }
            Message::Edit(action) => {
                if let Some(Dialog::Add {
                    links,
                    typed,
                    looked,
                    ..
                }) = &mut self.dialog
                {
                    let edits = action.is_edit();
                    links.perform(action);
                    if edits {
                        *typed += 1;
                        *looked = None;
                        let typed = *typed;
                        return self.look_soon(typed);
                    }
                }
            }
            Message::Look(at) => {
                if let Some(Dialog::Add {
                    links,
                    typed,
                    looking,
                    looked,
                }) = &mut self.dialog
                    && *typed == at
                {
                    let found = downloads_client::links_in(&links.text());
                    if found.is_empty() {
                        *looked = Some(Vec::new());
                        return Task::none();
                    }
                    *looking = true;
                    return Task::perform(
                        downloads_client::ask(json!({ "do": "look", "links": found })),
                        move |answer| {
                            cosmic::Action::App(Message::Looked(
                                at,
                                answer.map(|answer| Looked::read(&answer)),
                            ))
                        },
                    );
                }
            }
            Message::Looked(at, result) => {
                if let Some(Dialog::Add {
                    typed,
                    looked,
                    looking,
                    ..
                }) = &mut self.dialog
                    && *typed == at
                {
                    *looking = false;
                    match result {
                        Ok(found) => *looked = Some(found),
                        Err(error) => {
                            *looked = None;
                            self.failed(&error);
                        }
                    }
                }
            }
            Message::Download => return self.download(),
            Message::ShowDuplicate => {
                let Some(Dialog::Duplicate { looked }) = &self.dialog else {
                    return Task::none();
                };
                if let Some(path) = looked.iter().find_map(|look| look.duplicate.clone()) {
                    list::show_in_folder(&path);
                }
                // The other files come all the same
                let others: Vec<String> = looked
                    .iter()
                    .filter(|look| look.duplicate.is_none())
                    .map(|look| look.link.clone())
                    .collect();
                return self.add(others);
            }
            Message::DownloadAgain => {
                let Some(Dialog::Duplicate { looked }) = &self.dialog else {
                    return Task::none();
                };
                let links = looked.iter().map(|look| look.link.clone()).collect();
                return self.add(links);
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
            Message::CloseDialog => {
                self.close_dialog();
                if !self.cards.is_empty() {
                    self.cards.remove(0);
                }
            }
            Message::Answered(Ok(_)) => {}
            Message::Answered(Err(error)) => self.failed(&error),
            Message::Trashed(id, Ok(())) => {
                let forget = App::ask(downloads_client::command("forget", id));
                let toast = self.toast(tr("Moved to the trash."), None);
                return Task::batch([forget, toast]);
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
            Message::Keys(key) => return page_keys::scroll(key),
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
                    CardAction::Close | CardAction::Retry(_) => {
                        self.cards.remove(0);
                    }
                }
            }
        }
        Task::none()
    }

    fn subscription(&self) -> Subscription<Message> {
        // Ctrl + F searches, Ctrl + V adds the links copied
        // Back as in a web browser: Alt + Left, the mouse's back button
        let keys = event::listen_with(|event, status, _| match event {
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Character(key),
                modifiers,
                ..
            }) if modifiers.control() && status == event::Status::Ignored => match key.as_str() {
                "f" => Some(Message::FocusSearch),
                "v" => Some(Message::Paste),
                _ => None,
            },
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::ArrowLeft),
                modifiers,
                ..
            }) if modifiers.alt() && status == event::Status::Ignored => Some(Message::Back),
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Back)) => Some(Message::Back),
            _ => None,
        });
        Subscription::batch([
            Subscription::run(downloads_client::watch).map(Message::Watched),
            keys,
            page_keys::keys().map(Message::Keys),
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
        sterenn_apps::space_key::like_enter(widget::toaster(&self.toasts, page))
    }

    fn dialog(&self) -> Option<Element<'_, Message>> {
        let dialog = match self.cards.first() {
            Some(card) => Some(card.dialog(Message::Card)),
            None => downloads_dialogs::dialog(self),
        };
        dialog.map(sterenn_apps::space_key::like_enter)
    }
}

/// The room on the disk, and what the downloads take
pub(crate) fn space(app: &App) -> Option<(u64, u64, u64)> {
    let snapshot = app.snapshot.as_ref()?;
    let taken = snapshot
        .lines
        .iter()
        .filter(|line| !line.gone)
        .map(|line| match line.item.state {
            State::Done => line.item.size.unwrap_or(0),
            _ => line.item.got,
        })
        .sum();
    (snapshot.total > 0).then_some((snapshot.free, snapshot.total, taken))
}
