// Control Center: what the rows of the menu's pages say for the tools
// whose facts no page of their own reads (the backups, the disk space, the
// devices with a firmware update), and the search in the header bar. It
// only reads: nothing changes from here. The pages themselves are in
// tools_menu.rs, Protect your files in tools_backup.rs.
//
// What the rows say is kept in the cache folder: the next window shows it
// from its first frame while it reads what they say now (rpm-ostree,
// flatpak and fwupd take a moment), and a caption only changes when what
// it tells changed.

use crate::Tool;
use crate::common::{Back, Summary, dim_caption, fill, row_title, tool_icon};
use crate::failure::{self, Failed};
use crate::i18n::{tr, tr_n};
use crate::maintenance::{self, Disk};
use crate::updates_checked::Health;
use crate::updates_status::{Summary as System, shown_version};
use cosmic::app::Task;
use cosmic::iced::core::text::{Ellipsize, EllipsizeHeightLimit};
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, text};
use cosmic::{Apply, Element, cosmic_theme, theme};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use sterenn_apps::backup_status::{BACKUP_DAYS, Backup, Family, Problem, last_backup as backup};

// What the rows said last time, kept for the next window
#[path = "overview_kept.rs"]
mod kept;
pub use kept::{Kept, keep, kept, tile_shown};
// The search through every tool and setting
#[path = "overview_search.rs"]
mod search;
// Where things stand, at the top
#[path = "overview_status.rs"]
mod status;
#[cfg(test)]
pub(crate) use search::search_in;
pub use search::texts as search_texts;
pub(crate) use search::{Found, guide_page, keys_hint, plain_icon, search};
#[cfg(test)]
pub use status::BUTTONS as ALERT_BUTTONS;
pub use status::{Alert, TEXTS as STATUS_TEXTS, also, held_card, working_card};

pub const TEXTS: &[&str] = &[
    "Up to date",
    "Up to date, version {}",
    "Ready at the next restart.",
    "Updates are paused",
    "Automatic updates are off",
    "A version did not start",
    "No more security fixes",
    "The version could not be read.",
    "One device has an update.",
    "{} device has an update.",
    "{} devices have an update.",
    "Not set up yet.",
    "The backup’s settings could not be read.",
    "Last backup today.",
    "Last backup yesterday.",
    "Last backup {} day ago.",
    "Last backup {} days ago.",
    "Backing up…",
    "No copy yet.",
    "The backup drive is full.",
    "The backup copies are damaged.",
    "The backup drive is almost full.",
    "Files are missing from the last copy.",
    "The drive holds no copies of this backup.",
    "The last copies did not go through.",
    "{} free",
    "Almost full: {} free.",
    "Set up",
    "Open",
    "Version {}",
    "{} request from your children",
    "{} requests from your children",
    "Answer",
];

/// fwupd's list is asked for again when a menu's page is shown once the last
/// answer is older than this: fwupd takes a moment, and its list changes
/// on its own timer, not from one minute to the next
const FIRMWARE_STALE: Duration = Duration::from_secs(10 * 60);

/// What a menu's page reads each time it is shown, in a few milliseconds (the
/// system version comes from the Update tool, updates_page.rs, the devices
/// with a firmware update on their own, as fwupd takes a moment)
#[derive(Clone, Debug, Default)]
pub struct Facts {
    /// The Backups app's copy of this account (None: the app is not
    /// installed)
    backup: Option<Backup>,
    /// The family backup (None: not set up)
    family: Option<Family>,
    /// Set up once, its settings unreadable: to set up again
    lost: bool,
    disk: Option<Disk>,
    /// The children's requests waiting for a parent (Parental controls'
    /// files, which only parents read)
    requests: usize,
}

/// The same facts for the rows: the free space as they show it (it
/// changes by a few bytes all the time)
impl PartialEq for Facts {
    fn eq(&self, other: &Self) -> bool {
        let disk = |facts: &Facts| {
            facts
                .disk
                .as_ref()
                .map(|disk| (crate::units::size(disk.free), almost_full(disk)))
        };
        self.backup == other.backup
            && self.family == other.family
            && self.lost == other.lost
            && disk(self) == disk(other)
            && self.requests == other.requests
    }
}

