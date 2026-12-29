// Update, the first tool of Control Center: the system version in one
// page, without jargon. It shows the current version, the one waiting for
// a restart and the previous one, and lets people check now (and download
// what the check found), go back,
// get new features early (the testing channel), stay on an older week, or
// turn the automatic updates off.
//
// Every change of version goes through /usr/libexec/sterenn-updates-helper
// (pkexec, an administrator's password). The versions on the disk are read
// by updates_status.rs. No notifications: the system updates by itself.

use crate::after_close;
use crate::common::{
    Pace, Standing, ToastAsk, fill, row_title, standing_icon, state_icon, status_text, two_lines,
};
use crate::failure::{self, Card, CardAction, CardMessage, Failed, Failure, Outcome};
use crate::i18n::tr;
use crate::update_progress::{self, Progress};
use crate::updates_status::{
    Channel, Deployment, Status, Summary, is_before, read_status, shown_version, stable_tags,
};
use cosmic::app::Task;
use cosmic::iced::{Alignment, Length, Subscription};
use cosmic::widget::{self, settings, text};
use cosmic::{Element, cosmic_theme, theme};
use std::time::{Duration, Instant};

// Go back: the previous version, its button and how it works, and the
// version chosen in the boot menu
#[path = "updates_rollback.rs"]
mod rollback;
// With technical details shown: the exact version and the update log
#[path = "updates_details.rs"]
mod details;
pub use details::TEXTS as DETAILS_TEXTS;
// Whether updates go through, the first row's words and the alert's
#[path = "updates_health.rs"]
mod health;
pub use health::{TEXTS as HEALTH_TEXTS, alert as health_alert, went_back};
// The question before a restart
#[path = "updates_restart.rs"]
mod restart;
pub use restart::TEXTS as RESTART_TEXTS;
// Check now, and the version it found with its Download button
#[path = "updates_found.rs"]
mod found;
pub use found::TEXTS as FOUND_TEXTS;
// The automatic updates switch, the channel and an older version
#[path = "updates_choices.rs"]
mod choices;

use crate::system::UPDATES_HELPER as HELPER;
const RELEASES: &str = "https://github.com/sterenn-os/sterenn/releases";

/// Every text, for the translation check
pub const TEXTS: &[&str] = &[
    "Updates",
    "The one running now.",
    "A new version is ready",
    "An earlier version is ready",
    "One tested update a week.",
    "Daily updates, sooner but less tested.",
    "dev channel: every change, for testers.",
    "This system stays on this version: it does not update by itself.",
    "Check now",
    "Checking…",
    "You are up to date.",
    "It starts at the next restart.",
    "Restart",
    "Go back to it",
    "Changed your mind?",
    "Use it again",
    "To {}.",
    "Going back at the next restart",
    "Version {} is set aside",
    "To the version of {}.",
    "The version of {} is set aside",
    "Accounts, passwords and Wi-Fi go back to how they were.",
    "You went back from it: it will not be installed again.",
    "It never showed the login screen: this computer went back.",
    "Get new features early",
    "An update every day, sooner but less tested.",
    "The dev channel, chosen in a terminal.",
    "Downloading the new version… This can take a few minutes.",
    "Read the system version",
    "Apps from COSMIC Store update by themselves too.",
    "What’s new",
    "Your computer is up to date",
    "Checked today at {}.",
    "Checked yesterday at {}.",
    "Last checked on {}.",
    "The release notes, in English, on GitHub.",
    "Read",
    "Your apps",
    "An older version",
    "A past week’s version, without updates.",
    "Choose…",
    "Hide",
    "Use this one",
    "No older version found.",
    "Updates are paused",
    "This system stays on this version, without updates.",
    "Resume updates",
    "No previous version",
    "This computer has only ever run this version.",
    "Takes effect at the next restart",
    "You can restart now or later.",
    "You started the version of {}",
    "You started version {}",
    "The version of {} starts again at the next restart.",
    "Version {} starts again at the next restart.",
    "Keep the version of {}",
    "Keep version {}",
    "Updates go on with the next version.",
    "Keep it",
    "Automatic updates",
    "Recommended: security fixes arrive by themselves.",
    "They wait for a connection without a data limit.",
    "Update them yourself in COSMIC Store.",
    CHANGING,
    "Change of version",
    "Cancel the change of version",
    "Keep this version",
];

