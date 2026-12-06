// Sterenn OS Tools, the toolbox (the window's first page): where things
// stand in one line, a search through every tool and setting, then the
// tools as tiles, each saying how things are. Also the "Protect your
// files" tool. It only reads: nothing changes from here.
//
// What the tiles say is kept in the cache folder: the next window shows it
// from its first frame while it reads what they say now (rpm-ostree,
// flatpak and fwupd take a moment), and a caption only changes when what
// it tells changed.

use crate::common::{
    Back, Standing, Summary, dim_caption, fill, row_title, standing_icon, tool_icon, two_lines,
};
use crate::failure::{self, Failed};
use crate::i18n::tr;
use crate::maintenance::{self, Disk};
use crate::updates_status::{Summary as System, shown_version};
use crate::{GROUPS, Tool};
use cosmic::app::Task;
use cosmic::iced::core::text::{Ellipsize, EllipsizeHeightLimit};
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, settings, text};
use cosmic::{Apply, Element, cosmic_theme, theme};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use sterenn_apps::backup_status::{BACKUP_DAYS, Backup, DEJA_DUP, last_backup as backup};

// What the tiles said last time, kept for the next window
#[path = "overview_kept.rs"]
mod kept;
pub use kept::{Kept, keep, kept, tile_shown};
// The search through every tool and setting
#[path = "overview_search.rs"]
mod search;
// Where things stand, at the top
#[path = "overview_status.rs"]
mod status;
pub(crate) use search::fold;
pub use search::texts as search_texts;
#[cfg(test)]
pub use status::BUTTONS as ALERT_BUTTONS;
pub use status::{Alert, TEXTS as STATUS_TEXTS};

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
];

/// fwupd's list is asked for again when the toolbox is shown once the last
/// answer is older than this: fwupd takes a moment, and its list changes
/// on its own timer, not from one minute to the next
const FIRMWARE_STALE: Duration = Duration::from_secs(10 * 60);

/// What the toolbox reads each time it is shown, in a few milliseconds (the
/// system version comes from the Update tool, updates_page.rs; the devices
/// with a firmware update on their own, as fwupd takes a moment)
#[derive(Clone, Debug, Default)]
pub struct Facts {
    /// None: Déjà Dup is not installed
    backup: Option<Backup>,
    disk: Option<Disk>,
}

/// The same facts for the tiles: the free space as they show it (it
/// changes by a few bytes all the time)
impl PartialEq for Facts {
    fn eq(&self, other: &Self) -> bool {
        let disk = |facts: &Facts| {
            facts
                .disk
                .as_ref()
                .map(|disk| (crate::units::size(disk.free), almost_full(disk)))
        };
        self.backup == other.backup && disk(self) == disk(other)
    }
}