/// The disk is almost full: its row warns
fn almost_full(disk: &Disk) -> bool {
    disk.total > 0 && disk.used as f32 / disk.total as f32 >= 0.9
}

#[derive(Clone, Debug)]
pub enum Message {
    Facts(Box<Facts>),
    /// Devices with a firmware update. None: fwupd did not answer
    Firmware(Option<usize>),
    Search(String),
    /// Enter in the search: opens what it found first
    Submit,
    /// Opens a tool (handled by the window, tools.rs)
    Go(Tool),
    /// Opens a kind of apps of Install apps, its list (apps::CATEGORIES,
    /// handled by the window)
    Apps(usize),
    /// Opens Rename's dialog, over Your computer (handled by the window)
    Rename,
    /// The family backup's set-up (handled by the window, which opens
    /// Protect your files on it)
    Backups,
    /// Up or down among the search's results (the arrows, tools.rs)
    Move(isize),
    /// A page of COSMIC Settings the search found: its title, its name
    Settings(&'static str, &'static str),
    /// The guide, its search open on these words
    Guide(String),
    /// "Later" on a tool's warning (tools_menu.rs)
    Later(Tool),
    /// The documentation
    Docs,
    /// A program a button starts did not start
    Failed(Box<Failed<Message>>),
}

pub struct Page {
    facts: Option<Facts>,
    /// Devices with a firmware update (None inside: fwupd did not answer).
    /// None: fwupd's answer is not there yet
    firmware: Option<Option<usize>>,
    /// When fwupd was last asked
    firmware_at: Instant,
    query: String,
    /// The search's result Enter opens
    selected: usize,
    /// The tools' warnings put aside with "Later" (overview_status.rs)
    later: std::collections::BTreeMap<String, u64>,
    /// The warning just put aside from The essentials' card: the card stays
    /// until the page changes, so that nothing moves under the pointer
    held: Option<Tool>,
    /// What did not work, until the window takes it for its dialog
    failed: Option<Failed<Message>>,
}

/// The devices with a firmware update, from fwupd's own list (no
/// download: fwupd refreshes it on its own timer). At most 10 seconds:
/// Update's row waits for the answer.
fn firmware() -> Option<usize> {
    let output = Command::new("timeout")
        .args([
            "10",
            "fwupdmgr",
            "get-updates",
            "--json",
            "--no-unreported-check",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    // 2: nothing to update (124: no answer in time)
    if output.status.code() == Some(2) {
        return Some(0);
    }
    if !output.status.success() {
        return None;
    }
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).ok()?;
    Some(
        value["Devices"]
            .as_array()?
            .iter()
            .filter(|device| {
                device["Releases"]
                    .as_array()
                    .is_some_and(|releases| !releases.is_empty())
            })
            .count(),
    )
}

fn read_facts() -> Facts {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |now| now.as_secs());
    let family = Family::read();
    let lost = family.is_none() && sterenn_apps::backup_status::Config::lost();
    Facts {
        backup: backup(),
        family,
        lost,
        disk: maintenance::disk(),
        requests: sterenn_apps::parental_rules::Now::read().map_or(0, |today| {
            sterenn_apps::parental_requests::all_waiting(now, &today.date).len()
        }) + sterenn_apps::parental_links::count_waiting(),
    }
}

impl Page {
    pub fn new() -> (Self, Task<Message>) {
        (
            Page {
                facts: None,
                firmware: None,
                firmware_at: Instant::now(),
                query: String::new(),
                selected: 0,
                later: status::read_later(),
                held: None,
                failed: None,
            },
            Task::batch([
                Task::perform(
                    async {
                        tokio::task::spawn_blocking(read_facts)
                            .await
                            .unwrap_or_default()
                    },
                    |facts| cosmic::Action::App(Message::Facts(Box::new(facts))),
                ),
                Task::perform(
                    async { tokio::task::spawn_blocking(firmware).await.ok().flatten() },
                    |devices| cosmic::Action::App(Message::Firmware(devices)),
                ),
            ]),
        )
    }

    /// The children's requests waiting for a parent
    pub fn requests(&self) -> usize {
        self.facts.as_ref().map_or(0, |facts| facts.requests)
    }

