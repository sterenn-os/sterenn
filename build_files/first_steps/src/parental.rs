// Sterenn OS Parental controls: how long and when children can use the
// computer, their applications and a web filter.
//
//   sterenn-parental-controls               the parent's window (--add, --checkup)
//   sterenn-parental-controls --user NAME   a child's page (--tab bedtime|apps|internet|history) or apps (--apps)
//   sterenn-parental-controls --family      "Who uses this computer?"
//   sterenn-parental-controls --more-time   the child's "More time" window
//   sterenn-parental-controls --ask site|app NAME   the child's "Ask a parent" window
//   sterenn-parental-controls --agent       the warnings in a session
//   sterenn-parental-controls --panel       the time left, in a child's panel
//   sterenn-parental-controls --check       every text has its translations
// The service applies the rules (parental_daemon.rs).

use cosmic::app::{Core, Settings, Task};
use cosmic::iced::core::text::Wrapping;
use cosmic::iced::{Alignment, Length, Limits};
use cosmic::widget::{self, segmented_button, settings, text};
use cosmic::{Application, ApplicationExt, Apply, Element, cosmic_theme, executor, theme};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use sterenn_apps::toasts::{Toasts, to_read};

// What the apps share (lib.rs), reached from this program's own modules as
// crate::failure, crate::i18n...
use sterenn_apps::{
    failure, host, hours, i18n, notice, parental_apps, parental_browsers, parental_code,
    parental_requests, parental_rules, parental_sites, process, space_key, style, units,
};

#[cfg(test)]
mod fits_check;
mod parental_access;
mod parental_accounts;
mod parental_add;
mod parental_add_rules;
mod parental_add_view;
mod parental_agent;
mod parental_agent_asks;
mod parental_ages;
mod parental_answer;
mod parental_apps_page;
mod parental_ask;
mod parental_checkup;
mod parental_checkup_facts;
mod parental_code_view;
mod parental_dock;
mod parental_downloads;
mod parental_family;
mod parental_fields;
mod parental_focus;
mod parental_grants;
mod parental_history;
mod parental_home;
mod parental_kids;
mod parental_link;
mod parental_linked;
mod parental_message;
mod parental_more_time;
mod parental_pages;
mod parental_panel;
mod parental_password_view;
mod parental_remove;
mod parental_school;
mod parental_site_lists;
mod parental_texts;
mod parental_told;
mod parental_view;
#[cfg(test)]
mod press_check;
#[cfg(test)]
mod text_width;
#[cfg(test)]
mod use_check;
use failure::{Card, CardAction, CardMessage, Outcome};
use i18n::{fill, tr};
use parental_access::{AccessMessage, load, save};
use parental_accounts::{Account, accounts, user_from_name};
use parental_agent::*;
use parental_answer::AnswerMessage;
use parental_apps_page::load_apps;
use parental_checkup::CheckupMessage;
use parental_code_view::{Code, CodeMessage};
use parental_fields::*;
use parental_kids::*;
use parental_message::{Message, Retry};
use parental_more_time::*;
use parental_pages::*;
use parental_rules::{LimitEnd, Now, Rules, Usage};
use parental_site_lists::refused_sites;
use parental_view::*;
use style::Tabs;

/// Changes the rules, with an administrator's password (polkit remembers it
/// a few minutes)
const HELPER: &str = "/usr/libexec/sterenn-parental-helper";
/// Gives more time. The password is asked every time, so that a child
/// cannot give itself more
const EXTEND: &str = "/usr/libexec/sterenn-parental-extend";
const ICON: &str = "sterenn-parental-controls";
/// The child's launcher (see more_time_launcher)
const MORE_TIME_ID: &str = "io.github.sterenn_os.ParentalControls.MoreTime";
const AVATARS: &str = "/var/lib/AccountsService/icons";
/// Sterenn OS's profile pictures (branding/avatars), one to pick for a new
/// child account
const FACES: &str = "/usr/share/pixmaps/faces";
/// In place of a user: the account being added, which has none yet
const NEW_CHILD: &str = "";
/// COSMIC's picture for accounts without one (a link to our planet)
const DEFAULT_FACE: &str = "pop-robot.png";
/// Warnings before the session closes, in seconds
const WARNINGS: [u64; 3] = [600, 300, 60];

