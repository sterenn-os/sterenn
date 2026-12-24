// Parental controls: the family check-up. What Sterenn OS can check on this
// computer for the family: two administrators, a password on each adult's
// account, the service that applies the limits running, the boot menu
// locked, no terminal a child can open, the web filters running, the
// family's backup, the links to other computers, wrong parental codes. Then
// what it cannot check (the BIOS). The points to check come first, each
// with its button. The home page shows them at its top, as Tools shows its
// alerts.

use super::*;
use crate::i18n::tr_n;
use crate::style::STATUS_HEIGHT;
use cosmic::iced::core::text::{Ellipsize, EllipsizeHeightLimit};
use sterenn_apps::backup_status::{BACKUP_DAYS, Backup, Family, Problem, last_backup};

/// Control Center, opened on Protect your files
const BACKUP_PAGE: [&str; 2] = ["--tool", "backup"];
const TOOLS: &str = "/usr/libexec/sterenn-tools";
use sterenn_apps::parental_code;

const ONE_LINE: Ellipsize = Ellipsize::End(EllipsizeHeightLimit::Lines(1));

#[derive(Clone, Debug)]
pub(super) enum CheckupMessage {
    Open,
    Facts(Box<Facts>),
    /// "Block": the terminals a child may open
    BlockTerminals(String),
    OpenBackup,
    OpenGuide,
}

/// What is read in the background, as an account that is not root can
#[derive(Clone, Debug, Default)]
pub(super) struct Facts {
    /// The adults' accounts without a password (AccountsService)
    no_password: BTreeSet<String>,
    /// The children whose web filter does not run
    filter_down: BTreeSet<String>,
    /// The service that counts the screen time and applies the rules is
    /// stopped
    service_down: bool,
    /// The boot menu could not be locked (parental_boot.rs)
    menu_open: bool,
    /// The parent's own backup (None: Déjà Dup is not installed)
    backup: Option<Backup>,
    /// The family backup, once set up in Control Center
    family: Option<Family>,
    /// Wrong parental codes today, when a parent should know: how many,
    /// when the last one was typed ("17:48"), in whose session
    wrong_codes: Option<(usize, String, String)>,
}

/// Reads the facts: `adults` for their password, `filtered` (the children
/// with a web filter) for their filter
pub(super) fn read_facts(adults: Vec<String>, filtered: Vec<String>) -> Task<Message> {
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || {
                // What the service said at its last tick: nothing yet just
                // after it started
                let said = std::fs::read_to_string(parental_rules::ALIVE_PATH)
                    .ok()
                    .zip(Now::read())
                    .and_then(|(text, now)| parental_rules::alive(&text, now.unix))
                    .unwrap_or_default();
                Facts {
                    no_password: adults
                        .into_iter()
                        .filter(|user| password_mode(user) == Some(NO_PASSWORD))
                        .collect(),
                    filter_down: filtered
                        .into_iter()
                        .filter(|user| !said.filter_working || !filter_runs(user))
                        .collect(),
                    service_down: said.stuck
                        || output(
                            "systemctl",
                            &["is-active", "sterenn-parental-controls.service"],
                        )
                        .is_none(),
                    menu_open: !said.menu_locked,
                    backup: last_backup(),
                    family: Family::read(),
                    wrong_codes: wrong_codes(),
                }
            })
            .await
            .unwrap_or_default()
        },
        |facts| cosmic::Action::App(Message::Checkup(CheckupMessage::Facts(Box::new(facts)))),
    )
}

/// AccountsService's PasswordMode of an account without a password
const NO_PASSWORD: i32 = 2;