    /// A menu's page is shown (tools.rs): the facts are read again in the
    /// background, the page showing the last ones meanwhile. fwupd is asked
    /// again when its answer is old, or back from Update, whose firmware
    /// row opens the app that updates the devices.
    pub fn shown(&mut self, from_update: bool) -> Task<Message> {
        let Some(known) = self.facts.clone() else {
            // (still read since the window opened)
            return Task::none();
        };
        let facts = crate::common::read_if_changed(known, read_facts, |facts| {
            Message::Facts(Box::new(facts))
        });
        let Some(devices) = self.firmware else {
            return facts;
        };
        if from_update || self.firmware_at.elapsed() > FIRMWARE_STALE {
            self.firmware_at = Instant::now();
            Task::batch([
                facts,
                crate::common::read_if_changed(devices, firmware, Message::Firmware),
            ])
        } else {
            facts
        }
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Facts(facts) => self.facts = Some(*facts),
            Message::Firmware(devices) => self.firmware = Some(devices),
            Message::Search(query) => {
                self.query = query;
                self.selected = 0;
            }
            Message::Move(step) => self.step(step),
            Message::Submit => {
                if let Some(message) = self.chosen() {
                    return Task::done(cosmic::Action::App(message));
                }
            }
            Message::Settings(title, page) => {
                return failure::launch(
                    "cosmic-settings",
                    &[page],
                    crate::common::open_title(tr(title)),
                    Message::Settings(title, page),
                    Message::Failed,
                );
            }
            Message::Guide(query) => {
                return failure::launch(
                    sterenn_apps::GUIDE,
                    &[&search::guide_page(&query)],
                    fill(tr("Search “{}” in the guide"), &query),
                    Message::Guide(query.clone()),
                    Message::Failed,
                );
            }
            Message::Docs => {
                return failure::launch(
                    sterenn_apps::GUIDE,
                    &["docs/"],
                    tr("Open the guide"),
                    Message::Docs,
                    Message::Failed,
                );
            }
            Message::Failed(failed) => self.failed = Some(*failed),
            Message::Later(tool) => self.put_aside(tool),
            // (tools.rs opens the tool)
            Message::Go(_) | Message::Apps(_) | Message::Rename | Message::Backups => {}
        }
        Task::none()
    }

    /// What did not work, for the window's dialog (tools.rs)
    pub fn take_failed(&mut self) -> Option<Failed<Message>> {
        self.failed.take()
    }

    /// What Escape or the back button does on a menu's page: empties the
    /// search (tools_view.rs)
    pub fn back(&self) -> Back<Message> {
        if self.query.is_empty() {
            Back::Leave
        } else {
            Back::Page(Message::Search(String::new()))
        }
    }

    /// What Update's row says: the system (from the Update tool,
    /// updates_page.rs, None while it is read), and the devices with a
    /// firmware update
    pub fn update_summary(&self, system: Option<Result<System, String>>, details: bool) -> Summary {
        match self.devices_waiting(system.as_ref()) {
            Some(1) => return Summary::Warns(tr("One device has an update.").to_owned()),
            Some(devices) => {
                return Summary::Warns(fill(
                    tr_n(
                        "{} device has an update.",
                        "{} devices have an update.",
                        devices as u64,
                    ),
                    &devices.to_string(),
                ));
            }
            None => {}
        }
        match system {
            Some(Ok(System { paused: true, .. })) => {
                Summary::Warns(tr("Updates are paused").to_owned())
            }
            Some(Ok(System {
                staged: Some(_), ..
            })) => Summary::Says(tr("Ready at the next restart.").to_owned()),
            // A choice, not a problem: said as such
            Some(Ok(System {
                health: Health::Off(None),
                ..
            })) => Summary::Warns(tr("Automatic updates are off").to_owned()),
            // (the page's title for it, shorter)
            Some(Ok(System {
                health: Health::Ended(_) | Health::Off(Some(_)),
                ..
            })) => Summary::Warns(tr("No more security fixes").to_owned()),
            Some(Ok(system)) if system.health.warns() => {
                Summary::Warns(tr("Updates are not going through").to_owned())
            }
            Some(Ok(System {
                went_back_from: Some(_),
                ..
            })) => Summary::Warns(tr("A version did not start").to_owned()),
            // No check went through lately: the page's own words, not "Up
            // to date" (updates_health.rs)
            Some(Ok(System {
                health: Health::NotYet,
                ..
            })) => Summary::Says(tr("Not checked yet").to_owned()),
            Some(Ok(System {
                health: Health::NotRecently(checked),
                ..
            })) => Summary::Says(fill(
                tr_n(
                    "Not checked for {} day",
                    "Not checked for {} days",
                    checked.days_ago.unsigned_abs(),
                ),
                &checked.days_ago.to_string(),
            )),
            // (technical details shown: with the version's number)
            Some(Ok(system)) if details => Summary::Says(fill(
                tr("Up to date, version {}"),
                &shown_version(&system.version),
            )),
            Some(Ok(_)) => Summary::Says(tr("Up to date").to_owned()),
            Some(Err(_)) => Summary::Warns(tr("The version could not be read.").to_owned()),
            None => Summary::Unknown,
        }
    }

    /// The devices with a firmware update, when they are what Update's row
    /// warns about: the system itself has nothing more urgent to say. The
    /// row's button then opens their updates (tools_menu.rs).
    pub fn devices_waiting(&self, system: Option<&Result<System, String>>) -> Option<usize> {
        let system = system?.as_ref().ok()?;
        if system.paused
            || system.staged.is_some()
            || system.health.warns()
            || system.went_back_from.is_some()
        {
            return None;
        }
        self.firmware.flatten().filter(|devices| *devices > 0)
    }

    /// Whether the facts were read (Protect your files' and Free up space's
    /// rows)
    pub fn is_read(&self) -> bool {
        self.facts.is_some()
    }

    /// Whether fwupd answered (Update's row)
    pub fn firmware_read(&self) -> bool {
        self.firmware.is_some()
    }

    /// The devices with a firmware update, once fwupd answered
    pub fn firmware_devices(&self) -> Option<usize> {
        self.firmware.flatten()
    }

    /// What the rows of Protect your files and Free up space say
    pub fn summary(&self, tool: Tool) -> Summary {
        let Some(facts) = &self.facts else {
            return Summary::Unknown;
        };
        match tool {
            Tool::Backup => for_account(backup_summary(facts), crate::tools_account::child()),
            Tool::Space => match &facts.disk {
                Some(disk) if almost_full(disk) => Summary::Warns(fill(
                    tr("Almost full: {} free."),
                    &crate::units::size(disk.free),
                )),
                Some(disk) => Summary::Says(fill(tr("{} free"), &crate::units::size(disk.free))),
                None => Summary::Unknown,
            },
            _ => Summary::Unknown,
        }
    }

    /// The search, in the middle of the header bar (tools.rs): its
    /// results show in place of the page
    pub fn search_field(&self) -> Element<'_, Message> {
        widget::search_input(tr("What do you want to do?"), self.query.as_str())
            .id(search_id())
            .on_input(Message::Search)
            .on_submit(|_| Message::Submit)
            .on_clear(Message::Search(String::new()))
            .width(Length::Fixed(SEARCH_WIDTH))
            .into()
    }

    /// Protect your files' button on its row: Set up, while nothing backs
    /// up this account's files (None: the row opens the page, as a child's
    /// always does)
    pub fn backup_control(&self, suggested: bool) -> Option<Element<'_, Message>> {
        let facts = self.facts.as_ref()?;
        if facts.family.is_some()
            || matches!(facts.backup, Some(Backup::Last(_)))
            || crate::tools_account::child()
        {
            return None;
        }
        let button = if suggested {
            widget::button::suggested(tr("Set up"))
        } else {
            widget::button::standard(tr("Set up"))
        };
        Some(crate::common::admin_only(
            button.on_press(Message::Backups).into(),
        ))
    }
}