/// The disk is almost full: its tile warns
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
    Backups,
    /// The first steps tour again
    Tour,
    /// Up or down among the search's results (the arrows, tools.rs)
    Move(isize),
    /// A page of COSMIC Settings the search found: its title, its name
    Settings(&'static str, &'static str),
    /// The guide, its search open on these words
    Guide(String),
    /// "Later" on a tool's warning (overview_status.rs)
    Later(Tool),
    /// Restart into the new version (the window asks Update, tools.rs)
    Restart,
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
    /// first frame: without it, Protect your files has no tile, from the
    /// start (a tile that goes once the facts are read moves the others)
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
/// Update's tile waits for the answer.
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
    Facts {
        backup: backup(),
        disk: maintenance::disk(),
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

    /// The toolbox is shown (tools.rs): its facts are read again in the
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
            // tools.rs opens the tool, and asks Update to restart
            Message::Go(_) | Message::Restart => {}
        }
        Task::none()
    }

    /// What did not work, for the window's dialog (tools.rs)
    pub fn take_failed(&mut self) -> Option<Failed<Message>> {
        self.failed.take()
    }

    /// What Escape or the back button does on the toolbox: empties the
    /// search (tools_view.rs)
    pub fn back(&self) -> Back<Message> {
        if self.query.is_empty() {
            Back::Leave
        } else {
            Back::Page(Message::Search(String::new()))
        }
    }

    /// What Update's tile says: the system (from the Update tool,
    /// updates_page.rs; None while it is read), and the devices with a
    /// firmware update
    pub fn update_summary(&self, system: Option<Result<System, String>>, details: bool) -> Summary {
        let firmware = self.firmware.flatten();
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
            Some(Ok(system)) => match firmware {
                Some(1) => Summary::Warns(tr("One device has an update.").to_owned()),
                Some(devices) if devices > 1 => {
                    Summary::Warns(fill(tr("{} devices have an update."), &devices.to_string()))
                }
                // (technical details shown: with the version's number)
                _ if details => Summary::Says(fill(
                    tr("Up to date, version {}"),
                    &shown_version(&system.version),
                )),
                _ => Summary::Says(tr("Up to date").to_owned()),
            },
            Some(Err(_)) => Summary::Warns(tr("The version could not be read.").to_owned()),
            None => Summary::Unknown,
        }
    }

    /// Whether the facts were read (Protect your files' and Free up space's
    /// tiles)
    pub fn is_read(&self) -> bool {
        self.facts.is_some()
    }

    /// Whether fwupd answered (Update's tile)
    pub fn firmware_read(&self) -> bool {
        self.firmware.is_some()
    }

    /// The devices with a firmware update, once fwupd answered
    pub fn firmware_devices(&self) -> Option<usize> {
        self.firmware.flatten()
    }

    /// What the tiles of Protect your files and Free up space say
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

    /// The toolbox: where things stand (once every tile shown says
    /// something: what needs attention, said by the window, tools_status.rs,
    /// or a new version waiting), the search, the tiles of the tools shown
    /// (in GROUPS' order, with what each says); and its footer
    pub fn view<'a>(
        &'a self,
        tiles: &[(Tool, Summary)],
        alerts: &[Alert],
        staged: bool,
    ) -> (Element<'a, Message>, Element<'a, Message>) {
        let cosmic_theme::Spacing {
            space_xxs,
            space_xs,
            space_s,
            ..
        } = theme::spacing();
        let settled = tiles
            .iter()
            .all(|(_, summary)| *summary != Summary::Pending);
        // (its zone keeps its height whatever it shows, and when it shows
        // nothing yet, so that the search and the tiles never move)
        let status = self.status_view(alerts, staged, settled);
        let search = widget::search_input(tr("What do you want to do?"), self.query.as_str())
            .id(search_id())
            .on_input(Message::Search)
            .on_submit(|_| Message::Submit)
            .on_clear(Message::Search(String::new()))
            .width(Length::Fixed(440.0));
        // The group headings sit close to their tiles, so that every tile
        // fits without scrolling in the window COSMIC opens on a 1080p
        // screen (693 px high)
        let mut body = widget::column::with_capacity(8)
            .align_x(Alignment::Center)
            .push(text::title3(tr("Toolbox")))
            // The same 8 px seen between the title, the card and the search
            // (the card is 4 px lower than its place, the title's line has
            // room under its letters); no more, or the toolbox scrolls at
            // 693 px
            .push(widget::space::vertical().height(2))
            .push(status)
            .push(widget::space::vertical().height(6))
            .push(search)
            .push(widget::space::vertical().height(space_xs));
        if self.query.trim().is_empty() {
            let shown_in = |tools: &[Tool]| {
                tiles
                    .iter()
                    .filter(move |(tool, summary)| {
                        tools.contains(tool) && *summary != Summary::Hidden
                    })
                    .collect::<Vec<_>>()
            };
            // Tiles keep their roomy height, and get lower only when this
            // computer shows so many tools that they would not fit otherwise
            let lines: usize = GROUPS
                .iter()
                .map(|(_, tools)| shown_in(tools).len().div_ceil(3))
                .sum();
            let height = if lines > ROOMY_LINES {
                LOW_TILE
            } else {
                ROOMY_TILE
            };
            for (group, tools) in GROUPS {
                let shown: Vec<Element<'a, Message>> = shown_in(tools)
                    .into_iter()
                    .map(|(tool, summary)| tile(*tool, summary, height))
                    .collect();
                body = body
                    .push(
                        text::heading(tr(group))
                            .width(Length::Fill)
                            .apply(widget::container)
                            .padding([space_xs, 0, space_xxs, 0]),
                    )
                    .push(grid(shown));
            }
        } else {
            body = body
                .push(widget::space::vertical().height(space_s))
                .push(self.results());
        }
        let footer = widget::row::with_capacity(4)
            .spacing(space_xxs)
            .align_y(Alignment::Center)
            .push(
                widget::button::standard(tr("For experienced users"))
                    .on_press(Message::Go(Tool::Advanced)),
            )
            .push(widget::space::horizontal().width(Length::Fill))
            .push(widget::button::standard(tr("First steps again")).on_press(Message::Tour))
            .push(widget::tooltip(
                widget::button::icon(crate::common::symbol_handle("dialog-question-symbolic", 0))
                    .name(tr("Open the guide"))
                    .on_press(Message::Docs),
                text::body(tr("Open the guide")),
                widget::tooltip::Position::Top,
            ));
        (body.into(), footer.into())
    }
}