fn output(program: &str, args: &[&str]) -> Option<String> {
    let output = std::process::Command::new(program)
        .args(args)
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn password_mode(user: &str) -> Option<i32> {
    // o "/org/freedesktop/Accounts/User1000"
    let path = output(
        "busctl",
        &[
            "--system",
            "call",
            "org.freedesktop.Accounts",
            "/org/freedesktop/Accounts",
            "org.freedesktop.Accounts",
            "FindUserByName",
            "s",
            user,
        ],
    )?;
    let path = path.split('"').nth(1)?.to_owned();
    // i 0
    let mode = output(
        "busctl",
        &[
            "--system",
            "get-property",
            "org.freedesktop.Accounts",
            &path,
            "org.freedesktop.Accounts.User",
            "PasswordMode",
        ],
    )?;
    mode.strip_prefix("i ")?.parse().ok()
}

fn filter_runs(user: &str) -> bool {
    let Some(uid) = output("id", &["-u", user]) else {
        return false;
    };
    output(
        "systemctl",
        &["is-active", &format!("sterenn-family-dns@{uid}.service")],
    )
    .is_some()
}

/// The wrong codes typed today, from TOLD on (one wait at least), while a
/// code is chosen
fn wrong_codes() -> Option<(usize, String, String)> {
    if !parental_code::has_code() {
        return None;
    }
    let now = Now::read()?;
    let day_start = now.unix - i64::from(now.minute) * 60;
    let attempts = parental_code::load();
    let (count, last) = parental_code::wrong_since(&attempts, day_start)?;
    if count < parental_code::TOLD {
        return None;
    }
    let minute = i64::from(now.minute) + (last.at - now.unix).div_euclid(60);
    let time = parental_rules::clock(minute.rem_euclid(24 * 60) as u32);
    Some((count, time, last.user.clone()))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Level {
    /// A point to check
    Warn,
    Fine,
    /// Not checked, or the parent's own files: for the parent to see to,
    /// not counted on the home page
    Info,
}

/// A row of the check-up
struct Point {
    level: Level,
    title: String,
    caption: String,
    action: Option<(&'static str, Message)>,
}

impl Point {
    fn new(level: Level, title: impl Into<String>, caption: impl Into<String>) -> Point {
        Point {
            level,
            title: title.into(),
            caption: caption.into(),
            action: None,
        }
    }

    fn action(mut self, label: &'static str, message: Message) -> Point {
        self.action = Some((label, message));
        self
    }
}

/// The family backup: its last copy, or what it needs (Control Center's
/// Protect your files says more)
fn family_point(family: &Family) -> Point {
    let open = Message::Checkup(CheckupMessage::OpenBackup);
    let days = family.days();
    let caption = match days {
        _ if family.state.copying => {
            return Point::new(
                Level::Fine,
                tr("Backup"),
                tr("A copy of the family’s files is under way."),
            );
        }
        _ if family.damaged() => tr("The backup copies are damaged.").to_owned(),
        _ if family.state.problem == Some(Problem::Other) => {
            tr("The drive holds no copies of this backup.").to_owned()
        }
        _ if family.state.problem == Some(Problem::Full) => {
            tr("The backup drive is full.").to_owned()
        }
        _ if family.failing() => tr("The last copies did not go through.").to_owned(),
        Some(days) if days <= BACKUP_DAYS && family.almost_full() => {
            tr("The backup drive is almost full.").to_owned()
        }
        None => tr("No copy of the family’s files yet.").to_owned(),
        Some(0) => tr("Last copy of the family’s files: today.").to_owned(),
        Some(1) => tr("Last copy of the family’s files: yesterday.").to_owned(),
        Some(days) => fill(
            tr_n(
                "Last copy of the family’s files: {} day ago.",
                "Last copy of the family’s files: {} days ago.",
                days,
            ),
            &days.to_string(),
        ),
    };
    let fine = days.is_some_and(|days| days <= BACKUP_DAYS)
        && !family.damaged()
        && !matches!(family.state.problem, Some(Problem::Full | Problem::Other))
        && !family.failing()
        && !family.almost_full();
    if fine {
        Point::new(Level::Fine, tr("Backup"), caption)
    } else {
        Point::new(Level::Info, tr("Backup"), caption).action("Open", open)
    }
}

/// "Léa", "Léa and Tom", "Léa, Tom and Zoé"
pub(super) fn names(names: &[String]) -> String {
    match names.split_last() {
        None => String::new(),
        Some((last, [])) => last.clone(),
        Some((last, first)) => tr("{first} and {last}")
            .replace("{first}", &first.join(", "))
            .replace("{last}", last),
    }
}

/// The guide's page on what parental controls cannot stop, in the
/// session's language
fn guide_url() -> String {
    format!(
        "https://sterenn-os.org/{}docs/parental/#limits",
        i18n::site_folder()
    )
}

impl App {
    pub(super) fn checkup_update(&mut self, message: CheckupMessage) -> Task<Message> {
        match message {
            CheckupMessage::Open => {
                self.page = Page::Checkup;
                let apps = if self.apps.is_none() {
                    load_apps()
                } else {
                    Task::none()
                };
                return Task::batch([self.read_checkup(), apps]);
            }
            CheckupMessage::Facts(facts) => self.facts = Some(*facts),
            CheckupMessage::BlockTerminals(user) => {
                let Some(mut rules) = self.account(&user).and_then(|a| a.rules.clone()) else {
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
                if let Some(account) = self.accounts.iter_mut().find(|a| a.user == user) {
                    account.rules = Some(rules.clone());
                }
                self.saving = true;
                return save(user, rules);
            }
            CheckupMessage::OpenBackup => process::spawn(TOOLS, &BACKUP_PAGE),
            CheckupMessage::OpenGuide => process::spawn("xdg-open", &[&guide_url()]),
        }
        Task::none()
    }

    /// Reads the facts again: the adults' passwords, the web filters
    pub(super) fn read_checkup(&self) -> Task<Message> {
        let adults = self
            .accounts
            .iter()
            .filter(|a| a.admin || a.rules.is_none())
            .map(|a| a.user.clone())
            .collect();
        let filtered = self
            .accounts
            .iter()
            .filter(|a| !a.admin && a.rules.as_ref().is_some_and(Rules::filters_web))
            .map(|a| a.user.clone())
            .collect();
        read_facts(adults, filtered)
    }

    /// The rows, the points to check first. None before the facts and the
    /// applications are read (the count would change under the parent's eyes)
    fn points(&self) -> Vec<Point> {
        let (Some(facts), Some(_)) = (&self.facts, &self.apps) else {
            return Vec::new();
        };
        let mut points = Vec::new();
        let admins: Vec<&Account> = self.accounts.iter().filter(|a| a.admin).collect();
        match admins.as_slice() {
            [] => {}
            [only] => points.push(
                Point::new(
                    Level::Warn,
                    tr("Only one administrator"),
                    fill(
                        tr("If {} forgets their password, no one can change it."),
                        &only.name,
                    ),
                )
                .action("Add…", Message::AddAdult),
            ),
            _ => points.push(Point::new(
                Level::Fine,
                tr("Several administrators"),
                tr("If one forgets their password, another can change it."),
            )),
        }
        let no_password: Vec<String> = self
            .accounts
            .iter()
            .filter(|a| facts.no_password.contains(&a.user))
            .map(|a| a.name.clone())
            .collect();
        points.push(match no_password.as_slice() {
            [] => Point::new(
                Level::Fine,
                tr("Passwords"),
                tr("Every adult has one: a child cannot open an adult’s account."),
            ),
            [one] => Point::new(
                Level::Warn,
                fill(tr("{} has no password"), one),
                tr("A child can open this account from the login screen."),
            )
            .action("Set one…", Message::AddAdult),
            many => Point::new(
                Level::Warn,
                fill(tr("{} have no password"), &names(many)),
                tr("A child can open these accounts from the login screen."),
            )
            .action("Set one…", Message::AddAdult),
        });
        let children: Vec<(&Account, &Rules)> = self
            .accounts
            .iter()
            .filter(|a| !a.admin)
            .filter_map(|a| Some((a, a.rules.as_ref()?)))
            .collect();
        if children.is_empty() {
            return finish(points, facts, self);
        }
        points.push(if facts.service_down {
            Point::new(
                Level::Warn,
                tr("The limits are not applied"),
                tr("Restart the computer. If it lasts, report the problem."),
            )
        } else {
            Point::new(
                Level::Fine,
                tr("Limits"),
                tr("Screen time is counted and the rules applied."),
            )
        });
        if facts.menu_open {
            points.push(
                Point::new(
                    Level::Warn,
                    tr("The boot menu is not locked"),
                    tr("Someone could change it to get around the rules."),
                )
                .action(
                    "Open the guide",
                    Message::Checkup(CheckupMessage::OpenGuide),
                ),
            );
        }
        // A terminal gets around the applications' rules: for the children
        // who have some
        let validated: Vec<&(&Account, &Rules)> = children
            .iter()
            .filter(|(_, rules)| rules.apps_enabled)
            .collect();
        let mut any = false;
        for (account, rules) in &validated {
            if !self.allowed_terminals(rules).is_empty() {
                any = true;
                points.push(
                    Point::new(
                        Level::Warn,
                        fill(tr("{} can open a terminal"), &account.name),
                        tr("Commands typed there get around the rules."),
                    )
                    .action(
                        "Block it",
                        Message::Checkup(CheckupMessage::BlockTerminals(account.user.clone())),
                    ),
                );
            }
        }
        if !validated.is_empty() && !any {
            points.push(Point::new(
                Level::Fine,
                tr("Terminals"),
                tr("None among the apps you allowed."),
            ));
        }
        let filtered: Vec<&Account> = children
            .iter()
            .filter(|(_, rules)| rules.filters_web())
            .map(|(account, _)| *account)
            .collect();
        let down: Vec<String> = filtered
            .iter()
            .filter(|a| facts.filter_down.contains(&a.user))
            .map(|a| a.name.clone())
            .collect();
        let on: Vec<String> = filtered.iter().map(|a| a.name.clone()).collect();
        points.push(if filtered.is_empty() {
            Point::new(Level::Info, tr("Web filter"), tr("Off for every child."))
        } else if down.is_empty() {
            Point::new(
                Level::Fine,
                tr("Web filter"),
                fill(tr("On for {}."), &names(&on)),
            )
        } else {
            Point::new(
                Level::Warn,
                fill(tr("The web filter does not run for {}"), &names(&down)),
                tr("Restart the computer. If it lasts, report the problem."),
            )
        });
        finish(points, facts, self)
    }

    /// While a request takes the top of the home page: its points to
    /// check, at the end of the header (None: nothing to check)
    pub(super) fn checkup_button(&self) -> Option<Element<'_, Message>> {
        let count = self
            .points()
            .iter()
            .filter(|point| point.level == Level::Warn)
            .count();
        if count == 0 {
            return None;
        }
        let said = fill(
            tr_n("{} point to check", "{} points to check", count as u64),
            &count.to_string(),
        );
        Some(
            widget::button::custom(
                widget::row::with_capacity(2)
                    .spacing(theme::spacing().space_xxs)
                    .align_y(Alignment::Center)
                    .push(status_icon(Level::Warn, 16))
                    .push(text::body(said)),
            )
            .class(theme::Button::Standard)
            .padding([0, theme::spacing().space_s])
            .height(32)
            .on_press(Message::Checkup(CheckupMessage::Open))
            .into(),
        )
    }

    /// The top of the home page, as Tools' status: the points to check in
    /// a card, else a line that all is in order (nothing before the facts
    /// are read). Always as high: the rows under it do not move.
    pub(super) fn checkup_status(&self) -> Element<'_, Message> {
        let cosmic_theme::Spacing {
            space_xs, space_s, ..
        } = theme::spacing();
        let points = self.points();
        let warned: Vec<&Point> = points.iter().filter(|p| p.level == Level::Warn).collect();
        let open = Message::Checkup(CheckupMessage::Open);
        let content: Element<'_, Message> = if points.is_empty() {
            widget::space::horizontal().width(Length::Shrink).into()
        } else if warned.is_empty() {
            widget::row::with_capacity(3)
                .spacing(space_xs)
                .align_y(Alignment::Center)
                .push(status_icon(Level::Fine, 20))
                .push(text::body(tr("Everything is in order")))
                .push(widget::button::standard(tr("See the check-up")).on_press(open))
                .into()
        } else {
            let count = warned.len();
            let said = fill(
                tr_n("{} point to check", "{} points to check", count as u64),
                &count.to_string(),
            );
            let titles: Vec<&str> = warned.iter().map(|point| point.title.as_str()).collect();
            style::status_card(
                widget::row::with_capacity(3)
                    .spacing(space_s)
                    .align_y(Alignment::Center)
                    .push(status_icon(Level::Warn, 24))
                    .push(
                        widget::column::with_capacity(2)
                            .push(style::row_title(said))
                            .push(style::dim_caption(titles.join(" · ")).ellipsize(ONE_LINE))
                            .width(Length::Fill),
                    )
                    .push(widget::button::standard(tr("See the check-up")).on_press(open)),
                true,
                f32::INFINITY,
            )
        };
        content
            .apply(widget::container)
            .center_x(Length::Fill)
            .center_y(Length::Fixed(STATUS_HEIGHT))
            .into()
    }

    /// The page: one card of one-line rows
    pub(super) fn checkup(&self) -> Element<'_, Message> {
        let space_s = theme::spacing().space_s;
        let mut section = settings::section();
        for point in self.points() {
            let mut row = vec![
                status_icon(point.level, 20),
                two_lines(point.title, point.caption),
            ];
            if let Some((label, message)) = point.action {
                let ready = !self.saving && !self.busy;
                // The guide opens in the browser: the mark of an outside link
                let button = if matches!(message, Message::Checkup(CheckupMessage::OpenGuide)) {
                    style::web_button(tr(label))
                } else {
                    widget::button::standard(tr(label))
                };
                row.push(button.on_press_maybe(ready.then_some(message)).into());
            }
            section = section.add(settings::item_row(row).spacing(space_s));
        }
        self.frame(
            app_icon(),
            tr("Family check-up").to_owned(),
            Some(tr("What Sterenn OS could check on this computer.").to_owned()),
            section.into(),
        )
    }
}

