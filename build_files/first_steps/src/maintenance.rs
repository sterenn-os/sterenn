// "Free up space" in Control Center and what goes with it: how full the
// disk is, "Clean up" (/usr/libexec/sterenn-clean, the script of `ujust
// clean-system`), the trash, the apps that come with Sterenn OS when some
// are missing, and firmware updates (GNOME Firmware).

use crate::after_close;
use crate::common::{
    Back, Standing, ToastAsk, dim_caption, fill, label, row_title, standing_icon, state_icon,
    switch_row, two_lines,
};
use crate::failure::{self, Failed, Outcome};
use crate::housekeeping;
use crate::i18n::{tr, tr_n};
use crate::units::size;
use cosmic::app::Task;
use cosmic::iced::{Alignment, Length, Subscription};
use cosmic::widget::{self, settings, text};
use cosmic::{Element, cosmic_theme, theme};
use std::collections::BTreeSet;
use std::process::{Command, Stdio};
use std::time::Duration;

const CLEAN: &str = "/usr/libexec/sterenn-clean";
const DISK_USAGE: &str = "org.gnome.baobab";
const FIRMWARE: &str = "org.gnome.Firmware";
/// What Clean up and the device updates do, in a terminal
const CLEAN_COMMAND: &str = "ujust clean-system";
const FIRMWARE_COMMAND: &str = "ujust update-firmware";
/// How often the first start is looked at, while apps are missing
const EVERY: Duration = Duration::from_secs(5);

pub const TEXTS: &[&str] = &[
    "Disk space",
    "{used} used of {total}",
    "{} free",
    "See what takes space",
    "Free up space",
    "Leftovers of removed apps and old downloads.",
    "Clean up",
    "Cleaning up…",
    "{} freed",
    "Everything was already tidy.",
    "Trash",
    "{} in the trash",
    "The trash is empty.",
    "Empty",
    "Empty the trash?",
    "The files in it are deleted for good.",
    "Emptying…",
    "Automatically",
    "Delete files that stayed in the trash for more than 30 days",
    "Newer ones can still be put back.",
    "Warn when the disk is almost full",
    "When less than 10% is free.",
    "Apps that come with Sterenn OS",
    "All of them are installed.",
    "One of them is missing. Put it back?",
    "{} of them is missing. Put it back?",
    "{} of them are missing. Put them back?",
    "Repair",
    "Installing…",
    "They come by themselves in a few minutes.",
    "The apps are back.",
    "Device updates",
    "From their makers: BIOS, SSD, dock…",
    "Open",
    "Clean up the system",
];

#[derive(Clone, Debug, Default)]
pub struct Disk {
    pub total: u64,
    pub used: u64,
    pub free: u64,
}

#[derive(Clone, Debug)]
pub struct State {
    pub disk: Option<Disk>,
    /// Apps of the first boot that are not installed (ids)
    pub missing: Vec<String>,
    /// ... which it still installs
    pub coming: bool,
    /// Bytes in the trash
    pub trash: u64,
    pub trash_auto: bool,
    pub disk_warning: bool,
    pub disk_usage_app: bool,
    pub firmware_app: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Busy {
    Cleaning,
    Reinstalling,
    Emptying,
}

impl Busy {
    /// The words of its button
    fn title(self) -> &'static str {
        tr(match self {
            Busy::Cleaning => "Clean up",
            Busy::Reinstalling => "Repair",
            Busy::Emptying => "Empty",
        })
    }

    /// The change, in a notification: the words of its button, or its row's
    /// where they do not say what is changed
    fn named(self) -> &'static str {
        match self {
            Busy::Cleaning => self.title(),
            Busy::Reinstalling => tr("Apps that come with Sterenn OS"),
            Busy::Emptying => tr("Trash"),
        }
    }

    /// Said once it is done ("Clean up" says the space it freed)
    fn done(self) -> &'static str {
        match self {
            Busy::Cleaning => "",
            Busy::Reinstalling => tr("The apps are back."),
            Busy::Emptying => tr("The trash is empty."),
        }
    }
}