/// What the row of Go back or of Advanced says while a change runs
const CHANGING: &str = "Changing version…";

/// The status read again when a tool that shows it is opened, once it is
/// older than this: rpm-ostree takes a moment, and a change made from Tools
/// reads it again at once
const STALE: Duration = Duration::from_secs(60);

/// What runs in the background, shown instead of the buttons it concerns
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Busy {
    Checking,
    /// The version Check now found
    Downloading,
    /// To the testing channel (true) or the stable one: the position the
    /// switch shows until the change is made
    Switching(bool),
    RollingBack,
    /// Canceling the Go back that waits for the restart
    Cancelling,
    /// Keeping the version chosen in the boot menu
    Keeping,
    /// Switching to an older stable version
    Pinning,
    /// Turning the automatic updates on (true) or off: the position the
    /// switch shows until the change is made
    Automatic(bool),
}

/// A change asked from the page, which "Try again" runs again when it fails
#[derive(Clone, Debug, PartialEq)]
pub enum Job {
    Check,
    Download,
    /// Follow the testing channel (true) or the stable one
    Early(bool),
    /// Go back to the other version on the disk. True: to use again the one
    /// set aside
    Rollback(bool),
    CancelRollback,
    Keep,
    Pin(String),
    /// Turn the automatic updates on (true) or off
    Automatic(bool),
}

impl Job {
    fn busy(&self) -> Busy {
        match self {
            Job::Check => Busy::Checking,
            Job::Download => Busy::Downloading,
            Job::Early(early) => Busy::Switching(*early),
            Job::Rollback(_) => Busy::RollingBack,
            Job::CancelRollback => Busy::Cancelling,
            Job::Keep => Busy::Keeping,
            Job::Pin(_) => Busy::Pinning,
            Job::Automatic(on) => Busy::Automatic(*on),
        }
    }

    /// The button that started it, for the error card
    fn title(&self) -> &'static str {
        match self {
            Job::Check => tr("Check now"),
            Job::Download => tr("Download"),
            Job::Early(_) => tr("Get new features early"),
            Job::Rollback(false) => tr("Go back to it"),
            Job::Rollback(true) => tr("Use it again"),
            Job::CancelRollback => tr("Cancel"),
            Job::Keep => tr("Keep it"),
            Job::Pin(_) => tr("Use this one"),
            Job::Automatic(_) => tr("Automatic updates"),
        }
    }

    /// What it is and what it brings, once its window is closed: "Cancel" says
    /// nothing without its page, and several buttons change the version. None:
    /// a service of the system does it, and an update is never announced
    fn told(&self) -> Option<(&'static str, &'static str)> {
        Some(match self {
            Job::Check | Job::Download => return None,
            Job::Early(_) | Job::Rollback(_) | Job::Pin(_) => (
                tr("Change of version"),
                tr("Takes effect at the next restart"),
            ),
            Job::CancelRollback => (tr("Cancel the change of version"), ""),
            Job::Keep => (
                tr("Keep this version"),
                tr("Updates go on with the next version."),
            ),
            Job::Automatic(_) => (self.title(), ""),
        })
    }

    /// The same in a terminal, shown on hover with the technical details
    /// (tools_details::with_command). None when no command does just that:
    /// Go back also sets aside the version it leaves, so that the updates
    /// do not bring it back, which `bootc rollback` alone does not.
    fn terminal(&self) -> Option<&'static str> {
        match self {
            // The same check, sterenn-update-check.service
            Job::Check => Some("ujust check-update"),
            // The same update, uupd (build_files/20-cosmic.sh)
            Job::Download => Some("ujust update"),
            Job::Early(true) => Some("ujust switch-channel testing"),
            Job::Early(false) => Some("ujust switch-channel stable"),
            // (it asks whether to turn them on or off)
            Job::Automatic(_) => Some("ujust toggle-updates"),
            Job::Rollback(_) | Job::CancelRollback | Job::Keep | Job::Pin(_) => None,
        }
    }

    fn message(&self) -> Message {
        match self {
            Job::Check => Message::CheckNow,
            Job::Download => Message::Download,
            Job::Early(early) => Message::Early(*early),
            Job::Rollback(again) => Message::Rollback(*again),
            Job::CancelRollback => Message::CancelRollback,
            Job::Keep => Message::Keep,
            Job::Pin(tag) => Message::Pin(tag.clone()),
            Job::Automatic(on) => Message::Automatic(*on),
        }
    }
}

