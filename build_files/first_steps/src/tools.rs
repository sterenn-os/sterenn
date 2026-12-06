// Sterenn OS Tools: what people would otherwise do with commands (ujust,
// bootc…), as a toolbox of tiles named after what they want to do. This
// file is the window: it owns the pages, one toaster and the failure
// dialog, and hands each tool to the page that holds its code.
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

/// The first steps tour, opened again from the toolbox
const TOUR: &str = "/usr/libexec/sterenn-tour";
/// The Parental controls app (its own window: the toolbox's tile opens it)
const PARENTAL: &str = "/usr/libexec/sterenn-parental-controls";

// What the apps share (lib.rs), reached from this program's own modules as
// crate::failure, crate::i18n...
use sterenn_apps::{
    apps, devtools, display_size, edition, failure, flatpaks, hardware, i18n, layout, network,
    page_keys, process, style, system, toggle, units,
};

mod common;
mod disks;
mod help;
mod housekeeping;
mod maintenance;
mod more;
mod overview;
mod quick;
mod tool_list;
mod tool_steps;
mod tools_account;
mod tools_details;
mod tools_picture;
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
pub use tool_list::{GROUPS, Tool};
use tools_view::*;

/// The window's own texts; each page lists its own, and the tools theirs
/// (tool_list.rs)
const TEXTS: &[&str] = &[
    "Sterenn OS Tools",
    SWITCH_USER_FAILED,
    "A padlock marks what asks for {}'s password.",
    "A padlock marks what asks for the password of a parent or an administrator.",
    "Toolbox",
    "Open the guide",
    "First steps again",
    "Help on this tool",
    "In a terminal:",
    "Copy",
    "Installed.",
    // The repair tile's caption: one short line
    "1 app removed. Put it back?",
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
            units::TEXTS,
            maintenance::TEXTS,
            more::TEXTS,
            more::NAME_TEXTS,
            help::TEXTS,
            housekeeping::TEXTS,
            failure::TEXTS,
            overview::TEXTS,
            overview::STATUS_TEXTS,
            tools_status::TEXTS,
            tools_account::TEXTS,
            tools_details::TEXTS,
            tools_picture::TEXTS,
            transfer::TEXTS,
            disks::TEXTS,
            webapps::TEXTS,
            quick::TEXTS,
            when::TEXTS,
        ]
        .concat();
        let mut sorted = texts.clone();
        sorted.extend(apps::texts());
        sorted.extend(tool_list::texts());
        sorted.extend(overview::search_texts());
        sorted.extend(tool_steps::texts());
        sorted.sort_unstable();
        sorted.dedup();
        let checked = i18n::check(&i18n::TOOLS, &sorted);
        std::process::exit(if checked { 0 } else { 1 });
    }
    if options.iter().any(|arg| arg == "--quick") {
        return quick::run();
    }
    if options.iter().any(|arg| arg == "--housekeeping") {
        std::process::exit(housekeeping::run());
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

/// The tool the window opens on (None: the toolbox), from its options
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
    /// A tool, or the toolbox (None)
    Open(Option<Tool>),
    /// Alt + Left or the mouse's back button: one step back
    /// (tools_view.rs)
    Back,
    /// Page Up, Page Down, Home or End (page_keys.rs)
    Page(page_keys::PageKey),
    /// The documentation of a tool, or of the toolbox (None)
    Docs(Option<Tool>),
    /// A tool's command, to the clipboard
    CopyCommand(&'static str),
    /// "Show technical details" turned on or off (tools_details.rs)
    Details(bool),
    CloseToast(widget::ToastId),
    /// A toast's button: closes it, then sends its message
    ToastAction(widget::ToastId, Box<Message>),
    /// A program the window starts did not start
    Failed(Box<Failed<Message>>),
    /// The dialog of what did not work
    Card(CardMessage),
}

struct App {
    core: Core,
    /// The tool shown; None: the toolbox
    tool: Option<Tool>,
    overview: overview::Page,
    updates: updates_page::Page,
    maintenance: maintenance::Page,
    more: more::Page,
    help: help::Page,
    webapps: webapps::Page,
    picture: tools_picture::Page,
    toasts: Toasts<Message>,
    /// What did not work, of every tool: the first one shows in a dialog
    /// over the window until it is answered, then the next
    cards: Vec<Card<Message>>,
    /// What the toolbox said when it was last read in full (kept in the
    /// cache folder, overview.rs): what it shows until what it says now is
    /// read
    kept: overview::Kept,
    /// Technical details shown, this account's choice (tools_details.rs)
    details: bool,
    /// Whose account this is, for the header bar (tools_account.rs)
    account: tools_account::Account,
}

impl App {
    /// A tool or the toolbox was opened (coming from `from`): what it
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
                // (Update's tile)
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
        self.toasts.push(toast).map(cosmic::Action::App)
    }

    /// A short message of the window itself
    fn say(&mut self, text: &str) -> Task<Message> {
        self.toasts
            .push(widget::toaster::Toast::new(text.to_owned()))
            .map(cosmic::Action::App)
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
            Message::Open(tool) => {
                let from = std::mem::replace(&mut self.tool, tool);
                self.shown(from)
            }
            Message::Overview(overview::Message::Go(tool)) => self.route(Message::Open(Some(tool))),
            Message::Back => self.on_escape(),
            Message::Page(key) => page_keys::scroll(key),
            // The card's Restart: as Update's
            Message::Overview(overview::Message::Restart) => {
                self.route(Message::Updates(updates_page::Message::Restart))
            }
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
            Message::CopyCommand(command) => Task::batch([
                cosmic::iced::clipboard::write(command.to_owned()),
                self.say(tr("Copied.")),
            ]),
            Message::Details(on) => {
                self.set_details(on);
                Task::none()
            }
            Message::CloseToast(id) => {
                self.toasts.remove(id);
                Task::none()
            }
            Message::ToastAction(id, message) => {
                self.toasts.remove(id);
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
            Message::More(more::Message::WebApps) => self.route(Message::Open(Some(Tool::WebApps))),
            // For experienced users' Development tools: Install apps, its
            // list of developer tools open
            Message::More(more::Message::DevTools) => {
                let open = self.route(Message::Open(Some(Tool::Apps)));
                let list = self.route(Message::More(more::Message::ListOpen(Some(
                    apps::DEVELOPMENT,
                ))));
                Task::batch([open, list])
            }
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
            Message::Overview(message) => self
                .overview
                .update(message)
                .map(|action| action.map(Message::Overview)),
            Message::Updates(message) => self
                .updates
                .update(message)
                .map(|action| action.map(Message::Updates)),
            Message::Maintenance(message) => self
                .maintenance
                .update(message)
                .map(|action| action.map(Message::Maintenance)),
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

    /// Whether what a tool's tile says was read since the window opened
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
            | Tool::WebApps
            | Tool::Parental
            | Tool::Picture
            | Tool::Help
            | Tool::Advanced => true,
            _ => self.more.is_read(),
        }
    }

    /// What a tool's tile shows as the window opens: what it says once
    /// read, until then what it said last time (overview.rs)
    fn tile(&self, tool: Tool) -> Summary {
        let kept = self.kept.tiles.iter().find(|(kept, _)| *kept == tool);
        overview::tile_shown(
            self.summary(tool),
            self.tile_read(tool),
            kept.map(|(_, summary)| summary),
        )
    }

    /// Once every tile was read, what they say and what needs attention is
    /// kept for the next window (only when it changed)
    fn keep_tiles(&mut self) {
        let tools = || GROUPS.iter().flat_map(|(_, tools)| tools.iter().copied());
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

    /// What a tool's tile says: the parts of the pages that know
    fn summary(&self, tool: Tool) -> Summary {
        match tool {
            Tool::Update => self
                .overview
                .update_summary(self.updates.system(), self.details),
            Tool::Backup | Tool::Space => self.overview.summary(tool),
            Tool::Rollback => match self.updates.previous() {
                Some(version) => Summary::Says(when::version(version)),
                None => Summary::Unknown,
            },
            Tool::Repair => match self.maintenance.missing() {
                0 => Summary::Unknown,
                1 => Summary::Warns(tr("1 app removed. Put it back?").to_owned()),
                count => Summary::Warns(fill(
                    tr("{} apps removed. Put them back?"),
                    &count.to_string(),
                )),
            },
            Tool::WebApps => self
                .webapps
                .summary()
                .map_or(Summary::Unknown, Summary::Says),
            Tool::Help | Tool::Advanced | Tool::Picture => Summary::Unknown,
            // For the parents (administrators), when the app is there
            Tool::Parental => {
                if system::is_admin() && std::path::Path::new(PARENTAL).is_file() {
                    Summary::Unknown
                } else {
                    Summary::Hidden
                }
            }
            _ => self.more.summary(more_part(tool)),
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
            _ => true,
        }
    }
}

/// The part of more.rs that is a tool
fn more_part(tool: Tool) -> more::Part {
    match tool {
        Tool::Print => more::Part::Print,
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

    fn init(core: Core, first: Option<Tool>) -> (Self, Task<Message>) {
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
        let mut app = App {
            core,
            tool: first,
            overview,
            updates,
            maintenance,
            more,
            help,
            webapps,
            picture,
            toasts: Toasts::new(Message::CloseToast),
            cards: Vec::new(),
            kept: overview::kept(),
            details: tools_details::shown(),
            account: tools_account::Account::current(),
        };
        // Its name in the header bar too, as in the dock and the launcher
        app.set_header_title(tr("Sterenn OS Tools").to_owned());
        let title = match app.core.main_window_id() {
            Some(id) => app.set_window_title(tr("Sterenn OS Tools").to_owned(), id),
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
        if self.tool == Some(Tool::Space)
            && let Some(dialog) = self.maintenance.dialog()
        {
            return Some(dialog.map(Message::Maintenance));
        }
        // (the question before a restart: Update, Go back, the toolbox's card)
        if let Some(dialog) = self.updates.dialog() {
            return Some(dialog.map(Message::Updates));
        }
        self.more.dialog().map(|dialog| dialog.map(Message::More))
    }

    /// Escape closes the dialog of what did not work; else it steps back:
    /// takes a question back (Web apps', a tool's before a change), closes
    /// what the tool has open, goes back to the toolbox, empties the search
    /// (tools_view.rs)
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

    /// Ctrl + F: the toolbox's search, from any tool
    fn on_search(&mut self) -> Task<Message> {
        let back = if self.tool.is_some() {
            self.handle(Message::Open(None))
        } else {
            Task::none()
        };
        Task::batch([back, widget::text_input::focus(overview::search_id())])
    }

    fn subscription(&self) -> cosmic::iced::Subscription<Message> {
        use cosmic::iced::{Event, event, keyboard, mouse};
        let shown = match self.tool {
            Some(Tool::Update) => Some(updates_page::Part::Main),
            Some(Tool::Advanced) => Some(updates_page::Part::Advanced),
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
        // Up and down choose among the search's results
        let arrows = (self.tool.is_none() && self.overview.is_searching()).then(|| {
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
        cosmic::iced::Subscription::batch(
            [
                Some(self.updates.subscription(shown).map(Message::Updates)),
                Some(back),
                Some(page_keys::keys().map(Message::Page)),
                arrows,
            ]
            .into_iter()
            .flatten(),
        )
    }

    fn view(&self) -> Element<'_, Message> {
        let page = match self.tool {
            Some(tool) => self.tool_page(tool),
            None => {
                let tiles: Vec<(Tool, Summary)> = GROUPS
                    .iter()
                    .flat_map(|(_, tools)| tools.iter())
                    .map(|&tool| (tool, self.tile(tool)))
                    .collect();
                let alerts = self.alerts(&tiles);
                // A warning put aside ("Later"): its tile without the
                // warning color, until the week is over
                let tiles: Vec<(Tool, Summary)> = tiles
                    .into_iter()
                    .map(|(tool, summary)| match summary {
                        Summary::Warns(caption) if self.overview.is_aside(tool) => {
                            (tool, Summary::Says(caption))
                        }
                        summary => (tool, summary),
                    })
                    .collect();
                let (body, footer) = self.overview.view(&tiles, &alerts, self.staged());
                frame(
                    body.map(Message::Overview),
                    Some(footer.map(Message::Overview)),
                    WIDE,
                )
            }
        };
        widget::toaster(&self.toasts, page)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use failure::{Cause, Failure};

    fn failure() -> Failure {
        Failure {
            cause: Cause::Other,
            details: "exit status: 1".to_owned(),
        }
    }

    /// What a screen hands to the window after a message: once, with the
    /// words of what was asked
    fn handed<M>(failed: Option<Failed<M>>, again: Option<Failed<M>>, title: &str) -> M {
        let failed = failed.unwrap_or_else(|| panic!("{title}: nothing for the window"));
        assert_eq!(failed.title, title);
        assert!(again.is_none(), "{title}: handed twice");
        failed.retry
    }

    /// Whatever does not work on a screen reaches the window, which shows it
    /// in its dialog (App::handle): never a toast, never nothing. Each with
    /// the message that tries the same thing again.
    #[test]
    fn every_screen_hands_what_did_not_work_to_the_window() {
        // Take care: a clean-up
        let (mut page, _) = maintenance::Page::new();
        page.take_failed();
        let done = maintenance::Message::Done(maintenance::Busy::Cleaning, Some(Err(failure())));
        let _ = page.update(done);
        let retry = handed(page.take_failed(), page.take_failed(), tr("Clean up"));
        assert!(matches!(retry, maintenance::Message::CleanUp));

        // Update: a check, and the list of older versions
        let (mut page, _) = updates_page::Page::new();
        let done = updates_page::Message::Done(updates_page::Job::Check, Some(Err(failure())));
        let _ = page.update(done);
        let retry = handed(page.take_failed(), page.take_failed(), tr("Check now"));
        assert!(matches!(retry, updates_page::Message::CheckNow));
        let _ = page.update(updates_page::Message::Older(Err(failure())));
        let retry = handed(
            page.take_failed(),
            page.take_failed(),
            tr("An older version"),
        );
        assert!(matches!(retry, updates_page::Message::ShowOlder));

        // The tools of the other screens: a change asked with a password,
        // a list of apps, the computer's name, the settings saved, the
        // disks opened at startup
        let (mut page, _) = more::Page::new();
        let _ = page.update(more::Message::Done(more::Job::Nvidia, Some(Err(failure()))));
        let retry = handed(
            page.take_failed(),
            page.take_failed(),
            tr("NVIDIA graphics card"),
        );
        assert!(matches!(retry, more::Message::Run(more::Job::Nvidia)));
        let _ = page.update(more::Message::ListDone(0, Some(Err(failure()))));
        let title = tr(apps::CATEGORIES[0].title);
        let retry = handed(page.take_failed(), page.take_failed(), title);
        assert!(matches!(retry, more::Message::ListApply(0)));
        let done = more::NameMessage::Done(Some(Err(failure())));
        let _ = page.update(more::Message::Name(done));
        let retry = handed(page.take_failed(), page.take_failed(), tr("Name"));
        assert!(matches!(
            retry,
            more::Message::Name(more::NameMessage::Save)
        ));
        let saved = more::TransferMessage::Saved(Err("backup.json: denied".to_owned()));
        let _ = page.update(more::Message::Transfer(saved));
        let retry = handed(
            page.take_failed(),
            page.take_failed(),
            tr("Save my settings"),
        );
        assert!(matches!(
            retry,
            more::Message::Transfer(more::TransferMessage::Save)
        ));
        let done = more::DisksMessage::Done(Some(Err(failure())));
        let _ = page.update(more::Message::Disks(done));
        let retry = handed(page.take_failed(), page.take_failed(), "");
        assert!(matches!(
            retry,
            more::Message::Disks(more::DisksMessage::Again)
        ));

        // Web apps: a site that could not be added
        let mut page = webapps::Page::new();
        let url = "https://example.org/".to_owned();
        let _ = page.update(webapps::Message::Added(None, url.clone(), Err(failure())));
        let title = fill(tr("Add {}"), "example.org");
        let retry = handed(page.take_failed(), page.take_failed(), &title);
        assert!(matches!(retry, webapps::Message::Add(None, again) if again == url));

        // A program started from a button that did not open (failure::launch
        // answers with the screen's Failed message): the toolbox, Help
        let (mut page, _) = overview::Page::new();
        let failed = Failed::new("Open Backups", failure(), overview::Message::Docs);
        let _ = page.update(overview::Message::Failed(Box::new(failed)));
        handed(page.take_failed(), page.take_failed(), "Open Backups");
        let (mut page, _) = help::Page::new();
        let failed = Failed::new("Ask a question", failure(), help::Message::Questions);
        let _ = page.update(help::Message::Failed(Box::new(failed)));
        handed(page.take_failed(), page.take_failed(), "Ask a question");
    }

    /// A change that cannot be undone in one click asks first, in a dialog
    /// over the window (nothing opens under its row, which pushed the rows
    /// after it down); Cancel, or Escape, takes the question back
    #[test]
    fn asks_before_a_change_in_a_dialog() {
        let (mut page, _) = more::Page::new();
        assert!(page.dialog().is_none());
        for job in [
            more::Job::Nvidia,
            more::Job::Firmware,
            more::Job::Fonts(true),
            more::Job::ResetTheme,
            more::Job::ResetConfig,
        ] {
            let _ = page.update(more::Message::Ask(job));
            assert!(
                matches!(page.back(None), Back::Page(more::Message::Cancel)),
                "{job:?} does not ask"
            );
            assert!(page.dialog().is_some(), "{job:?} has no dialog");
            let _ = page.update(more::Message::Cancel);
            assert!(matches!(page.back(None), Back::Leave));
            assert!(page.dialog().is_none());
        }
    }

    /// Emptying the trash asks first too; Escape takes the question back
    #[test]
    fn asks_before_emptying_the_trash() {
        let (mut page, _) = maintenance::Page::new();
        assert!(page.dialog().is_none());
        let _ = page.update(maintenance::Message::AskEmpty);
        assert!(page.dialog().is_some());
        assert!(matches!(
            page.back(),
            Back::Page(maintenance::Message::KeepTrash)
        ));
        let _ = page.update(maintenance::Message::KeepTrash);
        assert!(page.dialog().is_none());
        assert!(matches!(page.back(), Back::Leave));
    }

    /// Escape, Alt + Left and the mouse's back button step back: what a
    /// tool has open closes first (the list of apps, the name's field, the
    /// address typed), then the tool; on the toolbox, the search empties
    #[test]
    fn steps_back_one_thing_at_a_time() {
        let (mut page, _) = more::Page::new();
        let _ = page.update(more::Message::ListOpen(Some(0)));
        assert!(matches!(
            page.back(Some(more::Part::Apps)),
            Back::Page(more::Message::ListOpen(None))
        ));
        // (a list left open on another tool's page is not this one's)
        assert!(matches!(page.back(None), Back::Leave));
        let _ = page.update(more::Message::ListOpen(None));
        assert!(matches!(page.back(Some(more::Part::Apps)), Back::Leave));
        let _ = page.update(more::Message::Name(more::NameMessage::Open));
        assert!(matches!(
            page.back(Some(more::Part::Inside)),
            Back::Page(more::Message::Name(more::NameMessage::Cancel))
        ));
        let _ = page.update(more::Message::Name(more::NameMessage::Cancel));
        assert!(matches!(page.back(Some(more::Part::Inside)), Back::Leave));

        let mut page = webapps::Page::new();
        assert!(matches!(page.back(), Back::Leave));
        let _ = page.update(webapps::Message::Address("laposte".to_owned()));
        assert!(matches!(
            page.back(),
            Back::Page(webapps::Message::Address(address)) if address.is_empty()
        ));

        let (mut page, _) = overview::Page::new();
        assert!(matches!(page.back(), Back::Leave));
        let _ = page.update(overview::Message::Search("wifi".to_owned()));
        assert!(matches!(
            page.back(),
            Back::Page(overview::Message::Search(query)) if query.is_empty()
        ));
    }
}