#[derive(Clone, Debug)]
pub enum Message {
    State(State),
    /// Whether the first start installs its apps now
    Coming(bool),
    /// The state read since what was under way ended
    Reread(State),
    CleanUp,
    Reinstall,
    /// "Empty": the question first (dialog), then EmptyTrash or KeepTrash
    AskEmpty,
    KeepTrash,
    EmptyTrash,
    TrashAuto(bool),
    DiskWarning(bool),
    /// End of a background command (None: the password prompt was
    /// dismissed)
    Done(Busy, Outcome),
    /// An app of a button (its Flatpak id)
    Open(&'static str),
    /// It did not start
    Failed(Box<Failed<Message>>),
    /// A toast for the window to show (tools.rs)
    Toast(ToastAsk<Message>),
}

pub struct Page {
    state: Option<State>,
    /// (once it worked, until the state read since says so)
    busy: Option<Busy>,
    /// Free space before cleaning up, to tell how much it freed
    free_before: Option<u64>,
    /// What did not work, until the window takes it for its dialog
    /// (tools.rs)
    failed: Option<Failed<Message>>,
    /// "Empty" was pressed: the question is shown
    asking_empty: bool,
}

/// The parts of the page, each in its own tool (tools.rs): disk space and
/// the trash, putting back the apps that come with Sterenn OS, firmware
/// updates
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Space,
    Repair,
    Firmware,
}