#[derive(Clone, Debug)]
pub enum Message {
    /// (boxed, as the status is large)
    Status(Box<Result<Status, String>>),
    CheckNow,
    Download,
    /// Go back, or (true) use the version set aside again
    Rollback(bool),
    /// Stay on this version after all, before the restart
    CancelRollback,
    /// Keep the version chosen in the boot menu
    Keep,
    Early(bool),
    /// Show or hide the list of older stable versions
    ShowOlder,
    /// The list, or why the registry did not give it
    Older(Result<Vec<String>, Failure>),
    /// Stay on an older stable version (its tag)
    Pin(String),
    /// Turn the automatic updates on (true) or off
    Automatic(bool),
    /// End of a background command: what it was, and whether it worked
    /// (None: the password prompt was canceled)
    Done(Job, Outcome),
    /// The card shown in place of a version that cannot be read
    StatusCard(CardMessage),
    /// Restart: asks first (updates_restart.rs), then restarts or not
    Restart,
    RestartNow,
    CancelRestart,
    OpenReleases,
    /// A program a button starts did not start
    Failed(Box<Failed<Message>>),
    /// A toast for the window to show (tools.rs)
    Toast(ToastAsk<Message>),
    /// The download progress changed (None: no download, or it ended)
    Progress(Option<Progress>),
    /// After Check now or Download: the status read again, and the update
    /// that was waiting for a restart before it
    Checked(Box<Result<Status, String>>, Option<Deployment>),
    /// After a change that worked: the status read again, which ends it (the
    /// page shows the change until the status says it)
    Changed(Box<Result<Status, String>>),
    /// Technical details (updates_details.rs): show or hide the update log,
    /// the log read, the exact version to the clipboard
    Log,
    LogRead(String),
    CopyVersion,
}

pub struct Page {
    status: Option<Result<Status, String>>,
    /// When the status was last asked for
    read_at: Instant,
    busy: Option<Busy>,
    /// Tags of the older stable versions, once listed (None: list closed)
    older: Option<Vec<String>>,
    /// Download of a new version under way, by this page or by the
    /// automatic updates
    progress: Option<Progress>,
    /// How fast it downloads, for the time left
    pace: Option<Pace>,
    /// What did not work, until the window takes it for its dialog
    /// (tools.rs)
    failed: Option<Failed<Message>>,
    /// The version cannot be read: the card that says so, in place of the
    /// rows (its "Try again" reads it again)
    status_card: Option<Card<()>>,
    /// The update log, once shown (updates_details.rs)
    log: Option<String>,
    /// "Restart" pressed: the question before it is shown
    asking_restart: bool,
}

/// The parts of the page, each in its own tool (tools.rs): the version and
/// the update waiting for a restart. Going back to the previous version.
/// The channel and the older versions, for experienced users
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Main,
    Rollback,
    Advanced,
}

fn refresh() -> Task<Message> {
    read_then(Message::Status)
}

/// Reads the status in the background, then sends it with `message`
fn read_then(
    message: impl Fn(Box<Result<Status, String>>) -> Message + Send + 'static,
) -> Task<Message> {
    Task::perform(
        async {
            tokio::task::spawn_blocking(read_status)
                .await
                .unwrap_or_else(|e| Err(e.to_string()))
        },
        move |status| cosmic::Action::App(message(Box::new(status))),
    )
}