/// The app, run as sterenn-parental-controls (multicall.rs starts it)
pub fn main() -> Result<(), Box<dyn std::error::Error>> {
    i18n::init(&i18n::PARENTAL);
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--check") {
        let texts = parental_texts::all();
        let checked = i18n::check(&i18n::PARENTAL, &texts);
        std::process::exit(if checked { 0 } else { 1 });
    }
    if args.iter().any(|arg| arg == "--agent") {
        agent();
        return Ok(());
    }
    if args.iter().any(|arg| arg == "--panel") {
        parental_panel::run()?;
        return Ok(());
    }
    let mode = if args.iter().any(|arg| arg == "--more-time") {
        Mode::MoreTime
    } else if let Some(item) = parental_ask::asked(&args) {
        let Some(item) = item else {
            eprintln!("Usage: sterenn-parental-controls --ask site|app NAME");
            std::process::exit(2);
        };
        Mode::Ask(item)
    } else {
        Mode::Parent {
            user: args
                .iter()
                .position(|arg| arg == "--user")
                .and_then(|i| args.get(i + 1).cloned()),
            tab: args
                .iter()
                .position(|arg| arg == "--tab")
                .and_then(|i| args.get(i + 1))
                .and_then(|name| Tab::named(name)),
            family: args.iter().any(|arg| arg == "--family"),
            add: args.iter().any(|arg| arg == "--add"),
            checkup: args.iter().any(|arg| arg == "--checkup"),
            apps: args.iter().any(|arg| arg == "--apps"),
        }
    };
    // A parent's code or password may be typed in these two windows
    if matches!(mode, Mode::MoreTime | Mode::Ask(_)) {
        parental_password_view::keep_private();
    }
    let (size, narrowest) = match mode {
        Mode::MoreTime | Mode::Ask(_) => (SMALL, SMALL.0),
        Mode::Parent { .. } => (SIZE, 640.0),
    };
    let settings = Settings::default()
        .size(cosmic::iced::Size::new(size.0, size.1))
        .size_limits(Limits::NONE.min_width(narrowest).min_height(340.0));
    cosmic::app::run::<App>(settings, mode)?;
    Ok(())
}

/// The account whose session this is
fn session_user() -> String {
    std::env::var("USER").unwrap_or_default()
}

// ---------------------------------------------------------------------------
// The windows
// ---------------------------------------------------------------------------

struct App {
    core: Core,
    mode: Mode,
    page: Page,
    accounts: Vec<Account>,
    /// Whether the accounts were read (the home page waits for them)
    accounts_read: bool,
    /// The time they were read: their time used shows as of then, and
    /// drawing the window never reads the clock
    now: Option<Now>,
    /// The rules being saved, and the next ones to save once that is done
    saving: bool,
    pending: Option<(String, Rules)>,
    name: String,
    password: String,
    password_hidden: bool,
    /// The pictures to pick from, and the one picked, for a new child
    faces: Vec<style::Picture>,
    face: Option<PathBuf>,
    /// The apps for children picked for the new account (none at first),
    /// and whether their list is open
    kids: BTreeSet<String>,
    kids_open: bool,
    /// The rules the new account starts with, and whether they show (the
    /// second step of "Add a child account")
    draft: Rules,
    add_rules: bool,
    /// The tabs of a child's page
    tabs: segmented_button::SingleSelectModel,
    busy: bool,
    /// The more time to give, in minutes, or no limit for the day
    extra: u32,
    no_limit: bool,
    /// "Keep to bedtime": the more time does not go past it
    keep_bedtime: bool,
    /// The child's rules and time, for the "more time" window (read again
    /// after each change in it)
    child: Option<ChildTime>,
    /// The time setting being typed in, and what is typed
    editing: Option<(Field, String)>,
    /// A time typed that could not be read: the child, the setting, and
    /// what to type instead, said under it
    wrong: Option<(String, Field, String)>,
    /// The days whose screen time is shown, and whether Shift is pressed
    days: Days,
    shift: bool,
    /// The applications installed (read when a child's page opens)
    apps: Option<Vec<parental_apps::App>>,
    /// Every launcher, also those not in the applications list
    launchers: Vec<parental_apps::App>,
    /// The apps installed for one child alone, with that child (the service
    /// lists them: parental_watch.rs)
    own_apps: Vec<(String, parental_apps::App)>,
    /// The suggested age of the applications that declare one, by id
    ages: BTreeMap<String, u8>,
    search: String,
    /// The applications allowed when the list opened: the rows stay in
    /// their group while ticked and unticked (parental_apps_page.rs)
    grouped: Option<BTreeSet<String>>,
    /// A site being typed in a list of sites, and whether it was not a
    /// site's name when added
    site: String,
    site_invalid: bool,
    /// The sites refused lately to the child shown ("Only allowed sites"),
    /// and when ("today, 16:42")
    refused: Vec<(String, String)>,
    /// The child account being made, as its page shows it at first
    new_child: Option<Account>,
    /// The child whose page's ⋯ menu is open, and the child account whose
    /// rules "Remove the rules…" asks about
    menu: Option<String>,
    removing: Option<String>,
    /// "Videos and torrents" open over the child's page
    downloads: bool,
    /// What did not work, until closed or done again
    card: Option<Card<Retry>>,
    toasts: Toasts<Message>,
    /// The history tab: what it shows, the days kept
    history: parental_history::History,
    /// The parental code: the parent's dialog, the child's step
    code: Code,
    /// What the family check-up read in the background
    facts: Option<parental_checkup::Facts>,
    /// The child's request, sent as its window opens
    sent: parental_ask::Delivery,
    /// The parent answering a child's request
    answering: parental_answer::Answering,
    /// The computers linked to this one, and linking another
    linked: parental_linked::Linked,
    linking: parental_link::Linking,
}

