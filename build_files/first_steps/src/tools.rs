// Control Center: what people would otherwise do with commands (ujust,
// bootc…), as tools named after what they want to do, under a menu of a
// few themes (tools_menu.rs). This file is the window: it owns the pages,
// one toaster and the failure dialog, and hands each tool to the page
// that holds its code.
//
// Each button runs the same program as the matching ujust command, so the
// terminal and the window do the same thing. No notification about
// updates: the system looks after itself. The tools, their pages and the
// command line are in docs/architecture.md.

use common::{Back, Summary, ToastAsk, dim_caption, fill};
use cosmic::app::{Core, Settings, Task};
use cosmic::iced::core::text::Wrapping;
use cosmic::iced::{Alignment, Length, Limits};
use cosmic::widget::{self, text, toaster::Toasts};
use cosmic::{Application, ApplicationExt, Apply, Element, cosmic_theme, executor, theme};
use failure::{Card, CardAction, CardMessage, Failed};

/// The first steps tour, opened again from When something is wrong
const TOUR: &str = "/usr/libexec/sterenn-tour";
/// The Parental controls app (its own window: its row on Your computer
/// opens it)
const PARENTAL: &str = "/usr/libexec/sterenn-parental-controls";

// What the apps share (lib.rs), reached from this program's own modules as
// crate::failure, crate::i18n...
use sterenn_apps::{
    apps, devtools, display_size, edition, failure, flatpaks, hardware, i18n, layout, network,
    own_apps, page_keys, process, style, system, toggle, units, web_apps,
};

mod ai;
mod board;
mod common;
mod disks;
mod help;
mod housekeeping;
mod maintenance;
mod more;
mod overview;
mod phone_link;
mod quick;
#[cfg(test)]
mod text_width;
mod tool_list;
mod tool_steps;
mod tools_account;
mod tools_backup;
mod tools_details;
mod tools_menu;
mod tools_phone;
mod tools_picture;
mod tools_remote;
mod tools_status;
mod tools_view;
mod transfer;
mod update_progress;
mod updates_checked;
mod updates_page;
mod updates_status;
mod webapp_folder;
mod webapp_icons;
mod webapp_launcher;
mod webapp_site;
mod webapps;
mod when;
use i18n::tr;
pub use tool_list::{SECTIONS, Section, Tool};
use tools_view::*;

/// The window's own texts; each page lists its own, and the tools theirs
/// (tool_list.rs)
const TEXTS: &[&str] = &[
    "Control Center",
    SWITCH_USER_FAILED,
    "A padlock marks what asks for {}’s password.",
    "A padlock marks what asks for the password of a parent or an administrator.",
    "Open the guide",
    "First steps again",
    "Help on this tool",
    "Installed.",
    // The repair tile's caption: one short line
    "{} app removed. Put it back?",
    "{} apps removed. Put them back?",
];

/// What `sterenn-switch-user` says when it cannot lock the screen
const SWITCH_USER_FAILED: &str = "Could not switch user: the screen could not be locked. Lock it with Super + Escape, then choose Switch user.";

