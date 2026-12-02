// Sterenn OS Parental controls: how long and when children can use the
// computer, their applications and a web filter.
//
//   sterenn-parental-controls               the parent's window (--add: adding a child)
//   sterenn-parental-controls --user NAME   a child's page (--tab apps|internet|history)
//   sterenn-parental-controls --family      "Who uses this computer?"
//   sterenn-parental-controls --more-time   the child's "More time" window
//   sterenn-parental-controls --agent       the warnings in a child's session
//   sterenn-parental-controls --panel       the time left, in a child's panel
//   sterenn-parental-controls --check       every text has its translations
//
// The service applies the rules (parental_daemon.rs).

use cosmic::app::{Core, Settings, Task};
use cosmic::iced::core::text::Wrapping;
use cosmic::iced::{Alignment, Length, Limits};
use cosmic::widget::{self, segmented_button, settings, text, toaster::Toasts};
use cosmic::{Application, ApplicationExt, Apply, Element, cosmic_theme, executor, theme};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

// What the apps share (lib.rs), reached from this program's own modules as
// crate::failure, crate::i18n...
use sterenn_apps::{
    failure, i18n, parental_apps, parental_rules, parental_sites, process, style, units,
};

mod parental_accounts;
mod parental_agent;
mod parental_apps_page;
mod parental_family;
mod parental_fields;
mod parental_focus;
mod parental_history;
mod parental_kids;
mod parental_more_time;
mod parental_panel;
mod parental_remove;
mod parental_school;
mod parental_site_lists;
mod parental_texts;
mod parental_view;
use failure::{Card, CardAction, CardMessage, Outcome};
use i18n::{fill, tr};
use parental_accounts::{Account, accounts, user_from_name};
use parental_agent::*;
use parental_fields::*;
use parental_kids::*;
use parental_more_time::*;
use parental_rules::{Now, Rules, Usage};
use parental_site_lists::refused_sites;
use parental_texts::TEXTS;
use parental_view::*;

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
/// COSMIC's picture for accounts without one (a link to our planet)
const DEFAULT_FACE: &str = "pop-robot.png";
/// Warnings before the session closes, in seconds
const WARNINGS: [u64; 3] = [600, 300, 60];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    i18n::init(&i18n::PARENTAL);
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--check") {
        let texts: Vec<&str> = [
            TEXTS,
            parental_history::TEXTS,
            parental_panel::TEXTS,
            failure::TEXTS,
            units::TEXTS,
        ]
        .concat();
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
        }
    };
    let size = match mode {
        // The child's picture, the title, the amount, ready-made amounts,
        // bedtime, no limit, when the session closes and the buttons
        Mode::MoreTime => cosmic::iced::Size::new(440.0, 620.0),
        // What a 1366x768 screen leaves under the top panel: the child's
        // page is in tabs so that it fits (the history's chart and its five
        // applications set the height)
        Mode::Parent { .. } => cosmic::iced::Size::new(760.0, 720.0),
    };
    let settings = Settings::default()
        .size(size)
        .size_limits(Limits::NONE.min_width(440.0).min_height(340.0));
    cosmic::app::run::<App>(settings, mode)?;
    Ok(())
}

fn user_name() -> String {
    std::env::var("USER").unwrap_or_default()
}

// ---------------------------------------------------------------------------
// The windows
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
enum Mode {
    /// The parent's window, maybe on a tab of a child's page or adding a
    /// child; or "Who uses this computer?" (the family page first)
    Parent {
        user: Option<String>,
        tab: Option<Tab>,
        family: bool,
        add: bool,
    },
    /// The "more time" window, in a child's session
    MoreTime,
}

#[derive(Clone, Debug, PartialEq)]
enum Page {
    Home,
    /// "Who uses this computer?": the adults and the children
    Family,
    Child(String),
    /// The applications a child may use
    Apps(String),
    /// The applications that stay once the screen time is used up
    SchoolApps(String),
    /// A child's list of sites: blocked, exceptions or allowed
    Sites(String, SiteList),
    Add,
}

/// A child's lists of sites
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SiteList {
    Blocked,
    /// Sites that open even if the family filter blocks them
    Exceptions,
    /// The only sites that open, with "Only allowed sites"
    Allowed,
    /// The only sites that open once the screen time is used up, with
    /// "Keep the applications for school"
    School,
}