impl App {
    /// A change that did not work, or a question before one
    fn question(&self) -> Option<Element<'_, Message>> {
        if self.kids_open && self.page == Page::Add {
            return Some(self.kids_dialog());
        }
        self.card
            .as_ref()
            .map(|card| card.dialog(Message::Card))
            .or_else(|| self.remove_dialog())
            .or_else(|| self.downloads_dialog())
            .or_else(|| self.code_dialog())
            .or_else(|| self.answer_dialog())
            .or_else(|| self.link_dialog())
    }

    fn toast(&mut self, message: &'static str) -> Task<Message> {
        self.toasts
            .push(widget::toaster::Toast::new(tr(message)).duration(to_read(tr(message))))
            .map(cosmic::Action::App)
    }

    /// Something did not work: said over the page, whose menu closes
    fn failed(&mut self, title: &str, failure: failure::Failure, retry: Retry) {
        self.menu = None;
        self.core.set_keyboard_nav(true);
        self.card = Some(Card::new(title, failure, retry));
    }

    /// Closes the question shown, in the order of `question`: one under it
    /// stays, with what was typed
    fn close_question(&mut self) -> Task<Message> {
        if self.kids_open && self.page == Page::Add {
            self.kids_open = false;
        } else if let Some(card) = &mut self.card {
            if let CardAction::Close = card.back() {
                self.card = None;
            }
        } else if self.remove_dialog().is_some() {
            self.removing = None;
        } else if self.downloads_dialog().is_some() {
            self.downloads = false;
        } else if self.code_dialog().is_some() {
            return self.code_update(CodeMessage::Close);
        } else if self.answer_dialog().is_some() {
            return self.answer_update(AnswerMessage::Close);
        } else {
            return self.link_update(parental_link::LinkMessage::Close);
        }
        Task::none()
    }

    /// The child account shown
    fn shown_user(&self) -> Option<&str> {
        match &self.page {
            Page::Child(user)
            | Page::Apps(user)
            | Page::SchoolApps(user)
            | Page::Sites(user, _) => Some(user),
            _ => None,
        }
    }

    /// The rules of the child account shown, or those the new account
    /// starts with
    fn shown_rules(&self) -> Option<Rules> {
        if self.page == Page::Add {
            return Some(self.draft.clone());
        }
        let user = self.shown_user()?;
        Some(
            self.account(user)?
                .rules
                .clone()
                .unwrap_or_else(Rules::none),
        )
    }

    /// Whose time settings show: the child account shown, or NEW_CHILD
    fn rules_owner(&self) -> Option<&str> {
        match self.page {
            Page::Add => Some(NEW_CHILD),
            _ => self.shown_user(),
        }
    }

    fn account(&self, user: &str) -> Option<&Account> {
        self.accounts.iter().find(|account| account.user == user)
    }

    /// The page the window opens on, which Back comes back to
    fn first_page(&self) -> Page {
        match self.mode {
            Mode::Parent { family: true, .. } => Page::Family,
            _ => Page::Home,
        }
    }

    /// The title of the first page (the window's)
    fn first_title(&self) -> &'static str {
        match self.mode {
            Mode::Parent { family: true, .. } => "Who uses this computer?",
            _ => "Parental controls",
        }
    }

    /// Escape, Alt + Left, the mouse's back button and the link above a
    /// page's title: a menu or a dialog closes first, then one level up,
    /// from a child's lists (and More time) to the child's page, from the
    /// others to the first page
    fn back(&mut self) -> Task<Message> {
        if self.menu.is_some() {
            return self.remove(parental_remove::Remove::Menu(None));
        }
        if self.question().is_some() {
            return self.close_question();
        }
        // The child's window closes with its own buttons
        if matches!(self.mode, Mode::MoreTime | Mode::Ask(_)) {
            return Task::none();
        }
        self.editing = None;
        if self.page == Page::Add && self.add_rules {
            if !self.busy {
                self.add_rules = false;
                self.wrong = None;
            }
            return Task::none();
        }
        if let Page::Apps(user) | Page::SchoolApps(user) | Page::Sites(user, _) = &self.page {
            self.page = Page::Child(user.clone());
            return Task::none();
        }
        if matches!(self.page, Page::MoreTime(_)) {
            return self.more_time_close();
        }
        if self.page == self.first_page() {
            return Task::none();
        }
        self.page = self.first_page();
        self.refresh()
    }
}