/// The points every family gets: the backup (the family's files, not its
/// safety: not counted on the home page), wrong parental codes, the
/// computer's start. The points to check first
fn finish(mut points: Vec<Point>, facts: &Facts, app: &App) -> Vec<Point> {
    let open = Message::Checkup(CheckupMessage::OpenBackup);
    match (&facts.family, &facts.backup) {
        (Some(family), _) => points.push(family_point(family)),
        // The parent's own copy, made with the Backups app
        (None, Some(Backup::Last(days))) => {
            let caption = match days {
                0 => tr("Last copy of your files: today.").to_owned(),
                1 => tr("Last copy of your files: yesterday.").to_owned(),
                days => fill(
                    tr_n(
                        "Last copy of your files: {} day ago.",
                        "Last copy of your files: {} days ago.",
                        *days,
                    ),
                    &days.to_string(),
                ),
            };
            points.push(if *days > BACKUP_DAYS {
                Point::new(Level::Info, tr("Backup"), caption).action("Open", open)
            } else {
                Point::new(Level::Fine, tr("Backup"), caption)
            });
        }
        (None, _) => points.push(
            Point::new(
                Level::Info,
                tr("No backup of the family’s files"),
                tr("A copy on a USB drive keeps them safe."),
            )
            .action("Set up", open),
        ),
    }
    if let Some(today) = app
        .now
        .as_ref()
        .and_then(|now| parental_rules::day_number(&now.date))
    {
        let children = app
            .accounts
            .iter()
            .filter(|account| !account.admin && account.rules.is_some())
            .map(|account| (account.name.as_str(), &account.usage));
        if let Some((last, used)) = clock_ahead(children, today) {
            points.push(
                Point::new(
                    Level::Warn,
                    tr("Date moved forward"),
                    tr("{when}, the computer’s clock was found set to a later date. Time used under that date: {list}.")
                        .replace("{when}", &parental_history::day_label(last, today))
                        .replace("{list}", &names(&used)),
                )
                .action(
                    "Open the guide",
                    Message::Checkup(CheckupMessage::OpenGuide),
                ),
            );
        }
    }
    for computer in &app.linked.computers {
        let title = fill(tr("Linked computer: {}"), &computer.name);
        let unlink = Message::Link(parental_link::LinkMessage::Unlink(computer.id.clone()));
        let manage = Message::Link(parental_link::LinkMessage::Open);
        if let Some(said) = computer.trouble() {
            let point = Point::new(Level::Warn, title, said);
            points.push(if computer.refused {
                point.action("Unlink…", unlink)
            } else {
                point.action("Manage…", manage)
            });
        } else if app.now.as_ref().is_some_and(|now| computer.silent(now)) {
            let said = format!("{}.", tr("Not seen for more than a week"));
            points.push(Point::new(Level::Info, title, said).action("Manage…", manage));
        }
    }
    if let Some((count, time, user)) = &facts.wrong_codes {
        let name = app
            .account(user)
            .map_or(user.clone(), |account| account.name.clone());
        points.push(
            Point::new(
                Level::Warn,
                tr("Wrong parental codes"),
                tr("{count} today, the last at {time}, in {name}’s session.")
                    .replace("{count}", &count.to_string())
                    .replace("{time}", time)
                    .replace("{name}", &name),
            )
            .action("Change…", Message::Code(CodeMessage::Open)),
        );
    }
    points.push(
        Point::new(
            Level::Info,
            tr("Computer start"),
            tr("Set a BIOS password and block starting from USB."),
        )
        .action(
            "Open the guide",
            Message::Checkup(CheckupMessage::OpenGuide),
        ),
    );
    // Stable: the points to check first, then in their order
    points.sort_by_key(|point| point.level);
    points
}

