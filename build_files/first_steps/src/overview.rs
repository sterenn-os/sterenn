// Control Center: what the rows of the menu's pages say for the tools
// whose facts no page of their own reads (the backups, the disk space, the
// devices with a firmware update), the search in the header bar, and the
// "Protect your files" tool. It only reads: nothing changes from here. The
// pages themselves are in tools_menu.rs.
//
// What the rows say is kept in the cache folder: the next window shows it
// from its first frame while it reads what they say now (rpm-ostree,
// flatpak and fwupd take a moment), and a caption only changes when what
// it tells changed.

use crate::Tool;
use crate::common::{
    Back, Standing, Summary, dim_caption, fill, row_title, standing_icon, tool_icon, two_lines,
};
use crate::failure::{self, Failed};
use crate::i18n::tr;
use crate::maintenance::{self, Disk};
use crate::updates_checked::Health;
use crate::updates_status::{Summary as System, shown_version};
use cosmic::app::Task;
use cosmic::iced::core::text::{Ellipsize, EllipsizeHeightLimit};
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, settings, text};
use cosmic::{Apply, Element, cosmic_theme, theme};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use sterenn_apps::backup_status::{BACKUP_DAYS, Backup, DEJA_DUP, last_backup as backup};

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
pub use search::texts as search_texts;
pub(crate) use search::{fold, plain_icon};
#[cfg(test)]
pub use status::BUTTONS as ALERT_BUTTONS;
pub use status::{Alert, TEXTS as STATUS_TEXTS, working_card};

pub const TEXTS: &[&str] = &[
    "Up to date",
    "Up to date, version {}",
    "Ready at the next restart.",
    "Updates are paused",
    "The version could not be read.",
    "One device has an update.",
    "{} devices have an update.",
    "Not set up yet.",
    "Last backup today.",
    "Last backup yesterday.",
    "Last backup {} days ago.",
    "{} free",
    "Almost full: {} free.",
    "Backups",
    "Your files are protected",
    "Your documents and photos are only on this computer.",
    "Set up",
    "Open",
    "Version {}",
    "1 request from your children",
    "{} requests from your children",
    "Answer",
];

/// fwupd's list is asked for again when a menu's page is shown once the last
/// answer is older than this: fwupd takes a moment, and its list changes
/// on its own timer, not from one minute to the next
const FIRMWARE_STALE: Duration = Duration::from_secs(10 * 60);

/// What a menu's page reads each time it is shown, in a few milliseconds (the
/// system version comes from the Update tool, updates_page.rs; the devices
/// with a firmware update on their own, as fwupd takes a moment)
#[derive(Clone, Debug, Default)]
pub struct Facts {
    /// None: Déjà Dup is not installed
    backup: Option<Backup>,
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
        self.backup == other.backup && disk(self) == disk(other) && self.requests == other.requests
    }
}

/// The disk is almost full: its row warns
fn almost_full(disk: &Disk) -> bool {
    disk.total > 0 && disk.used as f32 / disk.total as f32 >= 0.9
}

#[derive(Clone, Debug)]
pub enum Message {
    Facts(Box<Facts>),
    /// Devices with a firmware update; None: fwupd did not answer
    Firmware(Option<usize>),
    Search(String),
    /// Enter in the search: opens what it found first
    Submit,
    /// Opens a tool (handled by the window, tools.rs)
    Go(Tool),
    /// Opens a kind of apps of Install apps, its list (apps::CATEGORIES;
    /// handled by the window)
    Apps(usize),
    Backups,
    /// The first steps tour again
    Tour,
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
    /// Devices with a firmware update (None inside: fwupd did not answer);
    /// None: fwupd's answer is not there yet
    firmware: Option<Option<usize>>,
    /// Whether Déjà Dup is installed (a file in PATH), known before the
    /// first frame: without it, Protect your files has no row, from the
    /// start (a row that goes once the facts are read moves the others)
    deja_dup: bool,
    /// When fwupd was last asked
    firmware_at: Instant,
    query: String,
    /// The search's result Enter opens
    selected: usize,
    /// The tools' warnings put aside with "Later" (overview_status.rs)
    later: std::collections::BTreeMap<String, u64>,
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
    Facts {
        backup: backup(),
        disk: maintenance::disk(),
        requests: sterenn_apps::parental_requests::all_waiting(now).len(),
    }
}