/// Size and use of the disk that holds the home folders and apps (/var:
/// the system's own files are on the same disk)
pub fn disk() -> Option<Disk> {
    let output = Command::new("df")
        .args(["-B1", "--output=size,used,avail", "/var"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    parse_df(&String::from_utf8_lossy(&output.stdout))
}

/// The three numbers of df's second line (the first one names the columns)
fn parse_df(text: &str) -> Option<Disk> {
    let mut numbers = text
        .lines()
        .nth(1)?
        .split_whitespace()
        .map(|n| n.parse::<u64>().ok());
    Some(Disk {
        total: numbers.next()??,
        used: numbers.next()??,
        free: numbers.next()??,
    })
}

/// What cleaning up freed, when it is worth saying (10 MB and more)
fn freed(before: Option<u64>, after: Option<u64>) -> Option<u64> {
    let freed = after?.saturating_sub(before?);
    (freed >= 10_000_000).then_some(freed)
}

/// What flatpak is asked to put the missing apps back, for everyone
fn reinstall_args(missing: &[String]) -> Vec<String> {
    ["install", "--system", "--noninteractive", "-y", "flathub"]
        .into_iter()
        .map(str::to_owned)
        .chain(missing.iter().cloned())
        .collect()
}

/// The flatpak apps installed for everyone
fn installed() -> BTreeSet<String> {
    Command::new("flatpak")
        .args(["list", "--system", "--columns=application"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map(|output| {
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .map(|line| line.trim().to_owned())
                .filter(|line| !line.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

pub fn read_state() -> State {
    // (before the apps: a first start that ends in between is read again, by
    // Page::subscription)
    let running = crate::system::preinstall_running();
    let installed = installed();
    let missing: Vec<String> = crate::system::preinstall_apps()
        .into_iter()
        .filter(|id| !installed.contains(id))
        .collect();
    State {
        disk: disk(),
        coming: running && !missing.is_empty(),
        missing,
        trash: housekeeping::trash_size(),
        trash_auto: housekeeping::trash_auto(),
        disk_warning: housekeeping::disk_warning(),
        disk_usage_app: installed.contains(DISK_USAGE),
        firmware_app: installed.contains(FIRMWARE),
    }
}

fn refresh(message: fn(State) -> Message) -> Task<Message> {
    Task::perform(
        async {
            tokio::task::spawn_blocking(read_state)
                .await
                .unwrap_or_else(|_| State {
                    disk: None,
                    missing: Vec::new(),
                    coming: false,
                    trash: 0,
                    trash_auto: true,
                    disk_warning: true,
                    disk_usage_app: false,
                    firmware_app: false,
                })
        },
        move |state| cosmic::Action::App(message(state)),
    )
}

/// Runs the program that makes a change
fn changes(busy: Busy, program: &'static str, args: Vec<String>) -> Task<Message> {
    let run = failure::run(program, args, None);
    let run = after_close::told_done(busy.named(), busy.done(), run);
    Task::perform(run, move |result| {
        cosmic::Action::App(Message::Done(busy, result))
    })
}

impl Page {
    pub fn new() -> (Self, Task<Message>) {
        let page = Page {
            state: None,
            busy: None,
            free_before: None,
            asking_empty: false,
            // A failure as the screenshot test shows it
            failed: crate::common::preview("failure").then(|| {
                Failed::new(
                    tr("Clean up"),
                    failure::Failure {
                        cause: failure::Cause::Offline,
                        details: "error: Could not resolve hostname\nExit status: 1".to_owned(),
                    },
                    Message::CleanUp,
                )
            }),
        };
        (page, refresh(Message::State))
    }

    fn toast(&mut self, message: String) -> Task<Message> {
        crate::common::toast(message, None, Message::Toast)
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::State(state) => self.state = Some(state),
            Message::Coming(coming) => {
                if self
                    .state
                    .as_ref()
                    .is_some_and(|state| state.coming != coming)
                {
                    return refresh(Message::State);
                }
            }
            Message::Reread(state) => {
                self.state = Some(state);
                self.busy = None;
            }
            Message::CleanUp => {
                self.busy = Some(Busy::Cleaning);
                self.free_before = disk().map(|disk| disk.free);
                return changes(Busy::Cleaning, CLEAN, Vec::new());
            }
            Message::Reinstall => {
                let Some(state) = &self.state else {
                    return Task::none();
                };
                self.busy = Some(Busy::Reinstalling);
                let args = reinstall_args(&state.missing);
                return changes(Busy::Reinstalling, "flatpak", args);
            }
            Message::AskEmpty => self.asking_empty = true,
            Message::KeepTrash => self.asking_empty = false,
            Message::EmptyTrash => {
                self.asking_empty = false;
                self.busy = Some(Busy::Emptying);
                let args = vec!["trash".to_owned(), "--empty".to_owned()];
                return changes(Busy::Emptying, "gio", args);
            }
            Message::TrashAuto(on) => {
                if let Err(error) = housekeeping::set_trash_auto(on) {
                    self.failed = Some(Failed::new(
                        tr("Delete files that stayed in the trash for more than 30 days"),
                        failure::local(&error),
                        Message::TrashAuto(on),
                    ));
                }
                if let Some(state) = &mut self.state {
                    state.trash_auto = housekeeping::trash_auto();
                }
            }
            Message::DiskWarning(on) => {
                if let Err(error) = housekeeping::set_disk_warning(on) {
                    self.failed = Some(Failed::new(
                        tr("Warn when the disk is almost full"),
                        failure::local(&error),
                        Message::DiskWarning(on),
                    ));
                }
                if let Some(state) = &mut self.state {
                    state.disk_warning = housekeeping::disk_warning();
                }
            }
            Message::Done(busy, result) => {
                let read = if matches!(result, Some(Ok(()))) {
                    Message::Reread
                } else {
                    self.busy = None;
                    Message::State
                };
                let toast = match (busy, result) {
                    (_, None) => Task::none(),
                    (_, Some(Err(failure))) => {
                        let retry = match busy {
                            Busy::Cleaning => Message::CleanUp,
                            Busy::Reinstalling => Message::Reinstall,
                            Busy::Emptying => Message::EmptyTrash,
                        };
                        self.failed = Some(Failed::new(busy.title(), failure, retry));
                        Task::none()
                    }
                    (Busy::Cleaning, Some(Ok(()))) => {
                        match freed(self.free_before, disk().map(|disk| disk.free)) {
                            Some(freed) => self.toast(fill(tr("{} freed"), &size(freed))),
                            None => self.toast(tr("Everything was already tidy.").to_owned()),
                        }
                    }
                    (Busy::Reinstalling | Busy::Emptying, Some(Ok(()))) => {
                        self.toast(busy.done().to_owned())
                    }
                };
                return Task::batch([toast, refresh(read)]);
            }
            Message::Open(app) => {
                let title = if app == FIRMWARE {
                    crate::common::open_title(tr("Device updates"))
                } else {
                    tr("See what takes space").to_owned()
                };
                return failure::launch(
                    "flatpak",
                    &["run", app],
                    title,
                    Message::Open(app),
                    Message::Failed,
                );
            }
            Message::Failed(failed) => self.failed = Some(*failed),
            // The window shows it (tools.rs)
            Message::Toast(_) => {}
        }
        Task::none()
    }

    /// What did not work, for the window's dialog (tools.rs)
    pub fn take_failed(&mut self) -> Option<Failed<Message>> {
        self.failed.take()
    }

    /// Whether its state was read (the rows wait for it)
    pub fn is_read(&self) -> bool {
        self.state.is_some()
    }

    /// Whether GNOME Firmware is installed (Update shows it then)
    pub fn has_firmware(&self) -> bool {
        self.state.as_ref().is_some_and(|state| state.firmware_app)
    }

    /// Device updates' button on Update's row, when the row warns about
    /// them (tools_menu.rs): opens GNOME Firmware, as on Update's page
    /// (None: not installed)
    pub fn firmware_control(&self, suggested: bool) -> Option<Element<'_, Message>> {
        if !self.has_firmware() {
            return None;
        }
        let button = if suggested {
            widget::button::suggested(tr("Open"))
        } else {
            widget::button::standard(tr("Open"))
        };
        Some(button.on_press(Message::Open(FIRMWARE)).into())
    }

    /// The command of firmware_control's button, on hover
    pub fn firmware_command(&self) -> Option<&'static str> {
        self.has_firmware().then_some(FIRMWARE_COMMAND)
    }

    /// How many of the apps that come with Sterenn OS are missing (none while
    /// the first start still installs them)
    pub fn missing(&self) -> usize {
        self.state
            .as_ref()
            .filter(|state| !state.coming)
            .map_or(0, |state| state.missing.len())
    }

    /// While apps are missing: the first start may begin to install them
    /// once the internet is there, then ends
    pub fn subscription(&self) -> Option<Subscription<Message>> {
        let missing = |state: &State| !state.missing.is_empty();
        self.state.as_ref().is_some_and(missing).then(|| {
            let coming = crate::system::preinstall_running;
            crate::common::changes(EVERY, coming).map(Message::Coming)
        })
    }

    /// Free up space's row on The essentials (tools_menu.rs): Clean up (None
    /// while it runs: the row says it)
    pub fn clean_control(&self, suggested: bool) -> Option<Element<'_, Message>> {
        if self.cleaning() {
            return None;
        }
        let button = if suggested {
            widget::button::suggested(tr("Clean up"))
        } else {
            widget::button::standard(tr("Clean up"))
        };
        Some(crate::common::admin_only(
            button
                .on_press_maybe(self.busy.is_none().then_some(Message::CleanUp))
                .into(),
        ))
    }

    /// The command of clean_control's button, on hover
    pub fn clean_command(&self) -> Option<&'static str> {
        (!self.cleaning()).then_some(CLEAN_COMMAND)
    }

    /// Whether Clean up runs (Free up space's row says it)
    pub fn cleaning(&self) -> bool {
        self.busy == Some(Busy::Cleaning)
    }

    /// Escape, Alt + Left: the question takes itself back first
    pub fn back(&self) -> Back<Message> {
        if self.asking_empty {
            Back::Page(Message::KeepTrash)
        } else {
            Back::Leave
        }
    }

    /// Emptying the trash cannot be undone: asked first, in a dialog over
    /// the window, as removing a web app
    pub fn dialog(&self) -> Option<Element<'_, Message>> {
        self.asking_empty.then(|| {
            widget::dialog()
                .title(tr("Empty the trash?"))
                .body(tr("The files in it are deleted for good."))
                .primary_action(
                    widget::button::destructive(tr("Empty")).on_press(Message::EmptyTrash),
                )
                .secondary_action(
                    widget::button::standard(tr("Cancel")).on_press(Message::KeepTrash),
                )
                .into()
        })
    }

    /// One part of the page (tools.rs gives it its title and frame)
    pub fn view(&self, part: Part) -> Element<'_, Message> {
        let cosmic_theme::Spacing {
            space_xxs, space_s, ..
        } = theme::spacing();
        let idle = self.busy.is_none();
        let content = widget::column::with_capacity(6)
            .spacing(space_s)
            .align_x(Alignment::Center);
        let Some(state) = &self.state else {
            return content.into();
        };
        if part == Part::Firmware {
            return self.firmware(state);
        }
        if part == Part::Repair {
            return content.push(self.apps(state)).into();
        }

        // Disk space
        let mut disk = settings::section().title(tr("Disk space"));
        if let Some(info) = &state.disk {
            let share = if info.total > 0 {
                info.used as f32 / info.total as f32
            } else {
                0.0
            };
            let used = tr("{used} used of {total}")
                .replace("{used}", &size(info.used))
                .replace("{total}", &size(info.total));
            let mut row = vec![
                state_icon("drive-harddisk-symbolic", share >= 0.9),
                widget::column::with_capacity(3)
                    .spacing(space_xxs)
                    .push(row_title(used))
                    .push(
                        widget::progress_bar::determinate_linear(share)
                            .width(Length::Fill)
                            .girth(6),
                    )
                    // Almost full: said as on The essentials, which sent here
                    .push(if share >= 0.9 {
                        crate::overview::warning(
                            crate::style::caption(fill(
                                tr("Almost full: {} free."),
                                &size(info.free),
                            ))
                            .into(),
                        )
                    } else {
                        dim_caption(fill(tr("{} free"), &size(info.free))).into()
                    })
                    .width(Length::Fill)
                    .into(),
            ];
            if state.disk_usage_app {
                row.push(
                    widget::button::standard(tr("See what takes space"))
                        .on_press(Message::Open(DISK_USAGE))
                        .into(),
                );
            }
            disk = disk.add(settings::item_row(row).spacing(space_s));
        }
        let clean: Element<'_, Message> = if self.busy == Some(Busy::Cleaning) {
            widget::row::with_capacity(2)
                .spacing(space_xxs)
                .align_y(Alignment::Center)
                .push(widget::progress_bar::indeterminate_circular().size(20.0))
                .push(text::body(tr("Cleaning up…")))
                .into()
        } else {
            crate::common::admin_only(
                widget::button::suggested(tr("Clean up"))
                    .on_press_maybe(idle.then_some(Message::CleanUp))
                    .into(),
            )
        };
        disk = disk.add(crate::tools_details::with_command(
            settings::item_row(vec![
                state_icon("tool-brush-symbolic", false),
                label(
                    tr("Clean up the system"),
                    tr("Leftovers of removed apps and old downloads.").to_owned(),
                ),
                clean,
            ])
            .spacing(space_s),
            CLEAN_COMMAND,
        ));

        // Trash
        let trash_caption = if state.trash == 0 {
            tr("The trash is empty.").to_owned()
        } else {
            fill(tr("{} in the trash"), &size(state.trash))
        };
        let mut trash_row = vec![
            state_icon("user-trash-symbolic", false),
            label(tr("Trash"), trash_caption),
        ];
        if self.busy == Some(Busy::Emptying) {
            trash_row.push(
                widget::row::with_capacity(2)
                    .spacing(space_xxs)
                    .align_y(Alignment::Center)
                    .push(widget::progress_bar::indeterminate_circular().size(20.0))
                    .push(text::body(tr("Emptying…")))
                    .into(),
            );
        } else if state.trash > 0 {
            trash_row.push(
                widget::button::standard(tr("Empty"))
                    .on_press_maybe(idle.then_some(Message::AskEmpty))
                    .into(),
            );
        }
        disk = disk.add(settings::item_row(trash_row).spacing(space_s));

        // What happens by itself (housekeeping.rs)
        let automatic = settings::section()
            .title(tr("Automatically"))
            .add(switch_row(
                settings::item_row(vec![
                    state_icon("appointment-soon-symbolic", false),
                    label(
                        tr("Delete files that stayed in the trash for more than 30 days"),
                        tr("Newer ones can still be put back.").to_owned(),
                    ),
                    widget::toggler(state.trash_auto)
                        .on_toggle(Message::TrashAuto)
                        .into(),
                ])
                .spacing(space_s),
                tr("Delete files that stayed in the trash for more than 30 days"),
                Some(Message::TrashAuto(!state.trash_auto)),
            ))
            .add(switch_row(
                settings::item_row(vec![
                    state_icon("preferences-system-notifications-symbolic", false),
                    label(
                        tr("Warn when the disk is almost full"),
                        tr("When less than 10% is free.").to_owned(),
                    ),
                    widget::toggler(state.disk_warning)
                        .on_toggle(Message::DiskWarning)
                        .into(),
                ])
                .spacing(space_s),
                tr("Warn when the disk is almost full"),
                Some(Message::DiskWarning(!state.disk_warning)),
            ));
        content.push(disk).push(automatic).into()
    }

    /// The apps that come with Sterenn OS, and the button that puts back
    /// the missing ones
    fn apps(&self, state: &State) -> Element<'_, Message> {
        let cosmic_theme::Spacing {
            space_xxs, space_s, ..
        } = theme::spacing();
        let idle = self.busy.is_none();
        // Apps that come with Sterenn OS
        let caption = if state.missing.is_empty() {
            tr("All of them are installed.").to_owned()
        } else if state.coming {
            tr("They come by themselves in a few minutes.").to_owned()
        } else {
            match state.missing.len() {
                1 => tr("One of them is missing. Put it back?").to_owned(),
                count => fill(
                    tr_n(
                        "{} of them is missing. Put it back?",
                        "{} of them are missing. Put them back?",
                        count as u64,
                    ),
                    &count.to_string(),
                ),
            }
        };
        // All there: a green tick. Else, the page's suggested button, named
        // as on The essentials' card (tools_status.rs)
        let mut command = None;
        let mut apps_row = vec![
            standing_icon(if state.missing.is_empty() {
                Standing::Good
            } else if state.coming {
                Standing::Plain("folder-download-symbolic")
            } else {
                Standing::Warns
            }),
            label(tr("Apps that come with Sterenn OS"), caption),
        ];
        if self.busy == Some(Busy::Reinstalling) || state.coming {
            apps_row.push(
                widget::row::with_capacity(2)
                    .spacing(space_xxs)
                    .align_y(Alignment::Center)
                    .push(widget::progress_bar::indeterminate_circular().size(20.0))
                    .push(text::body(tr("Installing…")))
                    .into(),
            );
        } else if !state.missing.is_empty() {
            // The default apps the first boot installs (99-tests.sh)
            command = Some("ujust reset-default-apps");
            apps_row.push(crate::common::admin_only(
                widget::button::suggested(tr("Repair"))
                    .on_press_maybe(idle.then_some(Message::Reinstall))
                    .into(),
            ));
        }
        settings::section()
            .add(crate::tools_details::with_command(
                settings::item_row(apps_row).spacing(space_s),
                command,
            ))
            .into()
    }

    /// Firmware updates: GNOME Firmware, when it is installed
    fn firmware(&self, state: &State) -> Element<'_, Message> {
        let space_s = theme::spacing().space_s;
        let mut system = settings::section();
        // Firmware
        if state.firmware_app {
            // (the same updates, from fwupd, which GNOME Firmware lists)
            system = system.add(crate::tools_details::with_command(
                settings::item_row(vec![
                    state_icon("application-x-firmware-symbolic", false),
                    two_lines(
                        row_title(tr("Device updates")).into(),
                        tr("From their makers: BIOS, SSD, dock…").to_owned(),
                    ),
                    widget::button::standard(tr("Open"))
                        .on_press(Message::Open(FIRMWARE))
                        .into(),
                ])
                .spacing(space_s),
                FIRMWARE_COMMAND,
            ));
        }
        system.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn df_gives_the_disk() {
        let disk = parse_df(
            "   1B-blocks        Used       Avail\n255000000000 71000000000 183000000000\n",
        )
        .expect("a disk");
        assert_eq!(
            (disk.total, disk.used, disk.free),
            (255_000_000_000, 71_000_000_000, 183_000_000_000)
        );
    }

    #[test]
    fn df_without_numbers_gives_nothing() {
        assert!(parse_df("").is_none());
        assert!(parse_df("   1B-blocks        Used       Avail\n").is_none());
        assert!(parse_df("   1B-blocks        Used       Avail\n255000000000 -\n").is_none());
    }

    /// As in more_jobs.rs: only the state read since brings the button back
    #[test]
    fn a_button_waits_for_the_state_read_since() {
        let (mut page, _) = Page::new();
        let _ = page.update(Message::EmptyTrash);
        let _ = page.update(Message::Done(Busy::Emptying, Some(Ok(()))));
        let _ = page.update(Message::State(read_state()));
        assert!(page.busy.is_some());
        let _ = page.update(Message::Reread(read_state()));
        assert!(page.busy.is_none());
    }

    #[test]
    fn cleaning_up_says_what_it_freed_from_10_mb() {
        assert_eq!(
            freed(Some(1_000_000_000), Some(1_250_000_000)),
            Some(250_000_000)
        );
        assert_eq!(freed(Some(1_000_000_000), Some(1_009_999_999)), None);
        // The disk filled up meanwhile, or could not be read
        assert_eq!(freed(Some(1_000_000_000), Some(900_000_000)), None);
        assert_eq!(freed(None, Some(900_000_000)), None);
        assert_eq!(freed(Some(900_000_000), None), None);
    }

    #[test]
    fn missing_apps_come_back_from_flathub_for_everyone() {
        let missing = [
            "org.mozilla.firefox".to_owned(),
            "org.gnome.Calculator".to_owned(),
        ];
        assert_eq!(
            reinstall_args(&missing),
            [
                "install",
                "--system",
                "--noninteractive",
                "-y",
                "flathub",
                "org.mozilla.firefox",
                "org.gnome.Calculator"
            ]
        );
    }
}