/// A point's mark: the warning sign in the warning color, the green tick
/// of "all right" (style::done_icon), or information dimmed
pub(super) fn status_icon<'a>(level: Level, size: u16) -> Element<'a, Message> {
    let name = match level {
        Level::Warn => "dialog-warning-symbolic",
        Level::Fine => return style::done_icon(size),
        Level::Info => "dialog-information-symbolic",
    };
    style::symbol(name, size)
        .apply(widget::container)
        .class(theme::Container::custom(move |theme| {
            let cosmic = theme.cosmic();
            let color = match level {
                Level::Warn => cosmic.warning_color(),
                // (information, all right has the tick above)
                _ => {
                    let mut color = cosmic.on_bg_color();
                    color.alpha = 0.6;
                    color
                }
            };
            cosmic::iced::widget::container::Style {
                icon_color: Some(color.into()),
                ..Default::default()
            }
        }))
        .into()
}

/// Every text of the check-up, for the translation check
pub(super) const TEXTS: &[&str] = &[
    "Family check-up",
    "What Sterenn OS could check on this computer.",
    "Everything is in order",
    "{} point to check",
    "{} points to check",
    "See the check-up",
    "The limits are not applied",
    "Limits",
    "Screen time is counted and the rules applied.",
    "The boot menu is not locked",
    "Someone could change it to get around the rules.",
    "Only one administrator",
    "If {} forgets their password, no one can change it.",
    "Add…",
    "Several administrators",
    "If one forgets their password, another can change it.",
    "Passwords",
    "Every adult has one: a child cannot open an adult’s account.",
    "{} has no password",
    "{} have no password",
    "A child can open this account from the login screen.",
    "A child can open these accounts from the login screen.",
    "Set one…",
    "{} can open a terminal",
    "Commands typed there get around the rules.",
    "Block it",
    "Terminals",
    "None among the apps you allowed.",
    "Web filter",
    "Off for every child.",
    "On for {}.",
    "The web filter does not run for {}",
    "Restart the computer. If it lasts, report the problem.",
    "No backup of the family’s files",
    "A copy on a USB drive keeps them safe.",
    "Set up",
    "Open",
    "Backup",
    "A copy of the family’s files is under way.",
    "The backup drive is full.",
    "The backup copies are damaged.",
    "The backup drive is almost full.",
    "The drive holds no copies of this backup.",
    "The last copies did not go through.",
    "No copy of the family’s files yet.",
    "Last copy of the family’s files: today.",
    "Last copy of the family’s files: yesterday.",
    "Last copy of the family’s files: {} day ago.",
    "Last copy of the family’s files: {} days ago.",
    "Last copy of your files: today.",
    "Last copy of your files: yesterday.",
    "Last copy of your files: {} day ago.",
    "Last copy of your files: {} days ago.",
    "Wrong parental codes",
    "{count} today, the last at {time}, in {name}’s session.",
    "Date moved forward",
    "{when}, the computer’s clock was found set to a later date. Time used under that date: {list}.",
    "Computer start",
    "Set a BIOS password and block starting from USB.",
    "Open the guide",
    "{first} and {last}",
];