/// Runs a change in the background
fn background(job: Job) -> Task<Message> {
    let helper = |args: &[&str]| {
        let mut all = vec![HELPER.to_owned()];
        all.extend(args.iter().map(|arg| (*arg).to_owned()));
        failure::run("pkexec", all, None)
    };
    let task = job.clone();
    let run = async move {
        match &task {
            Job::Check => found::check().await,
            Job::Download => found::download().await,
            Job::Early(early) => {
                helper(&["channel", if *early { "testing" } else { "stable" }]).await
            }
            Job::Rollback(_) => helper(&["rollback"]).await,
            Job::CancelRollback => helper(&["cancel-rollback"]).await,
            Job::Keep => helper(&["keep"]).await,
            Job::Pin(tag) => helper(&["pin", tag]).await,
            Job::Automatic(on) => helper(&["automatic", if *on { "on" } else { "off" }]).await,
        }
    };
    let told = job.told();
    Task::perform(
        async move {
            match told {
                Some((title, done)) => after_close::told_done(title, done, run).await,
                None => run.await,
            }
        },
        move |result| cosmic::Action::App(Message::Done(job.clone(), result)),
    )
}

impl Page {
    fn toast(&mut self, message: &'static str) -> Task<Message> {
        crate::common::toast(tr(message).to_owned(), None, Message::Toast)
    }
}

impl Page {
    fn start(&mut self, job: Job) -> Task<Message> {
        self.busy = Some(job.busy());
        background(job)
    }

    /// The status just read. One that cannot be read shows as a card, kept
    /// while the error stays the same (the person may have opened its
    /// technical details).
    fn set_status(&mut self, status: Result<Status, String>) {
        let same = matches!((&self.status, &status), (Some(Err(old)), Err(new)) if old == new);
        if !same {
            self.status_card = status
                .as_ref()
                .err()
                .map(|error| Card::new(tr("Read the system version"), failure::local(error), ()));
        }
        self.status = Some(status);
    }

    /// Whether this message says the automatic updates were just turned
    /// off: the window then puts Update's warning aside for a week, as
    /// "Later" does (tools.rs), so that a choice is not met by a warning at
    /// once, and is still recalled
    pub fn turned_off(message: &Message) -> bool {
        matches!(message, Message::Done(Job::Automatic(false), Some(Ok(()))))
    }

    /// What did not work, for the window's dialog (tools.rs)
    pub fn take_failed(&mut self) -> Option<Failed<Message>> {
        self.failed.take()
    }