/// `sterenn-tools --switch-user-failed`, run by /usr/libexec/sterenn-switch-user
/// when the screen could not be locked: says so in the session's language, in
/// a notification and on the error output. The script has no translations of
/// its own: the text is in the catalog, checked like every other one.
fn switch_user_failed() -> i32 {
    let message = i18n::tr(SWITCH_USER_FAILED);
    eprintln!("{message}");
    let sent = std::process::Command::new("notify-send")
        .args([
            "--app-name=COSMIC",
            "--icon=dialog-warning-symbolic",
            message,
        ])
        .stdin(std::process::Stdio::null())
        .status();
    if let Err(error) = sent {
        eprintln!("notify-send: {error}");
    }
    1
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    i18n::init(&i18n::TOOLS);
    let args: Vec<String> = std::env::args().collect();
    let options = &args[1..];
    if options.iter().any(|arg| arg == "--check") {
        let texts: Vec<&str> = [
            TEXTS,
            updates_page::TEXTS,
            updates_page::DETAILS_TEXTS,
            updates_page::RESTART_TEXTS,
            updates_page::HEALTH_TEXTS,
            updates_page::FOUND_TEXTS,
            update_progress::TEXTS,
            common::PROGRESS_TEXTS,
            units::TEXTS,
            maintenance::TEXTS,
            more::TEXTS,
            more::NAME_TEXTS,
            more::DEVICES_TEXTS,
            more::OWN_TEXTS,
            help::TEXTS,
            ai::TEXTS,
            housekeeping::TEXTS,
            failure::TEXTS,
            overview::TEXTS,
            overview::STATUS_TEXTS,
            tools_status::TEXTS,
            tools_menu::TEXTS,
            tools_account::TEXTS,
            tools_phone::TEXTS,
            tools_details::TEXTS,
            tools_picture::TEXTS,
            transfer::TEXTS,
            disks::TEXTS,
            webapps::TEXTS,
            webapp_folder::TEXTS,
            quick::TEXTS,
            when::TEXTS,
            board::TEXTS,
        ]
        .concat();
        let mut sorted = texts.clone();
        sorted.extend(apps::texts());
        sorted.extend(tool_list::texts());
        sorted.extend(overview::search_texts());
        sorted.extend(tool_steps::texts());
        sorted.extend(tools_backup::texts());
        sorted.extend(tools_remote::texts());
        sorted.sort_unstable();
        sorted.dedup();
        let checked = i18n::check(&i18n::TOOLS, &sorted);
        std::process::exit(if checked { 0 } else { 1 });
    }
    if options.iter().any(|arg| arg == "--quick") {
        return quick::run();
    }
    if let Some(code) = housekeeping::command_line(options) {
        std::process::exit(code);
    }
    if let Some(code) = board::command_line(options) {
        std::process::exit(code);
    }
    if options.iter().any(|arg| arg == "--switch-user-failed") {
        std::process::exit(switch_user_failed());
    }
    if let Some(code) = updates_status::command_line(options) {
        std::process::exit(code);
    }
    if let Some(code) = display_size::command_line(options) {
        std::process::exit(code);
    }
    // (web apps made by an older version, without opening their page)
    webapps::update_older();
    let settings = Settings::default()
        .size(cosmic::iced::Size::new(1000.0, 760.0))
        .size_limits(Limits::NONE.min_width(520.0).min_height(480.0));
    cosmic::app::run::<App>(settings, first_tool(&args))?;
    Ok(())
}

/// The tool the window opens on (None: Your computer), from its options
fn first_tool(args: &[String]) -> Option<Tool> {
    // Run as /usr/libexec/sterenn-updates (a link): Update
    if args
        .first()
        .is_some_and(|name| name.ends_with("sterenn-updates"))
    {
        return Some(Tool::Update);
    }
    let options = &args[1..];
    if let Some(name) = options
        .iter()
        .position(|arg| arg == "--tool")
        .and_then(|at| options.get(at + 1))
    {
        // (Parental controls is an app of its own, not a page)
        return Tool::ALL
            .into_iter()
            .find(|tool| tool.name() == name && *tool != Tool::Parental);
    }
    // The Updates launcher's option, and the tour's "Bring your things"
    // (Change computers, choosing a settings file: more.rs)
    options.iter().find_map(|arg| match arg.as_str() {
        "--updates" => Some(Tool::Update),
        "--restore" => Some(Tool::Transfer),
        _ => None,
    })
}