/// What a row says to this account: a child is told how the backup stands
/// without being asked for anything, since only a parent can settle it
fn for_account(summary: Summary, child: bool) -> Summary {
    match summary {
        Summary::Warns(text) if child => Summary::Says(text),
        summary => summary,
    }
}

/// What Protect your files' row says: the family backup once it is set up,
/// else the Backups app's copy of this account
fn backup_summary(facts: &Facts) -> Summary {
    let days = match (&facts.family, &facts.backup) {
        (Some(family), _) if family.state.copying => {
            return Summary::Working(tr("Backing up…").to_owned());
        }
        (Some(family), _) if family.damaged() => {
            return Summary::Warns(tr("The backup copies are damaged.").to_owned());
        }
        (Some(family), _) if family.state.problem == Some(Problem::Other) => {
            return Summary::Warns(tr("The drive holds no copies of this backup.").to_owned());
        }
        (Some(family), _) if family.state.problem == Some(Problem::Full) => {
            return Summary::Warns(tr("The backup drive is full.").to_owned());
        }
        (Some(family), _) if family.failing() => {
            return Summary::Warns(tr("The last copies did not go through.").to_owned());
        }
        (Some(family), _)
            if family.incomplete() && family.days().is_some_and(|days| days <= BACKUP_DAYS) =>
        {
            return Summary::Warns(tr("Files are missing from the last copy.").to_owned());
        }
        (Some(family), _)
            if family.almost_full() && family.days().is_some_and(|days| days <= BACKUP_DAYS) =>
        {
            return Summary::Warns(tr("The backup drive is almost full.").to_owned());
        }
        (Some(family), _) => match family.days() {
            Some(days) => days,
            None => return Summary::Warns(tr("No copy yet.").to_owned()),
        },
        (None, _) if facts.lost => {
            return Summary::Warns(tr("The backup’s settings could not be read.").to_owned());
        }
        (None, Some(Backup::Last(days))) => *days,
        (None, _) => return Summary::Warns(tr("Not set up yet.").to_owned()),
    };
    match days {
        0 => Summary::Says(tr("Last backup today.").to_owned()),
        1 => Summary::Says(tr("Last backup yesterday.").to_owned()),
        days => {
            let text = fill(
                tr_n("Last backup {} day ago.", "Last backup {} days ago.", days),
                &days.to_string(),
            );
            if days > BACKUP_DAYS {
                Summary::Warns(text)
            } else {
                Summary::Says(text)
            }
        }
    }
}