impl Page {
    pub fn new() -> (Self, Task<Message>) {
        (
            Page {
                facts: None,
                firmware: None,
                deja_dup: crate::system::in_path(DEJA_DUP),
                firmware_at: Instant::now(),
                query: String::new(),
                selected: 0,
                later: status::read_later(),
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
                    "xdg-open",
                    &[&search::guide_url(&query)],
                    fill(tr("Search “{}” in the guide"), &query),
                    Message::Guide(query.clone()),
                    Message::Failed,
                );
            }
            Message::Backups => {
                return failure::launch(
                    DEJA_DUP,
                    &[],
                    crate::common::open_title(tr("Backups")),
                    Message::Backups,
                    Message::Failed,
                );
            }
            Message::Tour => {
                return failure::launch(
                    crate::TOUR,
                    &[],
                    tr("First steps again"),
                    Message::Tour,
                    Message::Failed,
                );
            }
            Message::Docs => {
                return failure::launch(
                    "xdg-open",
                    &[&crate::common::site_url("docs/")],
                    tr("Open the guide"),
                    Message::Docs,
                    Message::Failed,
                );
            }
            Message::Failed(failed) => self.failed = Some(*failed),
            Message::Later(tool) => self.put_aside(tool),
            // (tools.rs opens the tool)
            Message::Go(_) | Message::Apps(_) => {}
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
    /// updates_page.rs; None while it is read), and the devices with a
    /// firmware update
    pub fn update_summary(&self, system: Option<Result<System, String>>, details: bool) -> Summary {
        match self.devices_waiting(system.as_ref()) {
            Some(1) => return Summary::Warns(tr("One device has an update.").to_owned()),
            Some(devices) => {
                return Summary::Warns(fill(
                    tr("{} devices have an update."),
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
            Some(Ok(system)) if system.health.warns() => {
                Summary::Warns(tr("Update problem").to_owned())
            }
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
                tr("Not checked for {} days"),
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
        if system.paused || system.staged.is_some() || system.health.warns() {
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
            return if tool == Tool::Backup && !self.deja_dup {
                Summary::Hidden
            } else {
                Summary::Unknown
            };
        };
        match tool {
            Tool::Backup => match facts.backup {
                None => Summary::Hidden,
                Some(Backup::Never) => Summary::Warns(tr("Not set up yet.").to_owned()),
                Some(Backup::Last(0)) => Summary::Says(tr("Last backup today.").to_owned()),
                Some(Backup::Last(1)) => Summary::Says(tr("Last backup yesterday.").to_owned()),
                Some(Backup::Last(days)) => {
                    let text = fill(tr("Last backup {} days ago."), &days.to_string());
                    if days > BACKUP_DAYS {
                        Summary::Warns(text)
                    } else {
                        Summary::Says(text)
                    }
                }
            },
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

    /// Protect your files: where things stand (the Backups app, Déjà Dup,
    /// and how recent the last backup is), then how it works
    pub fn backup_view(&self) -> Element<'_, Message> {
        let space_s = theme::spacing().space_s;
        let backup = self.facts.as_ref().and_then(|facts| facts.backup.clone());
        let protected = tr("Your files are protected").to_owned();
        let (standing, title, caption, button) = match backup {
            None | Some(Backup::Never) => (
                Standing::Warns,
                tr("Not set up yet.").trim_end_matches('.').to_owned(),
                tr("Your documents and photos are only on this computer.").to_owned(),
                widget::button::suggested(tr("Set up")),
            ),
            Some(Backup::Last(days)) if days > BACKUP_DAYS => (
                Standing::Warns,
                fill(tr("Your last backup is {} days old"), &days.to_string()),
                tr("Plug in the drive your copies go to.").to_owned(),
                widget::button::suggested(tr("Open")),
            ),
            Some(Backup::Last(0)) => (
                Standing::Good,
                protected,
                tr("Last backup today.").to_owned(),
                widget::button::standard(tr("Open")),
            ),
            Some(Backup::Last(1)) => (
                Standing::Good,
                protected,
                tr("Last backup yesterday.").to_owned(),
                widget::button::standard(tr("Open")),
            ),
            Some(Backup::Last(days)) => (
                Standing::Good,
                protected,
                fill(tr("Last backup {} days ago."), &days.to_string()),
                widget::button::standard(tr("Open")),
            ),
        };
        widget::column::with_capacity(2)
            .spacing(space_s)
            .push(
                settings::section().add(
                    settings::item_row(vec![
                        standing_icon(standing),
                        two_lines(row_title(title).into(), caption),
                        button.on_press(Message::Backups).into(),
                    ])
                    .spacing(space_s),
                ),
            )
            .push(crate::tool_steps::view(crate::tool_steps::BACKUP))
            .into()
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

    /// Protect your files' button on its row: Set up, or Open the Backups
    /// app (None: not read yet)
    pub fn backup_control(&self, suggested: bool) -> Option<Element<'_, Message>> {
        let backup = self.facts.as_ref()?.backup.as_ref()?;
        let label = match backup {
            Backup::Never => tr("Set up"),
            Backup::Last(_) => tr("Open"),
        };
        let button = if suggested {
            widget::button::suggested(label)
        } else {
            widget::button::standard(label)
        };
        Some(button.on_press(Message::Backups).into())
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

/// A tool's round symbol, with the badge of a warning: not the color alone
pub(crate) fn symbol_of<'a, M: 'static>(tool: Tool, size: u16, warns: bool) -> Element<'a, M> {
    let icon = tool_icon(tool.icon(), size);
    if !warns {
        return icon;
    }
    let size = f32::from(size);
    cosmic::iced::widget::Stack::new()
        .push(icon)
        .push(
            badge()
                .apply(widget::container)
                // (a little out of the symbol, on its top right)
                .align_right(Length::Fixed(size + 4.0))
                .align_top(Length::Fixed(size)),
        )
        .into()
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

/// The badge of a row that needs attention: "!" in a small disk of the
/// warning color, ringed with the list's background so that it stands off
/// the symbol
fn badge<'a, M: 'a>() -> Element<'a, M> {
    text::caption("!")
        .size(11)
        .font(cosmic::font::bold())
        .apply(widget::container)
        .center(Length::Fixed(16.0))
        .class(theme::Container::custom(|theme| {
            let cosmic = theme.cosmic();
            let component = &theme.current_container().component;
            cosmic::iced::widget::container::Style {
                text_color: Some(cosmic.bg_color().into()),
                background: Some(cosmic::iced::Color::from(cosmic.warning_color()).into()),
                border: cosmic::iced::Border {
                    color: component.base.into(),
                    width: 2.0,
                    radius: 8.0.into(),
                },
                ..Default::default()
            }
        }))
        .into()
}

#[cfg(test)]
#[path = "overview_tests.rs"]
mod tests;