#[derive(Clone, Debug)]
pub enum Message {
    Overview(overview::Message),
    Updates(updates_page::Message),
    Maintenance(maintenance::Message),
    More(more::Message),
    Help(help::Message),
    WebApps(webapps::Message),
    Picture(tools_picture::Message),
    Phone(tools_phone::Message),
    Remote(tools_remote::Message),
    Backup(tools_backup::Message),
    /// A tool, or the page of the menu's entry it is under (None)
    Open(Option<Tool>),
    /// An entry of the menu (tools_menu.rs)
    Section(Section),
    /// COSMIC Settings, the menu's last entry
    Settings,
    /// Alt + Left or the mouse's back button: one step back
    /// (tools_view.rs)
    Back,
    /// Page Up, Page Down, Home or End (page_keys.rs)
    Page(page_keys::PageKey),
    /// Text typed while no field has the keys: it goes to the search
    Typed(String),
    /// The documentation of a tool, or the guide (None)
    Docs(Option<Tool>),
    /// "Show technical details" turned on or off (tools_details.rs)
    Details(bool),
    CloseToast(widget::ToastId),
    /// A setting's toast is up, its id known (toast)
    SettingToast(&'static str, widget::ToastId),
    /// A toast's button: closes it, then sends its message
    ToastAction(widget::ToastId, Box<Message>),
    /// A program the window starts did not start
    Failed(Box<Failed<Message>>),
    /// The dialog of what did not work
    Card(CardMessage),
}

struct App {
    core: Core,
    /// The tool shown; None: its entry's page (a theme's tools)
    tool: Option<Tool>,
    /// The menu's entry shown, and the menu (tools_menu.rs)
    section: Section,
    nav: widget::nav_bar::Model,
    overview: overview::Page,
    updates: updates_page::Page,
    maintenance: maintenance::Page,
    more: more::Page,
    help: help::Page,
    webapps: webapps::Page,
    picture: tools_picture::Page,
    phone: tools_phone::Page,
    remote: tools_remote::Page,
    backup: tools_backup::Page,
    toasts: Toasts<Message>,
    setting_toasts: common::SettingToasts<widget::ToastId>,
    /// What did not work, of every tool: the first one shows in a dialog
    /// over the window until it is answered, then the next
    cards: Vec<Card<Message>>,
    /// What the rows said when they were last read in full (kept in the
    /// cache folder, overview.rs): what they show until what they say now
    /// is read
    kept: overview::Kept,
    /// Technical details shown, this account's choice (tools_details.rs)
    details: bool,
    /// Whose account this is, for the header bar (tools_account.rs)
    account: tools_account::Account,
}

impl App {
    /// A tool or a theme's page was opened (coming from `from`): what it
    /// shows is read again, in the background, so that it shows at once
    /// with what was known, then what changed
    fn shown(&mut self, from: Option<Tool>) -> Task<Message> {
        let updates = |page: &mut updates_page::Page| {
            page.opened().map(|action| action.map(Message::Updates))
        };
        let opened = match self.tool {
            None => Task::batch([
                self.overview
                    .shown(from == Some(Tool::Update))
                    .map(|action| action.map(Message::Overview)),
                // (Update's row)
                updates(&mut self.updates),
            ]),
            Some(Tool::Update | Tool::Rollback | Tool::Advanced) => updates(&mut self.updates),
            Some(Tool::Disks) => self
                .more
                .opened(more::Part::Disks)
                .map(|action| action.map(Message::More)),
            Some(Tool::Apps) => self
                .more
                .opened(more::Part::Apps)
                .map(|action| action.map(Message::More)),
            Some(Tool::Inside) => self
                .more
                .opened(more::Part::Inside)
                .map(|action| action.map(Message::More)),
            Some(Tool::WebApps) => self
                .webapps
                .opened()
                .map(|action| action.map(Message::WebApps)),
            Some(Tool::Picture) => self
                .picture
                .opened()
                .map(|action| action.map(Message::Picture)),
            Some(Tool::Phone) => self.phone.opened().map(|action| action.map(Message::Phone)),
            Some(Tool::RemoteHelp) => self.remote.opened().map(|a| a.map(Message::Remote)),
            Some(Tool::Backup) => self
                .backup
                .opened()
                .map(|action| action.map(Message::Backup)),
            Some(_) => Task::none(),
        };
        // From the top
        let id = cosmic::iced::widget::Id::new(page_keys::PAGE);
        Task::batch([
            opened,
            cosmic::iced::widget::scrollable::snap_to(
                id,
                cosmic::iced::widget::scrollable::RelativeOffset {
                    x: Some(0.0),
                    y: Some(0.0),
                },
            ),
        ])
    }

    /// A toast a page asked for, its button sending the page's message
    fn toast<M: Clone + Send + 'static>(
        &mut self,
        ask: ToastAsk<M>,
        wrap: fn(M) -> Message,
    ) -> Task<Message> {
        let mut toast = widget::toaster::Toast::new(ask.text);
        // A button to reach in time (Undo, Open): 15 seconds, not 5
        if let Some((label, message)) = ask.action {
            toast = toast
                .action(label, move |id| {
                    Message::ToastAction(id, Box::new(wrap((*message).clone())))
                })
                .duration(widget::toaster::Duration::Long);
        }
        let Some(about) = ask.about else {
            return self.toasts.push(toast).map(cosmic::Action::App);
        };
        // The toaster gives a toast's id only in the message of its time
        // up: with no time, it comes at once, and our own timer closes it
        let toast = toast.duration(std::time::Duration::ZERO);
        self.toasts.push(toast).map(move |message| {
            cosmic::Action::App(match message {
                Message::CloseToast(id) => Message::SettingToast(about, id),
                message => message,
            })
        })
    }