/// The search, focused by Ctrl + F (tools.rs)
pub fn search_id() -> widget::Id {
    widget::Id::new("toolbox-search")
}

/// In the warning color
fn warning<'a>(element: Element<'a, Message>) -> Element<'a, Message> {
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

/// A tool's tile: its round symbol, its title, what it says (in the warning
/// color when it needs attention), as one button that opens it
/// Tile texts stay on one line, cut with an ellipsis when too long
const ONE_LINE: Ellipsize = Ellipsize::End(EllipsizeHeightLimit::Lines(1));

/// A tile's usual height, and the lower one used when more than
/// ROOMY_LINES lines of tiles are shown (a laptop with an NVIDIA card and
/// other disks shows six), so that every tile fits without scrolling in the
/// window COSMIC opens on a 1080p screen (693 px high)
const ROOMY_TILE: f32 = 54.0;
const LOW_TILE: f32 = 44.0;
const ROOMY_LINES: usize = 5;

fn tile<'a>(tool: Tool, summary: &Summary, height: f32) -> Element<'a, Message> {
    let cosmic_theme::Spacing { space_s, .. } = theme::spacing();
    let (title, _, usual) = tool.texts();
    // A label, as the title: without the final period of the sentences
    // some captions share with the pages. Also what a screen reader says
    // after the tile's name.
    let said = match summary {
        Summary::Warns(caption) | Summary::Says(caption) => caption.as_str(),
        Summary::Unknown | Summary::Hidden => tr(usual),
        Summary::Pending => "",
    }
    .trim_end_matches('.')
    .to_owned();
    let caption: Element<'a, Message> = match summary {
        Summary::Warns(_) => warning(text::caption(said.clone()).ellipsize(ONE_LINE).into()),
        Summary::Says(_) | Summary::Unknown | Summary::Hidden => {
            dim_caption(said.clone()).ellipsize(ONE_LINE).into()
        }
        // (a line as high, empty, so that the title stays where it is)
        Summary::Pending => dim_caption(" ").into(),
    };
    // A warning: also a badge on the symbol, not the color alone
    let icon = tool_icon(tool.icon(), 36);
    let icon = if matches!(summary, Summary::Warns(_)) {
        cosmic::iced::widget::Stack::new()
            .push(icon)
            .push(
                badge()
                    .apply(widget::container)
                    .align_right(Length::Fixed(36.0))
                    .align_top(Length::Fixed(36.0)),
            )
            .into()
    } else {
        icon
    };
    widget::row::with_capacity(2)
        .spacing(space_s)
        .align_y(Alignment::Center)
        .push(icon)
        .push(
            widget::column::with_capacity(2)
                .spacing(2)
                .push(row_title(tr(title)).ellipsize(ONE_LINE))
                .push(caption)
                .width(Length::Fill)
                .clip(true),
        )
        .padding([0, space_s])
        .height(Length::Fill)
        .apply(widget::button::custom)
        .class(crate::style::tile_style(false))
        .padding(0)
        .width(Length::Fill)
        .height(Length::Fixed(height))
        .name(tr(title))
        .description(said)
        .on_press(Message::Go(tool))
        .into()
}