/// The clock found set to a later date in the last week (Usage::roll): the
/// last day it was found, and each child with the time used under it, from
/// 15 minutes on (a clock a few minutes ahead at start, as with a second
/// system, is not worth a word)
fn clock_ahead<'a>(
    children: impl Iterator<Item = (&'a str, &'a Usage)>,
    today: i64,
) -> Option<(i64, Vec<String>)> {
    let ahead: Vec<(i64, String)> = children
        .filter_map(|(name, usage)| {
            let ahead = usage.ahead.as_ref()?;
            let found = parental_rules::day_number(&ahead.found)?;
            (ahead.seconds >= 15 * 60 && (today - 6..=today).contains(&found))
                .then(|| (found, format!("{name} {}", duration(ahead.seconds))))
        })
        .collect();
    let last = ahead.iter().map(|(found, _)| *found).max()?;
    Some((last, ahead.into_iter().map(|(_, used)| used).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sterenn_core::parental_usage::Ahead;

    #[test]
    fn the_clock_found_ahead() {
        let today = parental_rules::day_number("2026-12-06").unwrap();
        let usage = |found: &str, seconds| Usage {
            ahead: Some(Ahead {
                found: found.into(),
                seconds,
            }),
            ..Usage::default()
        };
        let (lea, tom, zoe, max) = (
            usage("2026-12-05", 7800),
            usage("2026-12-04", 900),
            usage("2026-12-06", 899),
            Usage::default(),
        );
        let children = [("Léa", &lea), ("Tom", &tom), ("Zoé", &zoe), ("Max", &max)];
        assert_eq!(
            clock_ahead(children.into_iter(), today),
            Some((
                today - 1,
                vec!["Léa 2 h 10 min".into(), "Tom 15 min".into()]
            ))
        );
        // Found more than a week ago: nothing to say
        let old = usage("2026-11-29", 7800);
        assert_eq!(clock_ahead([("Léa", &old)].into_iter(), today), None);
    }

    /// The backup's point asks to open it when its drive holds no copies
    /// of it, or when copies fail with the drive plugged in
    #[test]
    fn the_backup_point_asks_when_copies_fail() {
        use sterenn_apps::backup_status::{Config, State};
        let family = |problem, plugged| Family {
            config: Config {
                disk: "1b2c-3d4e".to_owned(),
                name: "SanDisk".to_owned(),
                capacity: 64_000_000_000,
                left_out: Vec::new(),
                family: true,
                protected: true,
                computer: "marie-pc_3f9a1c".to_owned(),
            },
            state: State {
                problem,
                ..State::default()
            },
            plugged,
            last: Some((3, "18:02".to_owned())),
        };
        assert_eq!(family_point(&family(None, true)).level, Level::Fine);
        // (unplugged: the copy is made again once it is back)
        assert_eq!(
            family_point(&family(Some(Problem::Failed), false)).level,
            Level::Fine
        );
        for (problem, plugged) in [(Problem::Failed, true), (Problem::Other, false)] {
            let point = family_point(&family(Some(problem), plugged));
            assert_eq!(point.level, Level::Info);
            assert!(point.action.is_some());
        }
    }

    #[test]
    fn names_are_listed() {
        assert_eq!(names(&["Léa".into()]), "Léa");
        assert_eq!(
            names(&["Léa".into(), "Tom".into(), "Zoé".into()]),
            "Léa, Tom and Zoé"
        );
    }

    #[test]
    fn the_guide_is_in_the_session_language() {
        assert!(guide_url().ends_with("docs/parental/#limits"));
    }
}