    /// What a page says did not work, if anything, goes to the dialog
    fn failed<M>(&mut self, failed: Option<Failed<M>>, wrap: fn(M) -> Message) {
        if let Some(failed) = failed {
            self.cards.push(failed.map(wrap).into());
        }
    }

    /// A message of the window or of a page: what the page says did not
    /// work is taken for the dialog at once
    fn handle(&mut self, message: Message) -> Task<Message> {
        let task = self.route(message);
        let failed = self.overview.take_failed();
        self.failed(failed, Message::Overview);
        let failed = self.updates.take_failed();
        self.failed(failed, Message::Updates);
        let failed = self.maintenance.take_failed();
        self.failed(failed, Message::Maintenance);
        let failed = self.more.take_failed();
        self.failed(failed, Message::More);
        let failed = self.help.take_failed();
        self.failed(failed, Message::Help);
        let failed = self.webapps.take_failed();
        self.failed(failed, Message::WebApps);
        let failed = self.picture.take_failed();
        self.failed(failed, Message::Picture);
        let failed = self.phone.take_failed();
        self.failed(failed, Message::Phone);
        let failed = self.remote.take_failed();
        self.failed(failed, Message::Remote);
        let failed = self.backup.take_failed();
        self.failed(failed, Message::Backup);
        // A picture just picked: in the header bar too
        if let Some(path) = self.picture.take_changed() {
            self.account.set_picture(&path);
        }
        task
    }