impl Application for App {
    type Executor = executor::Default;
    type Flags = Mode;
    type Message = Message;
    const APP_ID: &'static str = "io.github.sterenn_os.ParentalControls";

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(core: Core, mode: Mode) -> (Self, Task<Message>) {
        let page = match &mode {
            Mode::Parent {
                user: Some(user),
                apps: true,
                ..
            } => Page::Apps(user.clone()),
            Mode::Parent {
                user: Some(user), ..
            } => Page::Child(user.clone()),
            Mode::Parent { family: true, .. } => Page::Family,
            Mode::Parent { checkup: true, .. } => Page::Checkup,
            _ => Page::Home,
        };
        let mut app = App {
            core,
            mode,
            page,
            accounts: Vec::new(),
            accounts_read: false,
            now: None,
            saving: false,
            pending: None,
            name: String::new(),
            password: String::new(),
            password_hidden: true,
            faces: Vec::new(),
            face: None,
            kids: BTreeSet::new(),
            kids_open: false,
            draft: Rules::to_start_with(),
            add_rules: false,
            new_child: None,
            tabs: segmented_button::Model::builder()
                .insert(|b| b.text(tr("Screen time")).data(Tab::Time).activate())
                .insert(|b| b.text(tr("Bedtime")).data(Tab::Bedtime))
                .insert(|b| b.text(tr("Apps")).data(Tab::Apps))
                .insert(|b| b.text(tr("Internet")).data(Tab::Internet))
                .insert(|b| b.text(tr("History")).data(Tab::History))
                .build()
                .marked(),
            busy: false,
            extra: 30,
            no_limit: false,
            keep_bedtime: true,
            child: None,
            editing: None,
            wrong: None,
            days: Now::read().map_or(Days::WEEKDAYS, |now| Days::one(now.weekday)),
            shift: false,
            apps: None,
            launchers: Vec::new(),
            own_apps: Vec::new(),
            ages: BTreeMap::new(),
            search: String::new(),
            grouped: None,
            site: String::new(),
            site_invalid: false,
            refused: Vec::new(),
            menu: None,
            removing: None,
            downloads: false,
            card: None,
            toasts: Toasts::new(Message::CloseToast),
            history: parental_history::History::new(),
            code: Code::default(),
            facts: None,
            sent: parental_ask::Delivery::default(),
            answering: parental_answer::Answering::default(),
            linked: parental_linked::Linked::default(),
            linking: parental_link::Linking::default(),
        };
        let mut sent = Task::none();
        if let Mode::Ask(item) = &app.mode {
            // Its name and picture, for an application
            sent = Task::batch([parental_ask::send(item), load_apps()]);
        }
        if matches!(app.mode, Mode::MoreTime | Mode::Ask(_)) {
            app.child = ChildTime::read(&session_user());
            // (asked at bedtime: the time is for tonight, see open_more_time)
            app.keep_bedtime = !app.child.as_ref().is_some_and(ChildTime::in_bedtime);
            app.code.exists = parental_code::has_code();
            sent = Task::batch([sent, parental_code_view::read_waits(session_user())]);
            // The code or password step at once: the VM test's screenshots
            // of them (tests/vm-lib.sh)
            let step = match std::env::var("STERENN_PARENTAL_PREVIEW").as_deref() {
                Ok("code") if app.code.exists => app.open_code_step(),
                Ok("password") => app.open_password_step(),
                _ => Task::none(),
            };
            sent = Task::batch([sent, step]);
            // A small dialog: only its close button
            app.core.window.show_maximize = false;
            app.core.window.show_minimize = false;
        }
        let title = match app.core.main_window_id() {
            Some(id) => app.set_window_title(tr(app.first_title()).to_owned(), id),
            None => Task::none(),
        };
        // The app's name in the header bar, as in Tools (the child's small
        // window has only its close button)
        if matches!(app.mode, Mode::Parent { .. }) {
            app.set_header_title(tr("Parental controls").to_owned());
        }
        let apps = match (&app.page, &app.mode) {
            (Page::Child(_) | Page::Apps(_), _) => load_apps(),
            // Opened to add a child: its page, as from the button
            (_, Mode::Parent { add: true, .. }) => {
                Task::done(cosmic::Action::App(Message::ShowAdd))
            }
            _ => Task::none(),
        };
        let accounts = app.refresh();
        (app, Task::batch([title, accounts, apps, sent]))
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Accounts(accounts, linked) => {
                self.accounts = accounts;
                self.linked = *linked;
                self.accounts_read = true;
                self.now = Now::read();
                self.code.exists = parental_code::has_code();
                // Opened on the list of applications
                if matches!(self.page, Page::Apps(_)) && self.grouped.is_none() {
                    self.group_apps();
                }
                // Opened on a tab of a child's page: once its account is
                // read (the history needs its days)
                if let Mode::Parent { tab, .. } = &mut self.mode
                    && let Some(tab) = tab.take()
                {
                    let entity = self
                        .tabs
                        .iter()
                        .find(|entity| self.tabs.data::<Tab>(*entity) == Some(&tab));
                    if let Some(entity) = entity {
                        let shown = self.update(Message::Tab(entity));
                        if tab != Tab::History {
                            return shown;
                        }
                        // Last week: a whole week of days
                        self.history.show_week();
                        let before = self.update(Message::History(
                            parental_history::HistoryMessage::Move(false),
                        ));
                        return Task::batch([shown, before]);
                    }
                }
                // The home page's check-up line, and its page
                if matches!(self.mode, Mode::Parent { .. })
                    && matches!(self.page, Page::Home | Page::Checkup)
                {
                    let apps = if self.apps.is_none() {
                        load_apps()
                    } else {
                        Task::none()
                    };
                    return Task::batch([self.read_checkup(), apps]);
                }
            }
            Message::Open(user) => {
                self.page = Page::Child(user);
                self.tabs.choose_first();
                if self.apps.is_none() {
                    return load_apps();
                }
            }
            Message::Back => return self.back(),
            Message::Access(message) => return self.access_update(message),
            Message::Page(key) => return sterenn_apps::page_keys::scroll(key, Message::Page),
            Message::Tab(entity) => {
                self.tabs.choose(entity);
                if self.tabs.active_data::<Tab>() == Some(&Tab::History) {
                    // The days kept, read once for the tab
                    if let Page::Child(user) = &self.page
                        && let Some(account) = self.accounts.iter().find(|a| &a.user == user)
                    {
                        self.history.load(account);
                    }
                    // The applications are shown by name
                    if self.apps.is_none() {
                        return load_apps();
                    }
                }
            }
            Message::AddAdult => process::spawn("cosmic-settings", &["users"]),
            // (unlocked: on every page, to lock again in time)
            Message::Focused => {
                // (Add a child opened with the app, before its window was
                // there to take the keyboard)
                let typing = (matches!(self.page, Page::Add)
                    && self.name.is_empty()
                    && self.password.is_empty())
                .then(|| widget::text_input::focus(field_id()));
                if sterenn_apps::parental_files::given()
                    || (self.accounts_read
                        && matches!(
                            self.page,
                            Page::Home | Page::Family | Page::Checkup | Page::Links
                        ))
                {
                    return Task::batch([self.refresh(), typing.unwrap_or_else(Task::none)]);
                }
                return typing.unwrap_or_else(Task::none);
            }
            Message::Face(face) => self.face = Some(face),
            Message::Faces(faces) => self.faces = faces,
            Message::ShowAdd => return self.show_add(),
            // The new account's: kept until Create
            Message::Rules(rules) if self.page == Page::Add => self.draft = rules,
            Message::Rules(rules) => {
                let Some(user) = self.shown_user().map(str::to_owned) else {
                    return Task::none();
                };
                // Never over rules that could not be read: they would be lost
                if Rules::unreadable(&user) {
                    return load();
                }
                // Shown at once. Saved one change at a time (the password
                // is asked once, then remembered for a few minutes)
                if let Some(account) = self.accounts.iter_mut().find(|a| a.user == user) {
                    account.rules = Some(rules.clone());
                }
                if self.saving {
                    self.pending = Some((user, rules));
                } else {
                    self.saving = true;
                    return save(user, rules);
                }
            }
            Message::Saved(user, rules, result) => {
                self.saving = false;
                if matches!(result, Some(Ok(()))) {
                    App::saved(&user, &rules);
                    if let Some(account) = self.accounts.iter_mut().find(|a| a.user == user) {
                        account.damaged = false;
                    }
                    if let Some((user, rules)) = self.pending.take() {
                        self.saving = true;
                        return save(user, rules);
                    }
                    return Task::none();
                }
                // Canceled or failed: show what is saved
                self.pending = None;
                if let Some(Err(failure)) = result {
                    self.failed(
                        tr("Saving the settings"),
                        failure,
                        Retry::Save(user, Box::new(rules)),
                    );
                }
                return load();
            }
            Message::Name(name) => self.name = name,
            Message::Password(password) => self.password = password,
            Message::TogglePassword => self.password_hidden = !self.password_hidden,
            Message::Next => {
                if self.account_ready() {
                    self.add_rules = true;
                }
            }
            Message::Create => return self.create(),
            Message::Created(user, result) => return self.created(user, result),
            Message::KidsChoose(open) => self.kids_open = open,
            Message::Kid(id, on) => {
                if on {
                    self.kids.insert(id);
                } else {
                    self.kids.remove(&id);
                }
            }
            Message::KidsInstalled(ids, result) => match result {
                Some(Ok(())) => {
                    let toast = self.toast("Apps for children installed");
                    // Their names and icons in the applications list
                    return Task::batch([toast, load_apps()]);
                }
                Some(Err(failure)) => {
                    self.failed(tr("Apps for children"), failure, Retry::Kids(ids));
                }
                None => {}
            },
            Message::Extra(minutes) => {
                self.extra = minutes;
                self.no_limit = false;
                self.read_child_again();
            }
            Message::KeepBedtime(on) => {
                self.keep_bedtime = on;
                self.read_child_again();
            }
            Message::NoLimit => {
                self.no_limit = true;
                self.read_child_again();
            }
            Message::Give => {
                // In the child's session: the parental code, or a parent's
                // password, in a step of this window (the parent's own
                // account asks for their password as usual)
                if matches!(self.mode, Mode::MoreTime | Mode::Ask(_)) {
                    if parental_code::has_code() {
                        return self.open_code_step();
                    }
                    if !self.parents().is_empty() {
                        return self.open_password_step();
                    }
                }
                return self.give_with_password();
            }
            Message::Code(message) => return self.code_update(message),
            Message::Checkup(message) => return self.checkup_update(message),
            Message::Given(result) => {
                self.busy = false;
                match result {
                    Some(Ok(())) => return self.more_time_given(),
                    Some(Err(failure)) => {
                        self.failed(self.give_title(), failure, Retry::Give);
                    }
                    None => {}
                }
            }
            Message::Card(message) => {
                let Some(card) = &mut self.card else {
                    return Task::none();
                };
                match card.update(message) {
                    CardAction::None => {}
                    CardAction::Close => self.card = None,
                    CardAction::Retry(retry) => {
                        self.card = None;
                        match retry {
                            Retry::Save(user, rules) => {
                                self.saving = true;
                                return save(user, *rules);
                            }
                            Retry::Create => return self.update(Message::Create),
                            Retry::Give => return self.update(Message::Give),
                            Retry::Code => return self.update(Message::Code(CodeMessage::Open)),
                            Retry::Unlock => return self.access_update(AccessMessage::Unlock),
                            Retry::Remove(user) => {
                                return self.remove(parental_remove::Remove::Confirm(user));
                            }
                            Retry::Kids(ids) => {
                                let toast = self.toast("Installing the apps for children…");
                                return Task::batch([toast, install_kids_apps(ids)]);
                            }
                            Retry::Answer(target, word) => return self.give_answer(*target, word),
                            Retry::Unlink(id) => {
                                let _ = self.link_update(parental_link::LinkMessage::Unlink(id));
                                return self.link_update(parental_link::LinkMessage::UnlinkNow);
                            }
                        }
                    }
                }
            }
            Message::Step(field, up) => {
                self.editing = None;
                self.wrong = None;
                if let Some(mut rules) = self.shown_rules() {
                    field.step_in(&mut rules, up);
                    return self.update(Message::Rules(rules));
                }
            }
            Message::Day(weekday) => {
                self.days = self.days.click(weekday, self.shift);
                return self.update(Message::Commit);
            }
            Message::Days(days) => {
                self.days = days;
                return self.update(Message::Commit);
            }
            Message::Shift(pressed) => self.shift = pressed,
            Message::Edit(field, typed) => {
                self.editing = Some((field, typed));
                self.wrong = None;
            }
            Message::Commit => return self.commit(),
            Message::AppsLoaded(apps, launchers, ages, own) => {
                self.apps_loaded(apps, launchers, ages, own);
            }
            Message::OpenApps(user) => {
                self.search.clear();
                self.page = Page::Apps(user);
                self.group_apps();
                let typing = widget::text_input::focus(parental_apps_page::search_id());
                if self.apps.is_none() {
                    return Task::batch([load_apps(), typing]);
                }
                return typing;
            }
            Message::OpenSchoolApps(user) => {
                self.search.clear();
                self.page = Page::SchoolApps(user);
                if self.apps.is_none() {
                    return load_apps();
                }
            }
            Message::LimitEnd(end) => return self.limit_end(end),
            Message::SchoolApp(id, on) => return self.school_app(id, on),
            Message::Search(search) => self.search = search,
            Message::OpenMoreTime(user) => self.open_more_time(user),
            Message::OpenSites(user, list) => {
                self.site.clear();
                self.site_invalid = false;
                self.refused = refused_sites(&user);
                self.page = Page::Sites(user, list);
                return widget::text_input::focus(field_id());
            }
            Message::SiteInput(site) => {
                self.site = site;
                self.site_invalid = false;
            }
            Message::AddSite => return self.add_site(),
            Message::RemoveSite(site) => return self.remove_site(site),
            Message::History(message) => return self.history_update(message),
            Message::AllowRefused(site) => return self.allow_refused(site),
            Message::AppsEnabled(on) => return self.apps_enabled(on),
            Message::FamilyFolder(on) => {
                let Some(mut rules) = self.shown_rules() else {
                    return Task::none();
                };
                rules.family_folder = on;
                return self.update(Message::Rules(rules));
            }
            Message::Phone(on) => {
                let Some(mut rules) = self.shown_rules() else {
                    return Task::none();
                };
                rules.phone = on;
                return self.update(Message::Rules(rules));
            }
            Message::Board(on) => {
                let Some(mut rules) = self.shown_rules() else {
                    return Task::none();
                };
                rules.board = on;
                return self.update(Message::Rules(rules));
            }
            Message::Remove(message) => return self.remove(message),
            Message::Downloads(open) => self.downloads = open,
            Message::Allow(id, on) => return self.allow(id, on),
            Message::BlockTerminals => return self.block_terminals(),
            Message::AllowAll(on) => return self.allow_all(on),
            Message::Undo(id, allowed) => return self.undo(id, allowed),
            Message::Close => return self.more_time_close(),
            Message::Sent(sent) => {
                self.sent = sent;
                // Its state at once: the requests, the linked computers
                return self.link_update(parental_link::LinkMessage::Tick);
            }
            Message::Answer(message) => return self.answer_update(message),
            Message::Link(message) => return self.link_update(message),
            Message::AskTime => return self.ask_time(),
            Message::AskAgain => return self.ask_again(),
            Message::OpenAsked => return self.open_asked(),
            Message::Enter => return self.enter(),
            Message::CloseToast(id) => self.toasts.remove(id),
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let page = match (&self.mode, &self.page) {
            (Mode::MoreTime, _) => self.more_time(),
            (Mode::Ask(item), _) => self.ask_window(item),
            (Mode::Parent { .. }, _) if self.locked() => self.locked_page(),
            (Mode::Parent { .. }, Page::Home) => self.home(),
            (Mode::Parent { .. }, Page::Family) => self.family(),
            (Mode::Parent { .. }, Page::Child(user)) => self.child(user),
            (Mode::Parent { .. }, Page::Apps(user)) => self.apps_page(user),
            (Mode::Parent { .. }, Page::SchoolApps(user)) => self.school_apps_page(user),
            (Mode::Parent { .. }, Page::Sites(user, list)) => self.sites_page(user, *list),
            (Mode::Parent { .. }, Page::Add) => self.add(),
            (Mode::Parent { .. }, Page::Checkup) => self.checkup(),
            (Mode::Parent { .. }, Page::Links) => self.links_page(),
            // Its dialog over the child's page (App::dialog)
            (Mode::Parent { .. }, Page::MoreTime(user)) => self.child(user),
        };
        self.toasts.over(page)
    }

