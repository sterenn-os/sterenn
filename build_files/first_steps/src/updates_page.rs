// Update, the first tool of Control Center: the system version in one
// page, without jargon. It shows the current version, the one waiting for
// a restart and the previous one, and lets people check now (and download
// what the check found), go back,
// get new features early (the testing channel) or stay on an older week.
//
// Every change of version goes through /usr/libexec/sterenn-updates-helper
// (pkexec, an administrator's password). The versions on the disk are read
// by updates_status.rs. No notifications: the system updates by itself.

use crate::common::{Standing, ToastAsk, fill, row_title, standing_icon, state_icon, two_lines};
use crate::failure::{self, Card, CardAction, CardMessage, Failed, Failure, Outcome};
use crate::i18n::tr;
use crate::update_progress::{self, Progress};
use crate::updates_status::{
    Channel, Deployment, Status, Summary, read_status, shown_version, stable_tags,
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
pub use health::{TEXTS as HEALTH_TEXTS, alert as health_alert};
// The question before a restart
#[path = "updates_restart.rs"]
mod restart;
pub use restart::TEXTS as RESTART_TEXTS;
// Check now, and the version it found with its Download button
#[path = "updates_found.rs"]
mod found;
pub use found::TEXTS as FOUND_TEXTS;

use crate::system::UPDATES_HELPER as HELPER;
const RELEASES: &str = "https://github.com/sterenn-os/sterenn/releases";

/// Every text, for the translation check
pub const TEXTS: &[&str] = &[
    "Updates",
    "The one running now.",
    "A new version is ready",
    "Weekly updates, tested before they come out",
    "Daily updates, sooner but less tested",
    "dev channel: every change, for testers",
    "This system stays on this version: it does not update by itself.",
    "Check now",
    "Checking…",
    "You are up to date.",
    "Downloaded and checked. It takes effect at the next restart.",
    "Restart",
    "Go back to it",
    "Back to {} at the next restart",
    "Your files and your own settings stay as they are. Accounts, passwords and Wi-Fi networks changed since then go back to how they were. The version you leave will not be installed again: updates start again with the next one.",
    "Version {} is set aside",
    "Back to the version of {} at the next restart",
    "The version of {} is set aside",
    "The one before the last update.",
    "Accounts, passwords and Wi-Fi networks changed since then go back to how they were.",
    "You went back from it, so it will not be installed again. Updates start again with the next version.",
    "Get new features early",
    "Off (recommended): one tested update a week.\nOn: an update every day, sooner but less tested.",
    "You follow the dev channel, chosen in a terminal. Turn this off to go back to one tested update a week.",
    "Downloading the new version… This can take a few minutes.",
    "Read the system version",
    "Apps from COSMIC Store update by themselves too.",
    "What’s new",
    "Your computer is up to date",
    "Checked today at {}.",
    "Checked yesterday at {}.",
    "Last checked on {}.",
    "The latest changes, in a few lines.",
    "Read",
    "Your apps",
    "An older version",
    "Choose the stable version of a past week. The system then stays on it, without updates, until you resume them.",
    "Choose…",
    "Hide",
    "Stable version of {}",
    "Use this one",
    "No older version found.",
    "Updates are paused",
    "This system stays on this version. Resume them to get one tested update a week again.",
    "Resume updates",
    "No previous version",
    "This computer has only ever run this version.",
    "Takes effect at the next restart",
    "Downloaded and checked. You can restart now or later.",
    "You started the version of {}",
    "You started version {}",
    "Chosen at startup. At the next restart, the version of {} starts again.",
    "Chosen at startup. At the next restart, version {} starts again.",
    "Keep the version of {}",
    "Keep version {}",
    "It starts every time from now on. The version of {} is set aside: updates start again with the next one.",
    "It starts every time from now on. Version {} is set aside: updates start again with the next one.",
    "Keep it",
];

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
    /// Cancelling the Go back that waits for the restart
    Cancelling,
    /// Keeping the version chosen in the boot menu
    Keeping,
    /// Switching to an older stable version
    Pinning,
    /// Turning the automatic updates back on
    TurningOn,
}