    fn route(&mut self, message: Message) -> Task<Message> {
        match message {
            // An app of its own: the window stays where it is
            Message::Open(Some(Tool::Parental)) => failure::launch(
                PARENTAL,
                &[],
                common::open_title(tr("Parental controls")),
                Message::Open(Some(Tool::Parental)),
                Message::Failed,
            ),
            Message::Settings => failure::launch(
                "cosmic-settings",
                &[],
                common::open_title(tr("Settings")),
                Message::Settings,
                Message::Failed,
            ),
            Message::Open(tool) => {
                if let Some(tool) = tool {
                    self.section = Section::of(tool);
                    self.overview.clear_search();
                }
                self.select_entry();
                let from = std::mem::replace(&mut self.tool, tool);
                self.shown(from)
            }
            Message::Section(section) => {
                self.section = section;
                self.select_entry();
                self.overview.clear_search();
                let from = std::mem::replace(&mut self.tool, section.page());
                self.shown(from)
            }
            // Something typed in the search: its results, in place of the
            // page
            Message::Overview(overview::Message::Search(query)) => {
                if !query.trim().is_empty() {
                    self.tool = None;
                }
                self.overview
                    .update(overview::Message::Search(query))
                    .map(|action| action.map(Message::Overview))
            }
            Message::Overview(overview::Message::Go(tool)) => self.route(Message::Open(Some(tool))),
            // Set up on Your computer: Protect your files, on its set-up
            Message::Overview(overview::Message::Backups) => {
                let open = self.route(Message::Open(Some(Tool::Backup)));
                let set_up = self.route(Message::Backup(tools_backup::Message::SetUp));
                Task::batch([open, set_up])
            }
            // A kind of apps the search found: Install apps, its list open
            Message::Overview(overview::Message::Apps(n)) => {
                let open = self.route(Message::Open(Some(Tool::Apps)));
                let list = self.route(Message::More(more::Message::ListOpen(Some(n))));
                Task::batch([open, list])
            }
            // The computer's name the search found: Your computer, its Rename
            // dialog open
            Message::Overview(overview::Message::Rename) => {
                let page = self.route(Message::Section(Section::Computer));
                let dialog =
                    self.route(Message::More(more::Message::Name(more::NameMessage::Open)));
                Task::batch([page, dialog])
            }
            // Typing anywhere searches, as in the launcher (not behind a
            // dialog)
            Message::Typed(text) => {
                if self.dialog().is_some() {
                    return Task::none();
                }
                let query = format!("{}{text}", self.overview.query());
                let id = overview::search_id();
                Task::batch([
                    self.route(Message::Overview(overview::Message::Search(query))),
                    widget::text_input::focus(id.clone()),
                    widget::text_input::move_cursor_to_end(id),
                ])
            }
            Message::Back => self.on_escape(),
            Message::Page(key) => page_keys::scroll(key),
            Message::Docs(tool) => {
                let path = tool.map_or("docs/", Tool::docs);
                failure::launch(
                    "xdg-open",
                    &[&common::site_url(path)],
                    tr("Help on this tool"),
                    Message::Docs(tool),
                    Message::Failed,
                )
            }
            Message::Details(on) => {
                self.set_details(on);
                Task::none()
            }
            Message::CloseToast(id) => {
                self.toasts.remove(id);
                self.setting_toasts.closed(id);
                Task::none()
            }
            Message::SettingToast(about, id) => {
                if let Some(earlier) = self.setting_toasts.shown(about, id) {
                    self.toasts.remove(earlier);
                }
                // (as long as a toast with a button, Duration::Long)
                Task::perform(
                    tokio::time::sleep(std::time::Duration::from_secs(15)),
                    move |()| cosmic::Action::App(Message::CloseToast(id)),
                )
            }
            Message::ToastAction(id, message) => {
                self.toasts.remove(id);
                self.setting_toasts.closed(id);
                self.route(*message)
            }
            Message::Failed(failed) => {
                self.cards.push((*failed).into());
                Task::none()
            }
            Message::Card(message) => {
                let Some(card) = self.cards.first_mut() else {
                    return Task::none();
                };
                match card.update(message) {
                    CardAction::None => Task::none(),
                    CardAction::Close => {
                        self.cards.remove(0);
                        Task::none()
                    }
                    CardAction::Retry(message) => {
                        self.cards.remove(0);
                        self.route(message)
                    }
                }
            }
            Message::Updates(updates_page::Message::Toast(ask)) => {
                self.toast(ask, Message::Updates)
            }
            Message::Maintenance(maintenance::Message::Toast(ask)) => {
                self.toast(ask, Message::Maintenance)
            }
            Message::More(more::Message::Toast(ask)) => self.toast(ask, Message::More),
            // Install apps' web apps tile
            Message::More(more::Message::Open(tool)) => self.route(Message::Open(Some(tool))),
            // For experienced users' Development tools: Install apps, its
            // list of developer tools open
            Message::More(more::Message::DevTools) => self.route(Message::Overview(
                overview::Message::Apps(apps::DEVELOPMENT),
            )),
            Message::WebApps(webapps::Message::Toast(ask)) => self.toast(ask, Message::WebApps),
            Message::Help(help::Message::Toast(ask)) => self.toast(ask, Message::Help),
            Message::WebApps(message) => self
                .webapps
                .update(message)
                .map(|action| action.map(Message::WebApps)),
            Message::Picture(message) => self
                .picture
                .update(message)
                .map(|action| action.map(Message::Picture)),
            Message::Phone(message) => self
                .phone
                .update(message)
                .map(|action| action.map(Message::Phone)),
            Message::Remote(message) => self.remote.update(message).map(|a| a.map(Message::Remote)),
            Message::Backup(tools_backup::Message::Toast(ask)) => self.toast(ask, Message::Backup),
            Message::Backup(message) => self
                .backup
                .update(message)
                .map(|action| action.map(Message::Backup)),
            Message::Overview(message) => self
                .overview
                .update(message)
                .map(|action| action.map(Message::Overview)),
            Message::Updates(message) => {
                let aside = updates_page::Page::turned_off(&message).then(|| {
                    self.overview
                        .update(overview::Message::Later(Tool::Update))
                        .map(|action| action.map(Message::Overview))
                });
                let task = self
                    .updates
                    .update(message)
                    .map(|action| action.map(Message::Updates));
                match aside {
                    Some(aside) => Task::batch([aside, task]),
                    None => task,
                }
            }
            Message::Maintenance(message) => {
                // Cleaned up: the free space on Free up space's row too
                let done = matches!(message, maintenance::Message::Done(..));
                let task = self
                    .maintenance
                    .update(message)
                    .map(|action| action.map(Message::Maintenance));
                if !done {
                    return task;
                }
                let facts = self
                    .overview
                    .shown(false)
                    .map(|action| action.map(Message::Overview));
                Task::batch([task, facts])
            }
            Message::More(message) => self
                .more
                .update(message)
                .map(|action| action.map(Message::More)),
            Message::Help(message) => self
                .help
                .update(message)
                .map(|action| action.map(Message::Help)),
        }
    }