    /// A dialog over the page (a card in the page would push its rows
    /// down), as in Control Center and the tour: a question, else the
    /// parent's More time
    fn dialog(&self) -> Option<Element<'_, Message>> {
        let dialog = self.question().or_else(|| self.more_time_dialog());
        dialog.map(|dialog| space_key::in_dialog_with(dialog, Some(Message::Enter)))
    }

    /// Shift, for a click on a day of the week that adds it. The window
    /// back in front. Back as in a web browser, as in Tools
    fn subscription(&self) -> cosmic::iced::Subscription<Message> {
        use cosmic::iced::{Event, event, keyboard, window};
        let keys = event::listen_with(|event, status, _| match event {
            Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) => {
                Some(Message::Shift(modifiers.shift()))
            }
            _ if sterenn_apps::page_keys::is_back(&event, status) => Some(Message::Back),
            Event::Window(window::Event::Focused) => Some(Message::Focused),
            // Not when a button or a field has it: they take Enter. Nor
            // when a key held down repeats it: Enter kept pressed in a
            // field would go on to the next step's button
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Enter),
                repeat: false,
                ..
            }) if status == event::Status::Ignored => Some(Message::Enter),
            _ => None,
        });
        let page = sterenn_apps::page_keys::keys().map(Message::Page);
        cosmic::iced::Subscription::batch([keys, page, self.menu_keys(), self.link_subscription()])
    }

    fn on_escape(&mut self) -> Task<Message> {
        self.back()
    }

    /// Ctrl + F: the search of the list of applications
    fn on_search(&mut self) -> Task<Message> {
        widget::text_input::focus(parental_apps_page::search_id())
    }

    /// Closing the window ends the app (lib.rs, quit)
    fn on_close_requested(&self, id: cosmic::iced::window::Id) -> Option<Message> {
        sterenn_apps::quit_if_main(&self.core, id);
        None
    }
}

#[cfg(test)]
#[path = "parental_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "parental_people_use_tests.rs"]
mod people_use_tests;
#[cfg(test)]
#[path = "parental_use_tests.rs"]
mod use_tests;