    pub fn new() -> (Self, Task<Message>) {
        let progress = update_progress::read();
        let page = Page {
            status: None,
            read_at: Instant::now(),
            busy: None,
            older: None,
            pace: Pace::follow(None, downloaded(progress.as_ref())),
            progress,
            failed: None,
            status_card: None,
            log: None,
            asking_restart: false,
        };
        (page, refresh())
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Status(status) => self.set_status(*status),
            Message::CheckNow => return self.start(Job::Check),
            Message::Download => return self.start(Job::Download),
            Message::Rollback(again) => return self.start(Job::Rollback(again)),
            Message::CancelRollback => return self.start(Job::CancelRollback),
            Message::Keep => return self.start(Job::Keep),
            Message::Early(early) => return self.start(Job::Early(early)),
            Message::Automatic(on) => return self.start(Job::Automatic(on)),
            Message::ShowOlder => {
                if self.older.take().is_none() {
                    let image = self
                        .status
                        .as_ref()
                        .and_then(|status| status.as_ref().ok())
                        .map(|status| status.booted.image().to_owned())
                        .unwrap_or_default();
                    return Task::perform(
                        async move {
                            // Why it failed is asked here, off the window's thread
                            tokio::task::spawn_blocking(move || {
                                stable_tags(&image).map_err(|error| failure::failure(&error))
                            })
                            .await
                            .unwrap_or_else(|error| Err(failure::local(&error.to_string())))
                        },
                        |tags| cosmic::Action::App(Message::Older(tags)),
                    );
                }
            }
            // The registry did not answer: the card, with why
            Message::Older(Err(failure)) => {
                self.failed = Some(Failed::new(
                    tr("An older version"),
                    failure,
                    Message::ShowOlder,
                ));
            }
            Message::Older(Ok(tags)) => self.older = Some(tags),
            Message::Pin(tag) => {
                self.older = None;
                return self.start(Job::Pin(tag));
            }
            Message::Done(job, result) => {
                let staged_before = self
                    .status
                    .as_ref()
                    .and_then(|status| status.as_ref().ok())
                    .and_then(|status| status.staged.clone());
                match (&job, result) {
                    // Canceled at the password prompt
                    (_, None) => self.busy = None,
                    (_, Some(Err(failure))) => {
                        self.busy = None;
                        self.failed = Some(Failed::new(job.title(), failure, job.message()));
                    }
                    // Nothing new found or downloaded: said once the
                    // status is read again (Checked)
                    (Job::Check | Job::Download, Some(Ok(()))) => {
                        self.busy = None;
                        self.read_at = Instant::now();
                        return read_then(move |status| {
                            Message::Checked(status, staged_before.clone())
                        });
                    }
                    // Busy until the status shows the change, so that the
                    // switch does not go back for a moment
                    (_, Some(Ok(()))) => {
                        self.read_at = Instant::now();
                        return read_then(Message::Changed);
                    }
                }
                return self.refresh();
            }
            Message::Changed(status) => {
                self.busy = None;
                self.set_status(*status);
            }
            Message::Checked(status, staged_before) => {
                // (a new version shows as its own row)
                let same = match &*status {
                    Ok(now) if now.staged == staged_before && now.new_version().is_none() => {
                        Some(found::up_to_date(now))
                    }
                    _ => None,
                };
                self.set_status(*status);
                if let Some(text) = same {
                    return crate::common::toast(text, None, Message::Toast);
                }
            }
            Message::StatusCard(message) => {
                if let Some(card) = &mut self.status_card
                    && let CardAction::Retry(()) = card.update(message)
                {
                    return self.refresh();
                }
            }
            Message::Restart | Message::RestartNow | Message::CancelRestart => {
                return self.restart(message);
            }
            Message::OpenReleases => {
                return failure::launch(
                    "xdg-open",
                    &[RELEASES],
                    tr("What’s new"),
                    Message::OpenReleases,
                    Message::Failed,
                );
            }
            Message::Failed(failed) => self.failed = Some(*failed),
            Message::Log | Message::LogRead(_) | Message::CopyVersion => {
                return self.details_update(message);
            }
            // The window shows it (tools.rs)
            Message::Toast(_) => {}
            Message::Progress(progress) => {
                let was_downloading = self.progress.is_some();
                self.pace = Pace::follow(self.pace, downloaded(progress.as_ref()));
                self.progress = progress;
                // A download just ended: show the version it staged
                if was_downloading && self.progress.is_none() {
                    return self.refresh();
                }
            }
        }
        Task::none()
    }

    /// Reads the status again, in the background
    fn refresh(&mut self) -> Task<Message> {
        self.read_at = Instant::now();
        refresh()
    }

    /// A tool that shows the status was opened (tools.rs): it is read again
    /// when it is old, as the automatic updates may have changed it. The
    /// page hears back only if it did
    pub fn opened(&mut self) -> Task<Message> {
        // (None: still read since the window opened)
        let Some(known) = self.status.clone() else {
            return Task::none();
        };
        if self.read_at.elapsed() < STALE {
            return Task::none();
        }
        self.read_at = Instant::now();
        crate::common::read_if_changed(known, read_status, |status| {
            Message::Status(Box::new(status))
        })
    }

    /// Watches the download progress (update_progress.rs), in the
    /// background: the window hears of it only when it changes, every step
    /// while a part that shows the bar is open (`shown`: Update, or the
    /// advanced tools while the switch or an older version downloads), else
    /// only when a download starts or ends
    pub fn subscription(&self, shown: Option<Part>) -> Subscription<Message> {
        let detailed = match shown {
            Some(Part::Main) => true,
            Some(Part::Advanced) => self.downloading(),
            Some(Part::Rollback) | None => false,
        };
        Subscription::run_with(detailed, update_progress::watch).map(Message::Progress)
    }

    /// A change of channel or version under way, started from this page
    fn downloading(&self) -> bool {
        matches!(self.busy, Some(Busy::Switching(_) | Busy::Pinning))
    }

    /// What the row that leads to `part` says while a change of version
    /// started there runs
    pub fn changing(&self, part: Part) -> Option<String> {
        let from = match self.busy? {
            Busy::RollingBack | Busy::Cancelling => Part::Rollback,
            Busy::Switching(_) | Busy::Pinning => Part::Advanced,
            _ => Part::Main,
        };
        (from == part && part != Part::Main).then(|| tr(CHANGING).to_owned())
    }

    /// What Update's row says (None: not read yet)
    pub fn system(&self) -> Option<Result<Summary, String>> {
        Some(match self.status.as_ref()? {
            Ok(status) => Ok(Summary {
                paused: status.channel() == Some(Channel::Pinned),
                staged: status.staged.as_ref().map(|d| d.version.clone()),
                version: status.booted.version.clone(),
                went_back_from: status.went_back_from().map(str::to_owned),
                health: status.health.clone(),
            }),
            Err(error) => Err(error.clone()),
        })
    }

    /// One part of the page (tools.rs gives it its title and frame)
    pub fn view(&self, part: Part) -> Element<'_, Message> {
        let space_s = theme::spacing().space_s;

        let mut content = widget::column::with_capacity(8)
            .spacing(space_s)
            .align_x(Alignment::Center);
        match &self.status {
            None => {}
            // Nothing else to show: the card is the content
            Some(Err(_)) => {
                if let Some(card) = &self.status_card {
                    content = content.push(card.view(Message::StatusCard));
                }
            }
            Some(Ok(status)) => match part {
                Part::Main => {
                    content = content.push(self.versions(status, space_s));
                    if let Some(rows) = self.paused_rows(status, false, space_s) {
                        content = content.push(section_of(rows));
                    }
                    if let Some(row) = self.automatic_row(status, space_s) {
                        content = content.push(settings::section().add(row));
                    }
                }
                Part::Rollback => content = content.push(self.rollback(status, space_s)),
                // (under the window's own row: advanced())
                Part::Advanced => {}
            },
        }
        content.into()
    }

    /// Advanced's first sections: `first` (the window's own
    /// row, "Show technical details") alone, then under Updates the
    /// channel switch, or the paused updates, and an older version
    pub fn advanced<'a, M: Clone + 'static>(
        &'a self,
        first: Element<'a, M>,
        wrap: fn(Message) -> M,
    ) -> Element<'a, M> {
        let space_s = theme::spacing().space_s;
        let column = widget::column::with_capacity(2)
            .spacing(space_s)
            .push(settings::section().add(first));
        match &self.status {
            Some(Ok(status)) => {
                let channel = self.channel_rows(status, space_s);
                let older = self.older_rows(status, space_s);
                let section = channel
                    .into_iter()
                    .chain(older)
                    .flatten()
                    .fold(settings::section().title(tr("Updates")), |section, row| {
                        section.add(row.map(wrap))
                    });
                column.push(section).into()
            }
            // The card that says why the version cannot be read
            Some(Err(_)) => column
                .push_maybe(
                    self.status_card
                        .as_ref()
                        .map(|card| card.view(Message::StatusCard).map(wrap)),
                )
                .into(),
            None => column.into(),
        }
    }

    /// The previous version, for Go back's row (tools.rs)
    pub fn previous(&self) -> Option<&str> {
        let status = self.status.as_ref()?.as_ref().ok()?;
        status.back_to().map(|previous| previous.version.as_str())
    }
}