    /// Whether what a tool's row says was read since the window opened
    fn tile_read(&self, tool: Tool) -> bool {
        match tool {
            Tool::Update => self.updates.system().is_some() && self.overview.firmware_read(),
            Tool::Backup | Tool::Space => self.overview.is_read(),
            Tool::Rollback => self.updates.system().is_some(),
            Tool::Repair => self.maintenance.is_read(),
            // (the same words, whatever is read, or read before the first
            // frame)
            Tool::Apps
            | Tool::Transfer
            | Tool::Phone
            | Tool::WebApps
            | Tool::Parental
            | Tool::Picture
            | Tool::Help
            | Tool::RemoteHelp
            | Tool::Advanced => true,
            _ => self.more.is_read(),
        }
    }

    /// What a tool's row shows as the window opens: what it says once
    /// read, until then what it said last time (overview.rs)
    fn tile(&self, tool: Tool) -> Summary {
        let kept = self.kept.tiles.iter().find(|(kept, _)| *kept == tool);
        overview::tile_shown(
            self.summary(tool),
            self.tile_read(tool),
            kept.map(|(_, summary)| summary),
        )
    }

    /// Once every row was read, what they say and what needs attention is
    /// kept for the next window (only when it changed)
    fn keep_tiles(&mut self) {
        let tools = tools_menu::rows;
        if !tools().all(|tool| self.tile_read(tool)) {
            return;
        }
        let tiles: Vec<(Tool, Summary)> = tools().map(|tool| (tool, self.summary(tool))).collect();
        let kept = overview::Kept {
            alerts: self.ranked_alerts(&tiles),
            tiles,
        };
        if kept != self.kept {
            overview::keep(&kept);
            self.kept = kept;
        }
    }

    /// Whether what a tool's page shows above its last part was read (a
    /// page opened as the window starts): until then the page shows its
    /// header only, so that its rows come together rather than a part read
    /// later pushing down the ones under it. (Parts that come at the end,
    /// such as Update's firmware row, move nothing.)
    fn ready(&self, tool: Tool) -> bool {
        match tool {
            Tool::Update | Tool::Rollback => self.updates.system().is_some(),
            Tool::Advanced => self.updates.system().is_some() && self.more.is_read(),
            Tool::Repair => self.maintenance.is_read() && self.more.is_read(),
            Tool::RemoteHelp => self.remote.is_read(),
            _ => true,
        }
    }
}

/// The part of more.rs that is a tool
fn more_part(tool: Tool) -> more::Part {
    match tool {
        Tool::Print => more::Part::Print,
        Tool::Tablet => more::Part::Tablet,
        Tool::Transfer => more::Part::Transfer,
        Tool::Inside => more::Part::Inside,
        Tool::Battery => more::Part::Battery,
        Tool::Disks => more::Part::Disks,
        Tool::Look => more::Part::Look,
        Tool::Nvidia => more::Part::Nvidia,
        Tool::Fonts => more::Part::Fonts,
        Tool::Repair => more::Part::Repair,
        Tool::Advanced => more::Part::Advanced,
        _ => more::Part::Apps,
    }
}