/// The badge of a tile that needs attention: "!" in a small disk of the
/// warning color, ringed with the tile's background so that it stands off
/// the symbol
fn badge<'a>() -> Element<'a, Message> {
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

/// Tiles in three columns
fn grid<'a>(tiles: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let space_xs = theme::spacing().space_xs;
    let mut lines = widget::column::with_capacity(tiles.len().div_ceil(3)).spacing(space_xs);
    let mut tiles = tiles.into_iter().peekable();
    while tiles.peek().is_some() {
        let mut line = widget::row::with_capacity(3).spacing(space_xs);
        let mut count = 0;
        for tile in tiles.by_ref().take(3) {
            line = line.push(tile);
            count += 1;
        }
        for _ in count..3 {
            line = line.push(widget::space::horizontal().width(Length::Fill));
        }
        lines = lines.push(line);
    }
    lines.width(Length::Fill).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Open Sans (COSMIC's interface font) advance widths, in thousandths
    /// of the font size, of the characters the Tools texts use
    const OPEN_SANS: &[(char, u16)] = &[
        (' ', 260),
        ('%', 823),
        ('\'', 221),
        ('(', 296),
        (')', 296),
        (',', 245),
        ('-', 322),
        ('.', 266),
        ('/', 367),
        ('0', 572),
        ('1', 572),
        ('2', 572),
        ('3', 572),
        ('4', 572),
        ('5', 572),
        ('6', 572),
        ('7', 572),
        ('8', 572),
        ('9', 572),
        (':', 266),
        (';', 266),
        ('?', 429),
        ('A', 633),
        ('B', 648),
        ('C', 631),
        ('D', 729),
        ('E', 556),
        ('F', 516),
        ('G', 728),
        ('H', 738),
        ('I', 279),
        ('J', 267),
        ('K', 614),
        ('L', 519),
        ('M', 903),
        ('N', 754),
        ('O', 779),
        ('P', 602),
        ('Q', 779),
        ('R', 618),
        ('S', 549),
        ('T', 553),
        ('U', 728),
        ('V', 595),
        ('W', 926),
        ('X', 577),
        ('Y', 560),
        ('Z', 571),
        ('a', 556),
        ('b', 613),
        ('c', 476),
        ('d', 613),
        ('e', 561),
        ('f', 339),
        ('g', 548),
        ('h', 614),
        ('i', 253),
        ('j', 253),
        ('k', 525),
        ('l', 253),
        ('m', 930),
        ('n', 614),
        ('o', 604),
        ('p', 613),
        ('q', 613),
        ('r', 408),
        ('s', 477),
        ('t', 353),
        ('u', 614),
        ('v', 501),
        ('w', 778),
        ('x', 524),
        ('y', 504),
        ('z', 468),
        ('{', 379),
        ('}', 379),
        ('«', 497),
        ('»', 497),
        ('¿', 429),
        ('À', 633),
        ('Ä', 633),
        ('É', 556),
        ('Ê', 556),
        ('Ó', 779),
        ('Ö', 779),
        ('Ú', 728),
        ('Ü', 728),
        ('ß', 622),
        ('à', 556),
        ('á', 556),
        ('ã', 556),
        ('ä', 556),
        ('ç', 476),
        ('è', 561),
        ('é', 561),
        ('ê', 561),
        ('í', 253),
        ('î', 253),
        ('ñ', 614),
        ('ò', 604),
        ('ó', 604),
        ('ô', 604),
        ('õ', 604),
        ('ö', 604),
        ('ù', 614),
        ('ú', 614),
        ('û', 614),
        ('ü', 614),
        ('œ', 942),
        ('’', 170),
        ('“', 350),
        ('”', 350),
        ('„', 405),
        ('…', 784),
    ];

    /// A text's width in pixels at a size, a character missing from the
    /// table counted as wide as the font size (wider than any letter)
    fn width(text: &str, size: f32) -> f32 {
        text.chars()
            .map(|c| {
                OPEN_SANS
                    .iter()
                    .find(|(known, _)| *known == c)
                    .map_or(1000, |(_, advance)| *advance)
            })
            .map(|advance| f32::from(advance) * size / 1000.0)
            .sum()
    }

    /// Every tile caption fits on its one line in every language: in the
    /// window's default size a tile leaves about 205 px to its caption
    /// (12 px text; "Guide, questions, report a problem", 196 px, shows
    /// whole). Captions with a value get a long example of it. A new tile
    /// caption goes in this list.
    #[test]
    fn tile_captions_fit() {
        let mut captions: Vec<(&str, &str)> = Tool::ALL
            .iter()
            .filter(|tool| **tool != Tool::Advanced)
            .map(|tool| (tool.texts().2, ""))
            .collect();
        captions.extend([
            ("Up to date", ""),
            ("Up to date, version {}", "F45.20261128.1"),
            ("Version of {}", "28 de fevereiro"),
            ("Last backup yesterday.", ""),
            ("Ready at the next restart.", ""),
            ("Updates are paused", ""),
            ("One device has an update.", ""),
            ("{} devices have an update.", "12"),
            ("The version could not be read.", ""),
            ("Not set up yet.", ""),
            ("Last backup today.", ""),
            ("Last backup {} days ago.", "99"),
            ("Almost full: {} free.", "999.9 MB"),
            ("{} free", "999.9 GB"),
            ("No printer added yet.", ""),
            ("Charging stops at 80 %.", ""),
            ("Off: charges to 100 %.", ""),
            ("None opens at startup yet.", ""),
            ("Dark theme", ""),
            ("Light theme", ""),
            ("Its driver waits for your OK.", ""),
            ("Installed and in use.", ""),
            ("The open driver is in use.", ""),
            ("Installed.", ""),
            ("1 app removed. Put it back?", ""),
            ("{} apps removed. Put them back?", "12"),
        ]);
        let mut too_long = Vec::new();
        for (lang, catalog) in &catalogs() {
            for (text, value) in &captions {
                let shown = fill(in_catalog(catalog, text), value);
                let px = width(&shown, 12.0);
                if px > 200.0 {
                    too_long.push(format!("{lang}: {shown} ({px:.0} px)"));
                }
            }
        }
        assert!(
            too_long.is_empty(),
            "tile captions cut:\n{}",
            too_long.join("\n")
        );
    }

    /// English, then the Tools catalogs (po/tools)
    fn catalogs() -> Vec<(String, Vec<(String, String)>)> {
        let po = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("po/tools");
        let mut catalogs = vec![("en".to_owned(), Vec::new())];
        for entry in std::fs::read_dir(&po).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "po") {
                let lang = path.file_stem().unwrap().to_string_lossy().into_owned();
                let text = std::fs::read_to_string(&path).unwrap();
                catalogs.push((lang, crate::i18n::parse_po(&text)));
            }
        }
        assert!(catalogs.len() > 1, "no catalog in {}", po.display());
        catalogs
    }

    fn in_catalog<'a>(catalog: &'a [(String, String)], text: &'a str) -> &'a str {
        catalog
            .iter()
            .find(|(id, _)| id == text)
            .map_or(text, |(_, translation)| translation.as_str())
    }

    /// The caption of a warning at the top of the toolbox fits on its one
    /// line beside the card's two buttons, in every language: the card is
    /// 720 px, its padding, symbol and spaces take 88 px, a button its label
    /// (14 px text) and 32 px, and 8 px between them. A new warning goes in
    /// this list, with its button.
    #[test]
    fn alert_captions_fit() {
        let alerts = [
            (
                "A USB drive is enough to keep a copy of them, made again every day.",
                "Set up",
            ),
            ("Plug in the drive your copies go to.", "Open"),
            (
                "Free up space removes what is unused. Your files stay.",
                "Free up space",
            ),
            ("Open Update to see why.", "Open"),
            (
                "This computer stays on the version you chose, without updates.",
                "Open",
            ),
            (
                "New versions of the BIOS, SSD, dock… from their makers.",
                "Open",
            ),
            (
                "Allow it once, then follow the blue screen at the next restart.",
                "Open",
            ),
            ("Other disks tells which one, and why.", "Open"),
            ("Repair puts them back in one click.", "Repair"),
            ("It starts at the next restart. Nothing urgent.", "Restart"),
        ];
        let mut too_long = Vec::new();
        for (lang, catalog) in &catalogs() {
            let button = |label: &str| width(in_catalog(catalog, label), 14.0) + 32.0;
            for (caption, label) in alerts {
                let shown = in_catalog(catalog, caption);
                let room = 720.0 - 88.0 - button(label) - 8.0 - button("Later");
                let px = width(shown, 12.0);
                if px > room {
                    too_long.push(format!("{lang}: {shown} ({px:.0} px of {room:.0})"));
                }
            }
        }
        assert!(
            too_long.is_empty(),
            "warning captions cut:\n{}",
            too_long.join("\n")
        );
    }

    /// The toolbox is drawn again after reading its facts only when a tile
    /// would say something else: not for the few bytes the disk gains or
    /// loses all the time
    #[test]
    fn facts_compare_as_the_tiles_show_them() {
        let facts = |free: u64, backup: u64| Facts {
            backup: Some(Backup::Last(backup)),
            disk: Some(Disk {
                total: 500_000_000_000,
                used: 500_000_000_000 - free,
                free,
            }),
        };
        assert_eq!(facts(120_000_000_000, 1), facts(120_000_004_096, 1));
        assert_ne!(facts(120_000_000_000, 1), facts(110_000_000_000, 1));
        assert_ne!(facts(120_000_000_000, 1), facts(120_000_000_000, 2));
        // Almost full: the tile warns
        assert_ne!(facts(51_000_000_000, 1), facts(49_000_000_000, 1));
    }
}