impl Page {
    /// Current version, update waiting for a restart, previous version
    fn versions<'a>(&'a self, status: &'a Status, space_s: u16) -> Element<'a, Message> {
        let idle = self.busy.is_none();
        let mut section = settings::section();

        let channel_text = match status.booted.channel() {
            Some(Channel::Stable) => tr("One tested update a week."),
            Some(Channel::Testing) => tr("Daily updates, sooner but less tested."),
            Some(Channel::Dev) => tr("dev channel: every change, for testers."),
            Some(Channel::Pinned) | None => {
                tr("This system stays on this version: it does not update by itself.")
            }
        };
        let check: Element<'a, Message> = if self.busy == Some(Busy::Checking) {
            text::body(tr("Checking…")).into()
        } else {
            // No padlock: every account may start it, without a password
            // (check())
            widget::button::standard(tr("Check now"))
                // Not while a new version downloads (the automatic update)
                .on_press_maybe((idle && self.progress.is_none()).then_some(Message::CheckNow))
                .into()
        };
        // (none while it runs: the row says so)
        let check_command = Job::Check
            .terminal()
            .filter(|_| self.busy != Some(Busy::Checking));
        // Nothing to wait for: said in words, with the last check
        let up_to_date = status.staged.is_none()
            && status.new_version().is_none()
            && !status.rollback_queued
            && self.progress.is_none()
            && !status.health.off()
            && matches!(
                status.booted.channel(),
                Some(Channel::Stable | Channel::Testing | Channel::Dev)
            );
        if up_to_date {
            section = section.add(self.health_row(status, space_s));
        } else {
            // Updates off or failing first, then what waits
            if let Some(row) = self.warning_row(status, space_s) {
                section = section.add(row);
            }
            if self.progress.is_none()
                && let Some(row) = self.found_row(status, space_s)
            {
                section = section.add(row);
            }
            if let Some(row) = self.progress_row(space_s) {
                section = section.add(row);
            }
            if status.rollback_queued {
                section = section.extend(self.queued_rows(status, space_s));
            } else if let Some(staged) = &status.staged {
                section = section.add(
                    settings::item_row(vec![
                        state_icon("software-update-available-symbolic", true),
                        status_text(
                            tr(if is_before(&staged.version, &status.booted.version) {
                                "An earlier version is ready"
                            } else {
                                "A new version is ready"
                            })
                            .to_owned(),
                            format!(
                                "{}. {}",
                                crate::when::version_beside(
                                    &staged.version,
                                    &status.booted.version
                                ),
                                tr("It starts at the next restart.")
                            ),
                        ),
                        widget::button::suggested(tr("Restart"))
                            .on_press(Message::Restart)
                            .into(),
                    ])
                    .spacing(space_s),
                );
            }
        }
        // The version running, with Check now, in every state: the rows
        // under it stay where they are while an update goes along
        // (turned off, the channel's rhythm no longer holds: the warning
        // above says so)
        let caption = if status.health.off() {
            tr("The one running now.").to_owned()
        } else {
            format!(
                "{} {}.",
                tr("The one running now."),
                channel_text.trim_end_matches('.')
            )
        };
        section = section.add(crate::tools_details::with_command(
            settings::item_row(vec![
                state_icon("computer-symbolic", false),
                two_lines(
                    row_title(crate::when::version_full(&status.booted.version)).into(),
                    caption,
                ),
                check,
            ])
            .spacing(space_s),
            check_command,
        ));