/// The search's width in the header bar: room for the account and the
/// window's buttons on either side, at the window's default size
const SEARCH_WIDTH: f32 = 340.0;

/// The search, focused by Ctrl + F (tools.rs)
pub fn search_id() -> widget::Id {
    widget::Id::new("toolbox-search")
}

/// In the warning color
pub(crate) fn warning<'a, M: 'a>(element: Element<'a, M>) -> Element<'a, M> {
    element
        .apply(widget::container)
        .class(theme::Container::custom(|theme| {
            let color = theme.cosmic().warning_color();
            cosmic::iced::widget::container::Style {
                icon_color: Some(color.into()),
                text_color: Some(color.into()),
                ..Default::default()
            }
        }))
        .into()
}

/// What a tool's row says, as a label: without the final period of the
/// sentences some captions share with the pages. Also what a screen
/// reader says after the tool's name.
pub(crate) fn said(tool: Tool, summary: &Summary) -> String {
    let (_, _, usual) = tool.texts();
    match summary {
        Summary::Warns(caption) | Summary::Says(caption) | Summary::Working(caption) => {
            caption.as_str()
        }
        Summary::Unknown | Summary::Hidden => tr(usual),
        Summary::Pending => "",
    }
    .trim_end_matches('.')
    .to_owned()
}

/// A tool's round symbol, with the mark of a warning on its corner: not
/// the color alone
pub(crate) fn symbol_of<'a, M: Clone + 'static>(
    tool: Tool,
    size: u16,
    warns: bool,
) -> Element<'a, M> {
    let icon = tool_icon(tool.icon(), size);
    if warns {
        crate::style::warned(icon)
    } else {
        icon
    }
}

/// Row titles and captions stay on one line, cut with an ellipsis when
/// too long (tools_menu.rs checks that they fit)
pub(crate) const ONE_LINE: Ellipsize = Ellipsize::End(EllipsizeHeightLimit::Lines(1));

/// A change under way, in place of a row's chevron (as big as the
/// chevron)
pub(crate) fn spinner<'a, M: Clone + 'a>() -> Element<'a, M> {
    widget::progress_bar::indeterminate_circular()
        .size(16.0)
        .into()
}

#[cfg(test)]
#[path = "overview_tests.rs"]
mod tests;