impl Application for App {
    type Executor = executor::Default;
    type Flags = Option<Tool>;
    type Message = Message;
    const APP_ID: &'static str = "io.github.sterenn_os.Tools";

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    /// Whose account this is, at the start of the header bar
    fn header_start(&self) -> Vec<Element<'_, Message>> {
        vec![self.account.view()]
    }

    /// The search, in the middle of the header bar: from every page
    fn header_center(&self) -> Vec<Element<'_, Message>> {
        vec![self.overview.search_field().map(Message::Overview)]
    }

    fn on_window_resize(&mut self, id: cosmic::iced::window::Id, width: f32, _height: f32) {
        if self.core.main_window_is(id) {
            self.account.fit(width);
        }
    }

    fn nav_model(&self) -> Option<&widget::nav_bar::Model> {
        Some(&self.nav)
    }

    fn on_nav_select(&mut self, id: widget::nav_bar::Id) -> Task<Message> {
        if self.nav.data::<tools_menu::SettingsEntry>(id).is_some() {
            return self.handle(Message::Settings);
        }
        match self.nav.data::<Section>(id).copied() {
            Some(section) => self.handle(Message::Section(section)),
            None => Task::none(),
        }
    }

    fn init(core: Core, first: Option<Tool>) -> (Self, Task<Message>) {
        // A child's window opens on Make it yours: the other pages are
        // mostly the parents' (and For experienced users is not there)
        let first = match first {
            Some(tool) if tools_account::offered(tool) => Some(tool),
            _ if tools_account::child() => Some(Tool::Look),
            _ => None,
        };
        let (overview, overview_task) = overview::Page::new();
        let (updates, updates_task) = updates_page::Page::new();
        let (maintenance, maintenance_task) = maintenance::Page::new();
        let (more, more_task) = more::Page::new();
        let (help, help_task) = help::Page::new();
        // (opened on Web apps: its sites' icons are fetched now)
        let mut webapps = webapps::Page::new();
        let webapps_task = if first == Some(Tool::WebApps) {
            webapps.opened()
        } else {
            Task::none()
        };
        // (opened on Your picture: the pictures are read now)
        let mut picture = tools_picture::Page::new();
        let picture_task = if first == Some(Tool::Picture) {
            picture.opened()
        } else {
            Task::none()
        };
        let (backup, backup_task) = tools_backup::Page::first(first == Some(Tool::Backup));
        let (remote, remote_task) = tools_remote::Page::first(first == Some(Tool::RemoteHelp));
        let mut app = App {
            core,
            tool: first,
            section: first.map_or(Section::Computer, Section::of),
            nav: tools_menu::menu(),
            overview,
            updates,
            maintenance,
            more,
            help,
            webapps,
            picture,
            phone: tools_phone::Page::new(),
            remote,
            backup,
            toasts: Toasts::new(Message::CloseToast),
            setting_toasts: common::SettingToasts::new(),
            cards: Vec::new(),
            kept: overview::kept(),
            // (never on a child's account: the commands are For experienced
            // users')
            details: tools_details::load(),
            account: tools_account::Account::current(),
        };
        app.select_entry();
        // Its name in the header bar too, as in the dock and the launcher
        app.set_header_title(tr("Control Center").to_owned());
        let title = match app.core.main_window_id() {
            Some(id) => app.set_window_title(tr("Control Center").to_owned(), id),
            None => Task::none(),
        };
        (
            app,
            Task::batch([
                title,
                overview_task.map(|action| action.map(Message::Overview)),
                updates_task.map(|action| action.map(Message::Updates)),
                maintenance_task.map(|action| action.map(Message::Maintenance)),
                more_task.map(|action| action.map(Message::More)),
                help_task.map(|action| action.map(Message::Help)),
                webapps_task.map(|action| action.map(Message::WebApps)),
                picture_task.map(|action| action.map(Message::Picture)),
                backup_task.map(|action| action.map(Message::Backup)),
                remote_task.map(|action| action.map(Message::Remote)),
            ]),
        )
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        let task = self.handle(message);
        self.keep_tiles();
        task
    }

    /// What did not work, until it is answered; else a tool's own dialog
    /// (Web apps' question, the question before a change or a restart,
    /// Change computers taking a settings file back)
    fn dialog(&self) -> Option<Element<'_, Message>> {
        if let Some(card) = self.cards.first() {
            return Some(card.dialog(Message::Card));
        }
        // (Web apps: the question before one is removed; Free up space:
        // the one before the trash is emptied)
        if self.tool == Some(Tool::WebApps)
            && let Some(dialog) = self.webapps.dialog()
        {
            return Some(dialog.map(Message::WebApps));
        }
        if self.tool == Some(Tool::Phone)
            && let Some(dialog) = self.phone.dialog()
        {
            return Some(dialog.map(Message::Phone));
        }
        if self.tool == Some(Tool::Backup)
            && let Some(dialog) = self.backup.dialog()
        {
            return Some(dialog.map(Message::Backup));
        }
        if self.tool == Some(Tool::Space)
            && let Some(dialog) = self.maintenance.dialog()
        {
            return Some(dialog.map(Message::Maintenance));
        }
        // (the question before a restart: Update, its row, Go back)
        if let Some(dialog) = self.updates.dialog() {
            return Some(dialog.map(Message::Updates));
        }
        self.more.dialog().map(|dialog| dialog.map(Message::More))
    }

    /// Escape closes the dialog of what did not work; else it steps back:
    /// takes a question back (Web apps', a tool's before a change), closes
    /// what the tool has open, goes up to its theme's page, empties the
    /// search (tools_view.rs)
    fn on_escape(&mut self) -> Task<Message> {
        if !self.cards.is_empty() {
            self.cards.remove(0);
            Task::none()
        } else {
            self.back()
        }
    }

    /// Closing the window ends the app (lib.rs, quit)
    fn on_close_requested(&self, id: cosmic::iced::window::Id) -> Option<Message> {
        sterenn_apps::quit_if_main(&self.core, id);
        None
    }

    /// Ctrl + F: the search, in the header bar
    fn on_search(&mut self) -> Task<Message> {
        widget::text_input::focus(overview::search_id())
    }

    fn subscription(&self) -> cosmic::iced::Subscription<Message> {
        use cosmic::iced::{Event, event, keyboard, mouse};
        // (Your computer: Update's row says how far a download is)
        let shown = match self.tool {
            Some(Tool::Update) => Some(updates_page::Part::Main),
            Some(Tool::Advanced) => Some(updates_page::Part::Advanced),
            None if self.section == Section::Computer => Some(updates_page::Part::Main),
            _ => None,
        };
        // Back as in a web browser: Alt + Left (not when a field has it), the
        // mouse's back button
        let back = event::listen_with(|event, status, _| match event {
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::ArrowLeft),
                modifiers,
                ..
            }) if modifiers.alt() && status == event::Status::Ignored => Some(Message::Back),
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Back)) => Some(Message::Back),
            _ => None,
        });
        // Text typed while no field has the keys starts a search (shortcuts
        // with Ctrl, Alt or Super are left alone)
        let typed = event::listen_with(|event, status, _| match event {
            Event::Keyboard(keyboard::Event::KeyPressed {
                text: Some(text),
                modifiers,
                ..
            }) if status == event::Status::Ignored
                && !modifiers.control()
                && !modifiers.alt()
                && !modifiers.logo()
                && !text.trim().is_empty()
                && !text.chars().any(char::is_control) =>
            {
                Some(Message::Typed(text.to_string()))
            }
            _ => None,
        });
        // Up and down choose among the search's results
        let arrows = self.overview.is_searching().then(|| {
            event::listen_with(|event, _, _| match event {
                Event::Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(keyboard::key::Named::ArrowDown),
                    ..
                }) => Some(Message::Overview(overview::Message::Move(1))),
                Event::Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(keyboard::key::Named::ArrowUp),
                    ..
                }) => Some(Message::Overview(overview::Message::Move(-1))),
                _ => None,
            })
        });
        // The AI assistant being set up: its progress, every second
        let ai = self.help.ai.watching().then(|| {
            cosmic::iced::time::every(std::time::Duration::from_secs(1))
                .map(|_| Message::Help(help::Message::Ai(ai::Message::Read)))
        });
        cosmic::iced::Subscription::batch(
            [
                Some(self.updates.subscription(shown).map(Message::Updates)),
                Some(back),
                Some(typed),
                Some(page_keys::keys().map(Message::Page)),
                arrows,
                ai,
                // (Your phone: the phones nearby, read again)
                (self.tool == Some(Tool::Phone))
                    .then(|| self.phone.subscription().map(Message::Phone)),
                // (Get help from someone close: RustDesk closed from its window)
                (self.tool == Some(Tool::RemoteHelp))
                    .then(|| self.remote.subscription().map(Message::Remote)),
                // (Protect your files: where the copy stands)
                (self.tool == Some(Tool::Backup))
                    .then(|| self.backup.subscription().map(Message::Backup)),
            ]
            .into_iter()
            .flatten(),
        )
    }

    fn view(&self) -> Element<'_, Message> {
        let page = match self.tool {
            Some(tool) => self.tool_page(tool),
            None if self.overview.is_searching() => self.results_page(),
            None => self.section_page(self.section),
        };
        widget::toaster(&self.toasts, page)
    }
}

#[cfg(test)]
#[path = "tools_tests.rs"]
mod tests;
