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
use crate::{CARDS, ESSENTIALS, GROUPS, Tool};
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
    /// or a new version waiting), the search, then the tools shown: the
    /// ones a family uses most as big cards, each saying how things are,
    /// and every other one as a light row in its group's column (in
    /// GROUPS' order); and its footer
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
            space_m,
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
        let mut body = widget::column::with_capacity(8)
            .align_x(Alignment::Center)
            .push(text::title3(tr("Toolbox")))
            // 11 px seen between the title and the card (the card is 4 px
            // lower than its place, the title's line has room under its
            // letters), 12 px between the card and the search
            .push(widget::space::vertical().height(2))
            .push(status)
            .push(widget::space::vertical().height(12))
            .push(search);
        if self.query.trim().is_empty() {
            let shown = |tool: &Tool| {
                tiles
                    .iter()
                    .find(|(shown, summary)| shown == tool && *summary != Summary::Hidden)
            };
            let cards: Vec<&(Tool, Summary)> =
                ESSENTIALS.iter().filter_map(shown).take(CARDS).collect();
            let in_cards = |tool: &Tool| cards.iter().any(|(card, _)| card == tool);
            let cards = cards.iter().fold(
                widget::row::with_capacity(CARDS).spacing(space_xs),
                |row, (tool, summary)| row.push(card(*tool, summary)),
            );
            // Every other tool, in its group's list: a heading above, the
            // rows in COSMIC's list box, as on the tools' pages. The lists
            // are as high as the longest, so that they line up.
            let groups: Vec<(&'static str, Vec<&(Tool, Summary)>)> = GROUPS
                .iter()
                .map(|(group, tools)| {
                    let tools = tools
                        .iter()
                        .filter(|tool| !in_cards(tool))
                        .filter_map(shown)
                        .collect();
                    (*group, tools)
                })
                .collect();
            let longest = groups
                .iter()
                .map(|(_, tools)| tools.len())
                .max()
                .unwrap_or(0);
            let lists = groups.into_iter().fold(
                widget::row::with_capacity(GROUPS.len()).spacing(space_xs),
                |row, (group, tools)| row.push(group_list(group, &tools, longest)),
            );
            body = body
                .push(widget::space::vertical().height(space_m))
                .push(cards)
                .push(widget::space::vertical().height(space_xs))
                .push(lists);
        } else {
            body = body
                .push(widget::space::vertical().height(space_xs + space_s))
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

/// What a tool's tile says, as a label: without the final period of the
/// sentences some captions share with the pages. Also what a screen
/// reader says after the tool's name.
fn said(tool: Tool, summary: &Summary) -> String {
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
fn symbol_of<'a>(tool: Tool, size: u16, warns: bool) -> Element<'a, Message> {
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

/// A card's caption: two lines at most, room kept for both so that the
/// cards stay as high whatever they say. Short sentences that wrap
/// (overview_tests.rs checks that they fit): an ellipsis on the second
/// line would start it with the space of the break (cosmic-text). The
/// web apps' list has no end: one line, cut.
const CAPTION_HEIGHT: f32 = 34.0;
fn caption_lines(tool: Tool) -> Ellipsize {
    if tool == Tool::WebApps {
        ONE_LINE
    } else {
        Ellipsize::None
    }
}

/// A tool a family uses most: a big card with its symbol, its title, and
/// what it says (in the warning color when it needs attention), as one
/// button that opens it
fn card<'a>(tool: Tool, summary: &Summary) -> Element<'a, Message> {
    let cosmic_theme::Spacing {
        space_xxs, space_s, ..
    } = theme::spacing();
    let (title, _, _) = tool.texts();
    let said = said(tool, summary);
    let warns = matches!(summary, Summary::Warns(_));
    let caption: Element<'a, Message> = match summary {
        Summary::Warns(_) => warning(
            text::caption(said.clone())
                .ellipsize(caption_lines(tool))
                .into(),
        ),
        Summary::Says(_) | Summary::Unknown | Summary::Hidden => dim_caption(said.clone())
            .ellipsize(caption_lines(tool))
            .into(),
        // A change it is making, wherever the person went meanwhile
        Summary::Working(_) => widget::row::with_capacity(2)
            .spacing(space_xxs)
            .push(spinner())
            .push(dim_caption(said.clone()).ellipsize(ONE_LINE))
            .into(),
        // (an empty line, so that the title stays where it is)
        Summary::Pending => dim_caption(" ").into(),
    };
    widget::column::with_capacity(4)
        .push(symbol_of(tool, 40, warns))
        .push(widget::space::vertical().height(space_xxs))
        .push(row_title(tr(title)).ellipsize(ONE_LINE))
        .push(
            caption
                .apply(widget::container)
                .padding([2, 0, 0, 0])
                .height(Length::Fixed(CAPTION_HEIGHT)),
        )
        .width(Length::Fill)
        .clip(true)
        .padding([14, space_s])
        .apply(widget::button::custom)
        .class(crate::style::tile_style(false))
        .padding(0)
        .width(Length::Fill)
        .name(tr(title))
        .description(said)
        .on_press(Message::Go(tool))
        .into()
}

/// Card titles and row names stay on one line, cut with an ellipsis when
/// too long (overview_tests.rs checks that they fit)
const ONE_LINE: Ellipsize = Ellipsize::End(EllipsizeHeightLimit::Lines(1));

/// A row's height in a group's list, and the room on each side of the
/// list's rows
const ROW_HEIGHT: f32 = 40.0;
const LIST_PADDING: u16 = 6;

/// A group's list: its heading, then its tools in COSMIC's list box,
/// separated as in COSMIC's lists, the box as high as `rows` rows
fn group_list<'a>(
    group: &'static str,
    tools: &[&(Tool, Summary)],
    rows: usize,
) -> Element<'a, Message> {
    let space_xxs = theme::spacing().space_xxs;
    let mut list = widget::column::with_capacity(tools.len() * 2);
    for (n, (tool, summary)) in tools.iter().enumerate() {
        if n > 0 {
            // (from the name, as far as the chevron's end)
            list = list.push(
                widget::divider::horizontal::default()
                    .apply(widget::container)
                    .padding([0, 0, 0, 48]),
            );
        }
        list = list.push(tool_row(*tool, summary));
    }
    // The rows, their dividers, and the padding above and below
    let rows = rows as f32;
    let height = rows * ROW_HEIGHT + (rows - 1.0).max(0.0) + 2.0 * f32::from(LIST_PADDING);
    widget::column::with_capacity(2)
        .spacing(space_xxs)
        .width(Length::Fill)
        .push(text::heading(tr(group)))
        .push(
            list.width(Length::Fill)
                .apply(widget::container)
                .padding(LIST_PADDING)
                .width(Length::Fill)
                .height(Length::Fixed(height))
                .class(theme::Container::List),
        )
        .into()
}

/// Any other tool: its round symbol, its name and the chevron of a page
/// that opens, as one row of its group's list. What it says is on its
/// page (and the screen reader says it); a warning puts a badge on the
/// symbol, and the card at the top says it.
fn tool_row<'a>(tool: Tool, summary: &Summary) -> Element<'a, Message> {
    let (title, _, _) = tool.texts();
    let warns = matches!(summary, Summary::Warns(_));
    widget::row::with_capacity(3)
        .spacing(theme::spacing().space_xs)
        .align_y(Alignment::Center)
        .push(symbol_of(tool, 28, warns))
        .push(
            text::body(tr(title))
                .ellipsize(ONE_LINE)
                .width(Length::Fill),
        )
        .push(if matches!(summary, Summary::Working(_)) {
            spinner()
        } else {
            crate::common::symbol("go-next-symbolic", 16).into()
        })
        .padding([0, theme::spacing().space_xxs])
        .height(Length::Fill)
        .apply(widget::button::custom)
        .class(crate::style::list_row_style())
        .padding(0)
        .width(Length::Fill)
        .height(Length::Fixed(ROW_HEIGHT))
        .name(tr(title))
        .description(said(tool, summary))
        .on_press(Message::Go(tool))
        .into()
}

/// A change under way, in a card's caption or in place of a row's chevron
/// (as big as the chevron)
fn spinner<'a>() -> Element<'a, Message> {
    widget::progress_bar::indeterminate_circular()
        .size(16.0)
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

#[cfg(test)]
#[path = "overview_tests.rs"]
mod tests;
