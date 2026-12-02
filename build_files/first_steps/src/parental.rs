// Sterenn OS Parental controls: how long and when children can use the
// computer, their applications and a web filter.
//
//   sterenn-parental-controls               the parent's window
//   sterenn-parental-controls --user NAME   the same, on a child's page
//   sterenn-parental-controls --more-time   the child's "More time" window
//   sterenn-parental-controls --agent       the warnings in a child's session
//   sterenn-parental-controls --panel       the time left, in a child's panel
//   sterenn-parental-controls --check       every text has its translations
//
// The rules are changed through sterenn-parental-helper and applied by the
// service (parental_daemon.rs).

use cosmic::app::{Core, Settings, Task};
use cosmic::iced::core::text::Wrapping;
use cosmic::iced::{Alignment, Length, Limits};
use cosmic::widget::{self, segmented_button, settings, text, toaster::Toasts};
use cosmic::{Application, ApplicationExt, Apply, Element, cosmic_theme, executor, theme};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

// What the apps share (lib.rs), reached from this program's own modules as
// crate::failure, crate::i18n...
use sterenn_apps::{failure, i18n, parental_apps, parental_rules, parental_sites, style, units};

mod parental_accounts;
mod parental_agent;
mod parental_fields;
mod parental_focus;
mod parental_history;
mod parental_more_time;
mod parental_panel;
mod parental_remove;
mod parental_site_lists;
mod parental_texts;
mod parental_view;
use failure::{Card, CardAction, CardMessage, Outcome};
use i18n::{fill, tr};
use parental_accounts::{Account, accounts, user_from_name};
use parental_agent::*;
use parental_fields::*;
use parental_more_time::*;
use parental_rules::{Now, Rules, Usage};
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
        Mode::Parent(
            args.iter()
                .position(|arg| arg == "--user")
                .and_then(|i| args.get(i + 1).cloned()),
        )
    };
    let size = match mode {
        // The child's picture, the title, the amount, ready-made amounts,
        // bedtime, no limit, when the session closes and the buttons
        Mode::MoreTime => cosmic::iced::Size::new(440.0, 620.0),
        // What a 1366x768 screen leaves under the top panel: the child's
        // page is in tabs so that it fits (the history's chart and its five
        // applications set the height)
        Mode::Parent(_) => cosmic::iced::Size::new(760.0, 720.0),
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

/// A Wayland app id as a name: its last part, capitalized
/// (org.kde.krita: Krita)
fn pretty_id(id: &str) -> String {
    let last = id.rsplit('.').next().unwrap_or(id);
    let mut chars = last.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// The sites refused lately to a child, the latest first, and when:
/// "today, 16:42", "yesterday, 20:05"
fn refused_sites(user: &str) -> Vec<(String, String)> {
    let Some(now) = Now::read() else {
        return Vec::new();
    };
    // Local midnight, as the service counts days
    let today = now.unix - i64::from(now.minute) * 60;
    parental_sites::load_attempts(user)
        .into_iter()
        .filter_map(|attempt| {
            let unix = i64::try_from(attempt.unix).ok()?;
            let (day, since) = if unix >= today {
                (tr("today, {}"), unix - today)
            } else {
                (tr("yesterday, {}"), unix - (today - 24 * 3600))
            };
            let minute = u32::try_from(since / 60).ok()?.min(24 * 60 - 1);
            Some((
                attempt.site,
                day.replace("{}", &parental_rules::clock(minute)),
            ))
        })
        .collect()
}

/// "1 h 20 min", "2 h", "25 min"
fn duration(seconds: u64) -> String {
    let minutes = seconds / 60;
    let (h, m) = (minutes / 60, minutes % 60);
    if h == 0 {
        tr("{m} min").replace("{m}", &m.to_string())
    } else if m == 0 {
        tr("{h} h").replace("{h}", &h.to_string())
    } else {
        tr("{h} h {m} min")
            .replace("{h}", &h.to_string())
            .replace("{m}", &format!("{m:02}"))
    }
}

// ---------------------------------------------------------------------------
// The windows
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
enum Mode {
    /// The parent's window, maybe on a child's page
    Parent(Option<String>),
    /// The "more time" window, in a child's session
    MoreTime,
}

#[derive(Clone, Debug, PartialEq)]
enum Page {
    Home,
    Child(String),
    /// The applications a child may use
    Apps(String),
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

    /// The applications the search finds (all of them without a search)
    fn found_apps(&self) -> Vec<&parental_apps::App> {
        let search = self.search.trim().to_lowercase();
        self.apps
            .iter()
            .flatten()
            .filter(|app| {
                search.is_empty()
                    || app.name.to_lowercase().contains(&search)
                    || app.comment.to_lowercase().contains(&search)
            })
            .collect()
    }

    /// The child account shown
    fn shown_user(&self) -> Option<&str> {
        match &self.page {
            Page::Child(user) | Page::Apps(user) | Page::Sites(user, _) => Some(user),
            _ => None,
        }
    }

    /// The applications ticked at first: those of the usual kinds, not the
    /// terminals, system tools and the like
    fn usual_apps(&self) -> BTreeSet<String> {
        self.apps
            .iter()
            .flatten()
            .filter(|app| app.ticked_first())
            .map(|app| app.id.clone())
            .collect()
    }

    /// The terminals among the applications a child may use
    fn allowed_terminals(&self, rules: &Rules) -> Vec<&parental_apps::App> {
        self.apps
            .iter()
            .flatten()
            .filter(|app| app.is_terminal() && rules.allowed_apps.contains(&app.id))
            .collect()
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
        if matches!(self.mode, Mode::Parent(_)) && self.page != Page::Home {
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
            Mode::Parent(Some(user)) => Page::Child(user.clone()),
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
        let title = match app.core.main_window_id() {
            Some(id) => app.set_window_title(tr("Parental controls").to_owned(), id),
            None => Task::none(),
        };
        let apps = match &app.page {
            Page::Child(_) => load_apps(),
            _ => Task::none(),
        };
        (app, Task::batch([title, load(), apps]))
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Accounts(accounts) => {
                self.accounts = accounts;
                self.accounts_read = true;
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
                if let Page::Apps(user) | Page::Sites(user, _) = &self.page {
                    self.page = Page::Child(user.clone());
                    return Task::none();
                }
                self.page = Page::Home;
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
                let rules = Rules::new_child(self.usual_apps());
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
                        return load();
                    }
                    Some(Err(failure)) => {
                        self.card =
                            Some(Card::new(tr("Add a child account"), failure, Retry::Create));
                    }
                    None => {}
                }
            }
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
                    Some(Ok(())) => std::process::exit(0),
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
            Message::Edit(field, typed) => self.editing = Some((field, typed)),
            Message::Commit => {
                let Some((field, typed)) = self.editing.take() else {
                    return Task::none();
                };
                let Some(mut rules) = self.shown_rules() else {
                    return Task::none();
                };
                match field.parse(&typed) {
                    Some(value) if value == field.get(&rules) => {}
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
            Message::AddSite => {
                let (Page::Sites(_, list), Some(mut rules)) = (&self.page, self.shown_rules())
                else {
                    return Task::none();
                };
                let Some(site) = parental_sites::site(&self.site) else {
                    self.site_invalid = !self.site.trim().is_empty();
                    return Task::none();
                };
                let sites = match list {
                    SiteList::Blocked => &mut rules.blocked_sites,
                    SiteList::Exceptions => &mut rules.exception_sites,
                    SiteList::Allowed => &mut rules.allowed_sites,
                };
                self.site.clear();
                if sites.len() >= parental_sites::MAX_SITES || !sites.insert(site) {
                    return Task::none();
                }
                return self.update(Message::Rules(rules));
            }
            Message::RemoveSite(site) => {
                let (Page::Sites(_, list), Some(mut rules)) = (&self.page, self.shown_rules())
                else {
                    return Task::none();
                };
                match list {
                    SiteList::Blocked => rules.blocked_sites.remove(&site),
                    SiteList::Exceptions => rules.exception_sites.remove(&site),
                    SiteList::Allowed => rules.allowed_sites.remove(&site),
                };
                return self.update(Message::Rules(rules));
            }
            Message::BlockSocial(on) => {
                let Some(mut rules) = self.shown_rules() else {
                    return Task::none();
                };
                rules.block_social = on;
                return self.update(Message::Rules(rules));
            }
            Message::History(message) => return self.history_update(message),
            Message::AllowRefused(site) => {
                let Some(mut rules) = self.shown_rules() else {
                    return Task::none();
                };
                self.refused.retain(|(refused, _)| *refused != site);
                if rules.allowed_sites.len() < parental_sites::MAX_SITES {
                    rules.allowed_sites.insert(site);
                }
                return self.update(Message::Rules(rules));
            }
            Message::AppsEnabled(on) => {
                let Some(mut rules) = self.shown_rules() else {
                    return Task::none();
                };
                rules.apps_enabled = on;
                // The first time: the usual applications ticked
                if on && rules.allowed_apps.is_empty() {
                    rules.allowed_apps = self.usual_apps();
                }
                return self.update(Message::Rules(rules));
            }
            Message::FamilyFolder(on) => {
                let Some(mut rules) = self.shown_rules() else {
                    return Task::none();
                };
                rules.family_folder = on;
                return self.update(Message::Rules(rules));
            }
            Message::Allow(id, on) => {
                let Some(mut rules) = self.shown_rules() else {
                    return Task::none();
                };
                if on {
                    rules.allowed_apps.insert(id);
                } else {
                    rules.allowed_apps.remove(&id);
                }
                return self.update(Message::Rules(rules));
            }
            Message::BlockTerminals => {
                let Some(mut rules) = self.shown_rules() else {
                    return Task::none();
                };
                let terminals: Vec<String> = self
                    .allowed_terminals(&rules)
                    .into_iter()
                    .map(|app| app.id.clone())
                    .collect();
                for id in terminals {
                    rules.allowed_apps.remove(&id);
                }
                return self.update(Message::Rules(rules));
            }
            Message::AllowAll(on) => {
                let Some(mut rules) = self.shown_rules() else {
                    return Task::none();
                };
                let before = rules.allowed_apps.clone();
                let ids: Vec<String> = self
                    .found_apps()
                    .into_iter()
                    .map(|app| app.id.clone())
                    .collect();
                for id in ids {
                    if on {
                        rules.allowed_apps.insert(id);
                    } else {
                        rules.allowed_apps.remove(&id);
                    }
                }
                let changed = before.symmetric_difference(&rules.allowed_apps).count();
                if changed == 0 {
                    return Task::none();
                }
                let text = match (on, changed) {
                    (true, 1) => tr("One application allowed").to_owned(),
                    (false, 1) => tr("One application blocked").to_owned(),
                    (true, n) => fill(tr("{} applications allowed"), &n.to_string()),
                    (false, n) => fill(tr("{} applications blocked"), &n.to_string()),
                };
                let toast = self
                    .toasts
                    .push(
                        widget::toaster::Toast::new(text)
                            .action(tr("Undo").to_owned(), move |id| {
                                Message::Undo(id, before.clone())
                            }),
                    )
                    .map(cosmic::Action::App);
                return Task::batch([toast, self.update(Message::Rules(rules))]);
            }
            Message::Undo(id, allowed) => {
                self.toasts.remove(id);
                let Some(mut rules) = self.shown_rules() else {
                    return Task::none();
                };
                rules.allowed_apps = allowed;
                return self.update(Message::Rules(rules));
            }
            Message::Remove(message) => return self.remove(message),
            Message::Close => std::process::exit(0),
            Message::CloseToast(id) => self.toasts.remove(id),
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let page = match (&self.mode, &self.page) {
            (Mode::MoreTime, _) => self.more_time(),
            (Mode::Parent(_), Page::Home) => self.home(),
            (Mode::Parent(_), Page::Child(user)) => self.child(user),
            (Mode::Parent(_), Page::Apps(user)) => self.apps_page(user),
            (Mode::Parent(_), Page::Sites(user, list)) => self.sites_page(user, *list),
            (Mode::Parent(_), Page::Add) => self.add(),
        };
        widget::toaster(&self.toasts, page)
    }

    /// A change that did not work, or a question before one: a dialog over
    /// the page (a card in the page would push its rows down), as in
    /// Sterenn OS Tools and the tour
    fn dialog(&self) -> Option<Element<'_, Message>> {
        self.card
            .as_ref()
            .map(|card| card.dialog(Message::Card))
            .or_else(|| self.remove_dialog())
    }

    /// Escape closes that dialog
    fn on_escape(&mut self) -> Task<Message> {
        self.card = None;
        self.removing = None;
        Task::none()
    }
}