/// The tabs of a child's page
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tab {
    /// Screen time and bedtime
    Time,
    Apps,
    Internet,
    /// The screen time of a day, a week or a month (parental_history.rs)
    History,
}

impl Tab {
    /// From its name on the command line
    fn named(name: &str) -> Option<Tab> {
        match name {
            "apps" => Some(Tab::Apps),
            "internet" => Some(Tab::Internet),
            "history" => Some(Tab::History),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
enum Message {
    Accounts(Vec<Account>),
    Open(String),
    /// A tab of the child's page
    Tab(segmented_button::Entity),
    /// A picture picked for the new child account
    Face(PathBuf),
    Back,
    ShowAdd,
    /// "Add an adult": COSMIC Settings' Users page
    AddAdult,
    /// The window back in front: the accounts read again (one made in
    /// COSMIC Settings meanwhile)
    Focused,
    /// The list of the apps for children opened (true) or closed, an app
    /// picked or not, and the end of their install
    KidsChoose(bool),
    Kid(String, bool),
    KidsInstalled(Vec<String>, Outcome),
    /// A change to the rules of the account shown
    Rules(Rules),
    /// End of saving the rules: whether it worked (None: cancelled)
    Saved(String, Rules, Outcome),
    Name(String),
    Password(String),
    TogglePassword,
    Create,
    Created(String, Outcome),
    /// More time: a ready-made amount, - or +, typed (then done with it)
    Extra(u32),
    ExtraStep(bool),
    ExtraEdit(String),
    ExtraCommit,
    /// "No limit today" turned on or off
    NoLimit(bool),
    /// "Keep to bedtime" turned on or off
    KeepBedtime(bool),
    Give,
    Given(Outcome),
    Card(CardMessage),
    Close,
    CloseToast(widget::ToastId),
    /// A click on a day of the week, to set its screen time
    Day(u32),
    /// "School days", "Weekend" or "All week": those days at once
    Days(Days),
    /// Shift pressed or released (a click on a day adds it)
    Shift(bool),
    /// - or + next to a time setting
    Step(Field, bool),
    /// Typing in a time setting, then done with it (Enter or elsewhere)
    Edit(Field, String),
    Commit,
    /// The installed applications, read
    /// The applications list, and every launcher (names of the windows in
    /// front)
    AppsLoaded(Vec<parental_apps::App>, Vec<parental_apps::App>),
    OpenApps(String),
    Search(String),
    /// "Applications validated by a parent" turned on or off
    AppsEnabled(bool),
    /// May add and change files in the Family folder
    FamilyFolder(bool),
    /// An application ticked or unticked
    Allow(String, bool),
    /// "Keep the applications for school" turned on or off, the page of those
    /// applications, one ticked or unticked
    SchoolEnabled(bool),
    OpenSchoolApps(String),
    SchoolApp(String, bool),
    /// "Block it": the terminals allowed, unticked
    BlockTerminals,
    /// "Allow all" (true) or "Block all": the applications the search finds
    AllowAll(bool),
    /// A toast's Undo: the allowed applications as they were
    Undo(widget::ToastId, BTreeSet<String>),
    /// "Modify…": a child's list of sites
    OpenSites(String, SiteList),
    /// Typing a site, then adding it to the list shown
    SiteInput(String),
    AddSite,
    /// A site removed from the list shown
    RemoveSite(String),
    /// "Social networks" ticked or unticked
    BlockSocial(bool),
    /// "Allow" next to a site refused lately
    AllowRefused(String),
    /// "No longer a child…"
    Remove(parental_remove::Remove),
    /// The history tab's controls
    History(parental_history::HistoryMessage),
}

struct App {
    core: Core,
    mode: Mode,
    page: Page,
    accounts: Vec<Account>,
    /// Whether the accounts were read (the home page waits for them)
    accounts_read: bool,
    /// The rules being saved, and the next ones to save once that is done
    saving: bool,
    pending: Option<(String, Rules)>,
    name: String,
    password: String,
    password_hidden: bool,
    /// The pictures to pick from, and the one picked, for a new child
    faces: Vec<(PathBuf, widget::image::Handle)>,
    face: Option<PathBuf>,
    /// The apps for children picked for the new account, and whether
    /// their list is open
    kids: BTreeSet<String>,
    kids_open: bool,
    /// The tabs of a child's page
    tabs: segmented_button::SingleSelectModel,
    busy: bool,
    /// The more time to give, in minutes, what is typed in its field, and
    /// "No limit today"
    extra: u32,
    extra_typed: Option<String>,
    no_limit: bool,
    /// "Keep to bedtime": the more time does not go past it
    keep_bedtime: bool,
    /// The child's rules and time, for the "more time" window (read again
    /// after each change in it)
    child: Option<ChildTime>,
    /// The time setting being typed in, and what is typed
    editing: Option<(Field, String)>,
    /// The days whose screen time is shown, and whether Shift is pressed
    days: Days,
    shift: bool,
    /// The applications installed (read when a child's page opens)
    apps: Option<Vec<parental_apps::App>>,
    /// Every launcher, also those not in the applications list
    launchers: Vec<parental_apps::App>,
    search: String,
    /// A site being typed in a list of sites, and whether it was not a
    /// site's name when added
    site: String,
    site_invalid: bool,
    /// The sites refused lately to the child shown ("Only allowed sites"),
    /// and when ("today, 16:42")
    refused: Vec<(String, String)>,
    /// The child account whose rules "No longer a child…" asks about
    removing: Option<String>,
    /// What did not work, until closed or done again
    card: Option<Card<Retry>>,
    toasts: Toasts<Message>,
    /// The history tab: what it shows, the days kept
    history: parental_history::History,
}

/// What a card's "Try again" does again
#[derive(Clone, Debug)]
enum Retry {
    Save(String, Rules),
    Create,
    Give,
    Remove(String),
    /// Installing the apps for children
    Kids(Vec<String>),
}

fn load() -> Task<Message> {
    Task::perform(
        async {
            tokio::task::spawn_blocking(accounts)
                .await
                .unwrap_or_default()
        },
        |accounts| cosmic::Action::App(Message::Accounts(accounts)),
    )
}

fn load_apps() -> Task<Message> {
    Task::perform(
        async {
            tokio::task::spawn_blocking(|| {
                let lang = std::env::var("LANG").unwrap_or_default();
                (
                    parental_apps::installed(&lang),
                    parental_apps::launchers(&lang),
                )
            })
            .await
            .unwrap_or_default()
        },
        |(apps, launchers)| cosmic::Action::App(Message::AppsLoaded(apps, launchers)),
    )
}

fn save(user: String, rules: Rules) -> Task<Message> {
    let user_shown = user.clone();
    let args = vec![HELPER.to_owned(), "set".to_owned(), user];
    let json = rules.to_json();
    Task::perform(failure::run("pkexec", args, Some(json)), move |result| {
        cosmic::Action::App(Message::Saved(user_shown.clone(), rules.clone(), result))
    })
}

impl App {
    fn toast(&mut self, message: &'static str) -> Task<Message> {
        self.toasts
            .push(widget::toaster::Toast::new(tr(message)))
            .map(cosmic::Action::App)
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

    /// The rules of the child account shown
    fn shown_rules(&self) -> Option<Rules> {
        let user = self.shown_user()?;
        Some(
            self.account(user)?
                .rules
                .clone()
                .unwrap_or_else(Rules::none),
        )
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

    /// "Back" in the header bar, on every page but the first
    fn header_start(&self) -> Vec<Element<'_, Message>> {
        if matches!(self.mode, Mode::Parent { .. }) && self.page != self.first_page() {
            vec![
                widget::button::text(tr("Back"))
                    .leading_icon(widget::icon::from_name("go-previous-symbolic"))
                    .on_press(Message::Back)
                    .into(),
            ]
        } else {
            Vec::new()
        }
    }

    fn init(core: Core, mode: Mode) -> (Self, Task<Message>) {
        let page = match &mode {
            Mode::Parent {
                user: Some(user), ..
            } => Page::Child(user.clone()),
            Mode::Parent { family: true, .. } => Page::Family,
            _ => Page::Home,
        };
        let mut app = App {
            core,
            mode,
            page,
            accounts: Vec::new(),
            accounts_read: false,
            saving: false,
            pending: None,
            name: String::new(),
            password: String::new(),
            password_hidden: true,
            faces: Vec::new(),
            face: None,
            kids: all_kids_apps(),
            kids_open: false,
            tabs: segmented_button::Model::builder()
                .insert(|b| b.text(tr("Screen time")).data(Tab::Time).activate())
                .insert(|b| b.text(tr("Applications")).data(Tab::Apps))
                .insert(|b| b.text(tr("Internet")).data(Tab::Internet))
                .insert(|b| b.text(tr("History")).data(Tab::History))
                .build(),
            busy: false,
            extra: 30,
            extra_typed: None,
            no_limit: false,
            keep_bedtime: true,
            child: None,
            editing: None,
            days: Now::read().map_or(Days::WEEKDAYS, |now| Days::one(now.weekday)),
            shift: false,
            apps: None,
            launchers: Vec::new(),
            search: String::new(),
            site: String::new(),
            site_invalid: false,
            refused: Vec::new(),
            removing: None,
            card: None,
            toasts: Toasts::new(Message::CloseToast),
            history: parental_history::History::new(),
        };
        if matches!(app.mode, Mode::MoreTime) {
            app.child = ChildTime::read();
            // A small dialog: only its close button
            app.core.window.show_maximize = false;
            app.core.window.show_minimize = false;
        }
        let title = match (&app.mode, app.core.main_window_id()) {
            (Mode::Parent { family: true, .. }, Some(id)) => {
                app.set_window_title(tr("Who uses this computer?").to_owned(), id)
            }
            (_, Some(id)) => app.set_window_title(tr("Parental controls").to_owned(), id),
            (_, None) => Task::none(),
        };
        let apps = match (&app.page, &app.mode) {
            (Page::Child(_), _) => load_apps(),
            // Opened to add a child: its page, as from the button
            (_, Mode::Parent { add: true, .. }) => {
                Task::done(cosmic::Action::App(Message::ShowAdd))
            }
            _ => Task::none(),
        };
        (app, Task::batch([title, load(), apps]))
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Accounts(accounts) => {
                self.accounts = accounts;
                self.accounts_read = true;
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
            }
            Message::Open(user) => {
                self.page = Page::Child(user);
                self.tabs.activate_position(0);
                if self.apps.is_none() {
                    return load_apps();
                }
            }
            Message::Back => {
                self.editing = None;
                // From the applications or the sites, back to the child's page
                if let Page::Apps(user) | Page::SchoolApps(user) | Page::Sites(user, _) = &self.page
                {
                    self.page = Page::Child(user.clone());
                    return Task::none();
                }
                self.page = self.first_page();
                return load();
            }
            Message::Tab(entity) => {
                self.tabs.activate(entity);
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
            Message::Focused => {
                if self.accounts_read && matches!(self.page, Page::Home | Page::Family) {
                    return load();
                }
            }
            Message::Face(face) => self.face = Some(face),
            Message::ShowAdd => {
                self.name.clear();
                self.password.clear();
                self.faces = faces();
                // A different picture for each new child, to change at will
                self.face = self
                    .faces
                    .get(self.accounts.len() * 7 % self.faces.len().max(1))
                    .map(|(face, _)| face.clone());
                self.kids = all_kids_apps();
                self.kids_open = false;
                self.page = Page::Add;
                // The usual applications are ticked for the new account
                if self.apps.is_none() {
                    return load_apps();
                }
            }
            Message::Rules(rules) => {
                let Some(user) = self.shown_user().map(str::to_owned) else {
                    return Task::none();
                };
                // Shown at once; saved one change at a time (the password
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
                    if let Some((user, rules)) = self.pending.take() {
                        self.saving = true;
                        return save(user, rules);
                    }
                    return Task::none();
                }
                // Cancelled or failed: show what is saved
                self.pending = None;
                if let Some(Err(failure)) = result {
                    self.card = Some(Card::new(
                        tr("Saving the settings"),
                        failure,
                        Retry::Save(user, rules),
                    ));
                }
                return load();
            }
            Message::Name(name) => self.name = name,
            Message::Password(password) => self.password = password,
            Message::TogglePassword => self.password_hidden = !self.password_hidden,
            Message::Create => {
                let name = self.name.trim().to_owned();
                // Once the applications are read (the usual ones are ticked)
                if name.is_empty() || self.password.is_empty() || self.busy || self.apps.is_none() {
                    return Task::none();
                }
                let taken: Vec<String> = self.accounts.iter().map(|a| a.user.clone()).collect();
                let user = user_from_name(&name, &taken);
                self.busy = true;
                let mut args = vec![
                    HELPER.to_owned(),
                    "add-child".to_owned(),
                    user.clone(),
                    name,
                ];
                if let Some(face) = &self.face {
                    args.push(face.to_string_lossy().into_owned());
                }
                // The usual applications and the apps for children (allowed
                // before they are installed)
                let mut allowed = self.usual_apps();
                allowed.extend(self.kids.iter().cloned());
                let rules = Rules::new_child(allowed);
                let input = format!("{}\n{}", self.password, rules.to_json());
                self.card = None;
                return Task::perform(failure::run("pkexec", args, Some(input)), move |result| {
                    cosmic::Action::App(Message::Created(user.clone(), result))
                });
            }
            Message::Created(user, result) => {
                self.busy = false;
                match result {
                    Some(Ok(())) => {
                        self.password.clear();
                        self.page = Page::Child(user);
                        self.tabs.activate_position(0);
                        let kids = self.kids_to_install();
                        if kids.is_empty() {
                            return load();
                        }
                        let toast = self.toast("Installing the apps for children…");
                        return Task::batch([load(), toast, install_kids_apps(kids)]);
                    }
                    Some(Err(failure)) => {
                        self.card =
                            Some(Card::new(tr("Add a child account"), failure, Retry::Create));
                    }
                    None => {}
                }
            }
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
                    self.card = Some(Card::new(
                        tr("Apps for children"),
                        failure,
                        Retry::Kids(ids),
                    ));
                }
                None => {}
            },
            Message::Extra(minutes) => {
                self.extra_typed = None;
                self.extra = minutes;
                self.child = ChildTime::read();
            }
            Message::ExtraStep(up) => {
                self.extra_typed = None;
                self.extra = extra_step(self.extra, up);
                self.child = ChildTime::read();
            }
            Message::ExtraEdit(typed) => self.extra_typed = Some(typed),
            Message::ExtraCommit => {
                self.child = ChildTime::read();
                return self.commit_extra().unwrap_or_else(Task::none);
            }
            Message::KeepBedtime(on) => {
                self.keep_bedtime = on;
                self.child = ChildTime::read();
            }
            Message::NoLimit(on) => {
                self.no_limit = on;
                self.child = ChildTime::read();
            }
            Message::Give => {
                // What was typed and not done with yet counts
                if let Some(wrong) = self.commit_extra() {
                    return wrong;
                }
                self.busy = true;
                let mut args = vec![EXTEND.to_owned(), user_name()];
                if self.no_limit {
                    args.push("day".to_owned());
                } else {
                    args.push(self.extra.to_string());
                    args.push(if self.keep_bedtime { "bedtime" } else { "late" }.to_owned());
                }
                self.card = None;
                return Task::perform(failure::run("pkexec", args, None), |result| {
                    cosmic::Action::App(Message::Given(result))
                });
            }
            Message::Given(result) => {
                self.busy = false;
                match result {
                    Some(Ok(())) => sterenn_apps::quit(),
                    Some(Err(failure)) => {
                        self.card = Some(Card::new(tr("Ask for more time"), failure, Retry::Give));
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
                                return save(user, rules);
                            }
                            Retry::Create => return self.update(Message::Create),
                            Retry::Give => return self.update(Message::Give),
                            Retry::Remove(user) => {
                                return self.remove(parental_remove::Remove::Confirm(user));
                            }
                            Retry::Kids(ids) => {
                                let toast = self.toast("Installing the apps for children…");
                                return Task::batch([toast, install_kids_apps(ids)]);
                            }
                        }
                    }
                }
            }
            Message::Step(field, up) => {
                self.editing = None;
                if let Some(mut rules) = self.shown_rules() {
                    let value = field.step(field.get(&rules), up);
                    field.set(&mut rules, value);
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
            Message::Edit(field, typed) => self.editing = Some((field, typed)),
            Message::Commit => {
                let Some((field, typed)) = self.editing.take() else {
                    return Task::none();
                };
                let Some(mut rules) = self.shown_rules() else {
                    return Task::none();
                };
                match field.parse(&typed) {
                    Some(value) if field.holds(&rules, value) => {}
                    Some(value) => {
                        field.set(&mut rules, value);
                        return self.update(Message::Rules(rules));
                    }
                    None => {
                        return self.toast(if field.is_clock() {
                            "Type a time, for example 20:45."
                        } else {
                            "Type a duration, for example 45 or 1:20."
                        });
                    }
                }
            }
            Message::AppsLoaded(apps, launchers) => {
                self.apps = Some(apps);
                self.launchers = launchers;
            }
            Message::OpenApps(user) => {
                self.search.clear();
                self.page = Page::Apps(user);
                if self.apps.is_none() {
                    return load_apps();
                }
            }
            Message::OpenSchoolApps(user) => {
                self.search.clear();
                self.page = Page::SchoolApps(user);
                if self.apps.is_none() {
                    return load_apps();
                }
            }
            Message::SchoolEnabled(on) => return self.school_enabled(on),
            Message::SchoolApp(id, on) => return self.school_app(id, on),
            Message::Search(search) => self.search = search,
            Message::OpenSites(user, list) => {
                self.site.clear();
                self.site_invalid = false;
                self.refused = refused_sites(&user);
                self.page = Page::Sites(user, list);
            }
            Message::SiteInput(site) => {
                self.site = site;
                self.site_invalid = false;
            }
            Message::AddSite => return self.add_site(),
            Message::RemoveSite(site) => return self.remove_site(site),
            Message::BlockSocial(on) => {
                let Some(mut rules) = self.shown_rules() else {
                    return Task::none();
                };
                rules.block_social = on;
                return self.update(Message::Rules(rules));
            }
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
            Message::Remove(message) => return self.remove(message),
            Message::Allow(id, on) => return self.allow(id, on),
            Message::BlockTerminals => return self.block_terminals(),
            Message::AllowAll(on) => return self.allow_all(on),
            Message::Undo(id, allowed) => return self.undo(id, allowed),
            Message::Close => sterenn_apps::quit(),
            Message::CloseToast(id) => self.toasts.remove(id),
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let page = match (&self.mode, &self.page) {
            (Mode::MoreTime, _) => self.more_time(),
            (Mode::Parent { .. }, Page::Home) => self.home(),
            (Mode::Parent { .. }, Page::Family) => self.family(),
            (Mode::Parent { .. }, Page::Child(user)) => self.child(user),
            (Mode::Parent { .. }, Page::Apps(user)) => self.apps_page(user),
            (Mode::Parent { .. }, Page::SchoolApps(user)) => self.school_apps_page(user),
            (Mode::Parent { .. }, Page::Sites(user, list)) => self.sites_page(user, *list),
            (Mode::Parent { .. }, Page::Add) => self.add(),
        };
        widget::toaster(&self.toasts, page)
    }

    /// A change that did not work, or a question before one: a dialog over
    /// the page (a card in the page would push its rows down), as in
    /// Sterenn OS Tools and the tour
    fn dialog(&self) -> Option<Element<'_, Message>> {
        if self.kids_open && self.page == Page::Add {
            return Some(self.kids_dialog());
        }
        self.card
            .as_ref()
            .map(|card| card.dialog(Message::Card))
            .or_else(|| self.remove_dialog())
    }

    /// Shift, for a click on a day of the week that adds it; the window
    /// back in front
    fn subscription(&self) -> cosmic::iced::Subscription<Message> {
        use cosmic::iced::{Event, event, keyboard, window};
        event::listen_with(|event, _, _| match event {
            Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) => {
                Some(Message::Shift(modifiers.shift()))
            }
            Event::Window(window::Event::Focused) => Some(Message::Focused),
            _ => None,
        })
    }

    /// Escape closes that dialog
    fn on_escape(&mut self) -> Task<Message> {
        self.card = None;
        self.removing = None;
        self.kids_open = false;
        Task::none()
    }

    /// Closing the window ends the app (lib.rs, quit)
    fn on_close_requested(&self, id: cosmic::iced::window::Id) -> Option<Message> {
        sterenn_apps::quit_if_main(&self.core, id);
        None
    }
}