/// A change asked from the page, which "Try again" runs again when it fails
#[derive(Clone, Debug, PartialEq)]
pub enum Job {
    Check,
    Download,
    /// Follow the testing channel (true) or the stable one
    Early(bool),
    Rollback,
    CancelRollback,
    Keep,
    Pin(String),
    /// Turn the automatic updates back on
    Automatic,
}

impl Job {
    fn busy(&self) -> Busy {
        match self {
            Job::Check => Busy::Checking,
            Job::Download => Busy::Downloading,
            Job::Early(early) => Busy::Switching(*early),
            Job::Rollback => Busy::RollingBack,
            Job::CancelRollback => Busy::Cancelling,
            Job::Keep => Busy::Keeping,
            Job::Pin(_) => Busy::Pinning,
            Job::Automatic => Busy::TurningOn,
        }
    }

    /// The button that started it, for the error card
    fn title(&self) -> &'static str {
        match self {
            Job::Check => tr("Check now"),
            Job::Download => tr("Download"),
            Job::Early(_) => tr("Get new features early"),
            Job::Rollback => tr("Go back to it"),
            Job::CancelRollback => tr("Cancel"),
            Job::Keep => tr("Keep it"),
            Job::Pin(_) => tr("Use this one"),
            Job::Automatic => tr("Turn them back on"),
        }
    }

    fn message(&self) -> Message {
        match self {
            Job::Check => Message::CheckNow,
            Job::Download => Message::Download,
            Job::Early(early) => Message::Early(*early),
            Job::Rollback => Message::Rollback,
            Job::CancelRollback => Message::CancelRollback,
            Job::Keep => Message::Keep,
            Job::Pin(tag) => Message::Pin(tag.clone()),
            Job::Automatic => Message::AutomaticOn,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Message {
    /// (boxed, as the status is large)
    Status(Box<Result<Status, String>>),
    CheckNow,
    Download,
    Rollback,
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
    AutomaticOn,
    /// End of a background command: what it was, and whether it worked
    /// (None: the password prompt was cancelled)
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
/// the update waiting for a restart; going back to the previous version;
/// the channel and the older versions, for experienced users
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
    Task::perform(
        async move {
            match &task {
                Job::Check => found::check().await,
                Job::Download => found::download().await,
                Job::Early(early) => {
                    helper(&["channel", if *early { "testing" } else { "stable" }]).await
                }
                Job::Rollback => helper(&["rollback"]).await,
                Job::CancelRollback => helper(&["cancel-rollback"]).await,
                Job::Keep => helper(&["keep"]).await,
                Job::Pin(tag) => helper(&["pin", tag]).await,
                Job::Automatic => helper(&["automatic", "on"]).await,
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

    /// What did not work, for the window's dialog (tools.rs)
    pub fn take_failed(&mut self) -> Option<Failed<Message>> {
        self.failed.take()
    }

    pub fn new() -> (Self, Task<Message>) {
        let page = Page {
            status: None,
            read_at: Instant::now(),
            busy: None,
            older: None,
            progress: update_progress::read(),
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
            Message::Rollback => return self.start(Job::Rollback),
            Message::CancelRollback => return self.start(Job::CancelRollback),
            Message::Keep => return self.start(Job::Keep),
            Message::Early(early) => return self.start(Job::Early(early)),
            Message::AutomaticOn => return self.start(Job::Automatic),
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
            Message::Older(Ok(tags)) => {
                if tags.is_empty() {
                    return self.toast("No older version found.");
                }
                self.older = Some(tags);
            }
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
                    // Cancelled at the password prompt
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
    /// when it is old, as the automatic updates may have changed it; the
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

    /// What Update's row says (None: not read yet)
    pub fn system(&self) -> Option<Result<Summary, String>> {
        Some(match self.status.as_ref()? {
            Ok(status) => Ok(Summary {
                paused: status.channel() == Some(Channel::Pinned),
                staged: status.staged.as_ref().map(|d| d.version.clone()),
                version: status.booted.version.clone(),
                health: status.health.clone(),
            }),
            Err(error) => Err(error.clone()),
        })
    }

    /// One part of the page (tools.rs gives it its title and frame)
    pub fn view(&self, part: Part) -> Element<'_, Message> {
        let cosmic_theme::Spacing {
            space_xxs, space_s, ..
        } = theme::spacing();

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
                    content = content.push(self.versions(status, space_xxs, space_s));
                    if let Some(rows) = self.paused_rows(status, false, space_xxs, space_s) {
                        content = content.push(section_of(rows));
                    }
                }
                Part::Rollback => content = content.push(self.rollback(status, space_s)),
                // (under the window's own row: advanced())
                Part::Advanced => {}
            },
        }
        content.into()
    }

    /// For experienced users' first sections: `first` (the window's own
    /// row, "Show technical details") alone, then under Updates the
    /// channel switch, or the paused updates, and an older version
    pub fn advanced<'a, M: Clone + 'static>(
        &'a self,
        first: Element<'a, M>,
        wrap: fn(Message) -> M,
    ) -> Element<'a, M> {
        let cosmic_theme::Spacing {
            space_xxs, space_s, ..
        } = theme::spacing();
        let column = widget::column::with_capacity(2)
            .spacing(space_s)
            .push(settings::section().add(first));
        match &self.status {
            Some(Ok(status)) => {
                let channel = self.channel_rows(status, space_xxs, space_s);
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
        status
            .previous
            .as_ref()
            .map(|previous| previous.version.as_str())
    }
}

impl Page {
    /// Current version, update waiting for a restart, previous version
    fn versions<'a>(
        &'a self,
        status: &'a Status,
        space_xxs: u16,
        space_s: u16,
    ) -> Element<'a, Message> {
        let idle = self.busy.is_none();
        let mut section = settings::section();

        let channel_text = match status.booted.channel() {
            Some(Channel::Stable) => tr("Weekly updates, tested before they come out"),
            Some(Channel::Testing) => tr("Daily updates, sooner but less tested"),
            Some(Channel::Dev) => tr("dev channel: every change, for testers"),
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
        // Nothing to wait for: said in words, with the version's day and
        // the last check, rather than with the version's number
        let up_to_date = status.staged.is_none()
            && status.new_version().is_none()
            && !status.rollback_queued
            && self.progress.is_none()
            && matches!(
                status.booted.channel(),
                Some(Channel::Stable | Channel::Testing | Channel::Dev)
            );
        if up_to_date {
            section = section.add(self.health_row(status, channel_text, check, space_s));
        } else {
            // Updates off or failing first, then what waits, then the
            // version running
            if let Some(row) = self.warning_row(status, space_s) {
                section = section.add(row);
            }
            if self.progress.is_none()
                && let Some(row) = self.found_row(status, space_s)
            {
                section = section.add(row);
            }
            if let Some(row) = self.progress_row(space_xxs, space_s) {
                section = section.add(row);
            }
            if status.rollback_queued {
                section = section.extend(self.queued_rows(status, space_s));
            } else if let Some(staged) = &status.staged {
                section = section.add(
                    settings::item_row(vec![
                        state_icon("software-update-available-symbolic", true),
                        two_lines(
                            row_title(tr("A new version is ready")).into(),
                            format!(
                                "{}. {}",
                                crate::when::version_full(&staged.version),
                                tr("Downloaded and checked. It takes effect at the next restart.")
                            ),
                        ),
                        widget::button::suggested(tr("Restart"))
                            .on_press(Message::Restart)
                            .into(),
                    ])
                    .spacing(space_s),
                );
            }
            let channel_text = channel_text.trim_end_matches('.');
            section = section.add(
                settings::item_row(vec![
                    state_icon("computer-symbolic", false),
                    two_lines(
                        row_title(crate::when::version_full(&status.booted.version)).into(),
                        format!("{} {channel_text}.", tr("The one running now.")),
                    ),
                    check,
                ])
                .spacing(space_s),
            );
        }

        // What changed, and the apps, which update on their own
        section
            .add(
                settings::item_row(vec![
                    state_icon("starred-symbolic", false),
                    two_lines(
                        row_title(tr("What’s new")).into(),
                        tr("The latest changes, in a few lines.").to_owned(),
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
                    two_lines(
                        row_title(tr("Your apps")).into(),
                        tr("Apps from COSMIC Store update by themselves too.").to_owned(),
                    ),
                ])
                .spacing(space_s),
            )
            .into()
    }

    /// The download under way, with its progress bar (None: no download)
    fn progress_row<'a>(&'a self, space_xxs: u16, space_s: u16) -> Option<Element<'a, Message>> {
        let progress = self.progress.as_ref()?;
        Some(
            settings::item_row(vec![
                state_icon("folder-download-symbolic", false),
                widget::column::with_capacity(2)
                    .spacing(space_xxs)
                    .width(Length::Fill)
                    .push(row_title(progress.text()))
                    .push(match progress.fraction() {
                        Some(fraction) => widget::progress_bar::determinate_linear(fraction)
                            .width(Length::Fill)
                            .into(),
                        None => Element::from(
                            widget::progress_bar::indeterminate_linear().width(Length::Fill),
                        ),
                    })
                    .into(),
            ])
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
        space_xxs: u16,
        space_s: u16,
    ) -> Option<Vec<Element<'a, Message>>> {
        if status.channel()? != Channel::Pinned {
            return None;
        }
        let button: Element<'a, Message> = if self.downloading() {
            widget::progress_bar::indeterminate_circular().into()
        } else {
            crate::common::admin_only(
                widget::button::standard(tr("Resume updates"))
                    .on_press_maybe(
                        (self.busy.is_none() && !status.rollback_queued)
                            .then_some(Message::Early(false)),
                    )
                    .into(),
            )
        };
        let mut rows = vec![
            settings::item_row(vec![
                state_icon("media-playback-pause-symbolic", false),
                two_lines(
                    row_title(tr("Updates are paused")).into(),
                    tr("This system stays on this version. Resume them to get one tested update a week again.").to_owned(),
                ),
                button,
            ])
            .spacing(space_s)
            .into(),
        ];
        if with_progress
            && self.downloading()
            && let Some(row) = self.progress_row(space_xxs, space_s)
        {
            rows.push(row);
        }
        Some(rows)
    }

    /// The "Get new features early" switch (stable or testing), for systems
    /// that follow a channel
    fn channel_rows<'a>(
        &'a self,
        status: &'a Status,
        space_xxs: u16,
        space_s: u16,
    ) -> Option<Vec<Element<'a, Message>>> {
        let channel = status.channel()?;
        if channel == Channel::Pinned {
            return self.paused_rows(status, true, space_xxs, space_s);
        }
        let caption = if self.downloading() {
            // With the progress bar under it, once the download starts
            tr("Downloading the new version… This can take a few minutes.")
        } else if channel == Channel::Dev {
            tr(
                "You follow the dev channel, chosen in a terminal. Turn this off to go back to one tested update a week.",
            )
        } else {
            tr(
                "Off (recommended): one tested update a week.\nOn: an update every day, sooner but less tested.",
            )
        };
        // Where it was put, while the change is made
        let on = match self.busy {
            Some(Busy::Switching(early)) => early,
            _ => channel != Channel::Stable,
        };
        let can_flip = self.busy.is_none() && !status.rollback_queued;
        let toggler = widget::toggler(on);
        let toggler = if can_flip {
            toggler.on_toggle(Message::Early)
        } else {
            toggler
        };
        let mut rows = vec![crate::common::switch_row(
            settings::item_row(vec![
                state_icon("applications-science-symbolic", false),
                two_lines(
                    row_title(tr("Get new features early")).into(),
                    caption.to_owned(),
                ),
                crate::common::admin_only(toggler.into()),
            ])
            .spacing(space_s),
            tr("Get new features early"),
            can_flip.then_some(Message::Early(!on)),
        )];
        if self.downloading() {
            if let Some(row) = self.progress_row(space_xxs, space_s) {
                rows.push(row);
            }
        } else if let Some(staged) = status.staged.as_ref()
            && !status.rollback_queued
            && staged.channel() != status.booted.channel()
        {
            // The other channel's version, downloaded: the switch shows
            // where the next restart goes
            rows.push(
                settings::item_row(vec![
                    state_icon("system-reboot-symbolic", false),
                    two_lines(
                        row_title(tr("Takes effect at the next restart")).into(),
                        format!(
                            "{}. {}",
                            crate::when::version_full(&staged.version),
                            tr("Downloaded and checked. You can restart now or later.")
                        ),
                    ),
                    widget::button::suggested(tr("Restart"))
                        .on_press(Message::Restart)
                        .into(),
                ])
                .spacing(space_s)
                .into(),
            );
        }
        Some(rows)
    }
}