        // What changed, and the apps, which update on their own (uupd
        // updates them with the system: off, they stop too)
        let apps = if status.health.off() {
            tr("Update them yourself in COSMIC Store.")
        } else {
            tr("Apps from COSMIC Store update by themselves too.")
        };
        section
            .add(
                settings::item_row(vec![
                    state_icon("starred-symbolic", false),
                    two_lines(
                        row_title(tr("What’s new")).into(),
                        tr("The release notes, in English, on GitHub.").to_owned(),
                    ),
                    crate::style::web_button(tr("Read"))
                        .on_press(Message::OpenReleases)
                        .into(),
                ])
                .spacing(space_s),
            )
            .add(
                settings::item_row(vec![
                    state_icon("software-store-symbolic", false),
                    two_lines(row_title(tr("Your apps")).into(), apps.to_owned()),
                ])
                .spacing(space_s),
            )
            .into()
    }

    /// The download under way, with its progress bar and its figures
    /// (None: no download). A change of channel or version started here
    /// shows it from the start, getting ready until bootc's first figures.
    fn progress_row<'a>(&'a self, space_s: u16) -> Option<Element<'a, Message>> {
        let text = match self.progress {
            Some(Progress::Download { done, total }) => {
                let share = self.progress.as_ref()?.fraction().unwrap_or(0.0);
                let mut figures = vec![
                    crate::common::percent(share),
                    fill(
                        &fill(tr("{} of {}"), &crate::units::size(done)),
                        &crate::units::size(total),
                    ),
                ];
                figures.extend(
                    self.pace
                        .and_then(|pace| pace.left(done, total))
                        .map(crate::common::time_left),
                );
                crate::common::progress_text(
                    tr("Downloading the new version").to_owned(),
                    share,
                    figures,
                )
            }
            Some(Progress::Prepare { step, steps }) => crate::common::progress_text(
                tr("Preparing the new version").to_owned(),
                self.progress.as_ref()?.fraction().unwrap_or(0.0),
                vec![
                    fill(
                        &fill(tr("Step {} of {}"), &step.to_string()),
                        &steps.to_string(),
                    ),
                    tr("You can keep using the computer.").to_owned(),
                ],
            ),
            None if self.downloading() => crate::common::progress_text(
                tr("Downloading the new version").to_owned(),
                0.0,
                vec![tr("Starting the download…").to_owned()],
            ),
            None => return None,
        };
        Some(
            settings::item_row(vec![state_icon("folder-download-symbolic", false), text])
                .spacing(space_s)
                .into(),
        )
    }

    /// Updates paused on an older version: said with the version, with the
    /// button that resumes them, and the download it starts when
    /// `with_progress` (Update shows it with the versions)
    fn paused_rows<'a>(
        &'a self,
        status: &'a Status,
        with_progress: bool,
        space_s: u16,
    ) -> Option<Vec<Element<'a, Message>>> {
        if status.channel()? != Channel::Pinned {
            return None;
        }
        let button = crate::common::admin_only(if self.downloading() {
            crate::style::button_at_work(tr("Resume updates"))
        } else {
            widget::button::standard(tr("Resume updates"))
                .on_press_maybe(
                    (self.busy.is_none() && !status.rollback_queued)
                        .then_some(Message::Early(false)),
                )
                .into()
        });
        let mut rows = vec![
            settings::item_row(vec![
                state_icon("media-playback-pause-symbolic", false),
                two_lines(
                    row_title(tr("Updates are paused")).into(),
                    tr("This system stays on this version, without updates.").to_owned(),
                ),
                button,
            ])
            .spacing(space_s)
            .into(),
        ];
        if with_progress
            && self.downloading()
            && let Some(row) = self.progress_row(space_s)
        {
            rows.push(row);
        }
        Some(rows)
    }
}

/// The bytes downloaded so far (None: not downloading)
fn downloaded(progress: Option<&Progress>) -> Option<u64> {
    match progress? {
        Progress::Download { done, .. } => Some(*done),
        Progress::Prepare { .. } => None,
    }
}

/// Rows in one section
fn section_of(rows: Vec<Element<'_, Message>>) -> Element<'_, Message> {
    rows.into_iter()
        .fold(settings::section(), |section, row| section.add(row))
        .into()
}

/// When the system last looked for an update: "Checked today at 14:05."
fn checked_text(checked: &crate::updates_checked::Checked) -> Option<String> {
    Some(match checked.days_ago {
        ..=0 => fill(tr("Checked today at {}."), &checked.time),
        1 => fill(tr("Checked yesterday at {}."), &checked.time),
        _ => fill(
            tr("Last checked on {}."),
            &crate::when::day(checked.month, checked.day)?,
        ),
    })
}

#[cfg(test)]
#[path = "updates_use_tests.rs"]
mod use_tests;