impl Page {
    /// "An older version": the stable versions of past weeks, listed once
    /// "Choose…" is clicked (the previous version above is the one put
    /// forward)
    fn older_rows<'a>(
        &'a self,
        status: &'a Status,
        space_s: u16,
    ) -> Option<Vec<Element<'a, Message>>> {
        status.channel()?;
        let available = self.busy.is_none() && !status.rollback_queued;
        let current = status.staged.as_ref().unwrap_or(&status.booted).tag();
        let mut rows = vec![
            settings::item_row(vec![
                state_icon("document-open-recent-symbolic", false),
                two_lines(
                    row_title(tr("An older version")).into(),
                    tr("Choose the stable version of a past week. The system then stays on it, without updates, until you resume them.").to_owned(),
                ),
                widget::button::standard(tr(if self.older.is_some() { "Hide" } else { "Choose…" }))
                    .on_press_maybe(available.then_some(Message::ShowOlder))
                    .into(),
            ])
            .spacing(space_s)
            .into(),
        ];
        let tags = self.older.as_deref().unwrap_or_default();
        for tag in tags.iter().filter(|tag| Some(tag.as_str()) != current) {
            rows.push(
                settings::item_row(vec![
                    // In line with the title above, its symbol's place kept
                    widget::space::horizontal().width(24).into(),
                    row_title(fill(tr("Stable version of {}"), &date(tag)))
                        .width(Length::Fill)
                        .into(),
                    crate::common::admin_only(
                        widget::button::standard(tr("Use this one"))
                            .on_press_maybe(available.then(|| Message::Pin(tag.clone())))
                            .into(),
                    ),
                ])
                .spacing(space_s)
                .into(),
            );
        }
        Some(rows)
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

/// "stable-20261119" as a date in the session language
fn date(tag: &str) -> String {
    let digits = tag.trim_start_matches("stable-");
    let day = (digits.len() == 8 && digits.bytes().all(|b| b.is_ascii_digit()))
        .then(|| crate::when::day(digits[4..6].parse().ok()?, digits[6..].parse().ok()?))
        .flatten();
    day.unwrap_or_else(|| tag.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is not a date stays as it is (never a cut in the middle of it)
    #[test]
    fn writes_a_tag_as_a_date() {
        if crate::i18n::language().is_none() {
            assert_eq!(date("stable-20261119"), "November 19");
        }
        assert_eq!(date("stable"), "stable");
        assert_eq!(date("stable-2026"), "stable-2026");
        assert_eq!(date("stable-2026x119"), "stable-2026x119");
        assert_eq!(date("stable-20261319"), "stable-20261319");
    }
}
