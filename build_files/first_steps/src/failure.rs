// When a change made by a button does not work: a card in a dialog over the
// window, until it is answered (a toast goes away before it is read). It
// says what did not work and why, in plain words, and what to do: retry,
// open the network settings or report the problem. The same in the tours,
// Control Center and Parental controls: a failure is never silent, and
// never shown another way.
//
// The cause is guessed from what the command wrote on its error output and
// from the state of the computer (no network, a full disk, a server that
// does not answer). A program started from a button is watched a moment:
// one that ends at once with an error is a failure too.

use crate::after_close;
use crate::i18n::{tr, without_context};
use crate::process::{spawn, spawn_with};
use crate::system;
use crate::units::size;
use cosmic::iced::core::text::Wrapping;
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, text};
use cosmic::{Apply, Element, theme};
use std::path::Path;
use std::process::{ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// The bug report (sterenn-report-bug), from this card and from Help
pub const REPORT: &str = "/usr/libexec/sterenn-report-bug";
/// Lines of the error output kept for the details and the report
const DETAIL_LINES: usize = 12;

pub const TEXTS: &[&str] = &[
    "“{}” did not work",
    "No internet connection. Connect to a network, then try again. Nothing was changed.",
    "The disk is full ({} free). Free up space with Control Center, then try again.",
    "The server does not answer. Try again in a few minutes.",
    "Something unexpected went wrong. Nothing was changed.",
    NOT_INSTALLED,
    "Try again",
    "Network settings",
    "Report the problem",
    "Technical details",
    REPORT_NOTE,
    "Open the report",
    "Cancel",
    "Close",
];

/// The first apps of a new computer come while the person already uses it
const NOT_INSTALLED: &str = "This app is not installed yet. On a new computer, it comes by itself in a few minutes, once online. Otherwise, Repair in Control Center puts it back.";

/// The texts above that speak to the person, as a window that says du / tu
/// says them where its catalog says Sie / vous elsewhere (Explorer's
/// missions, in the tour's catalog): entries of their own
pub const FAMILIAR_TEXTS: &[&str] = &[
    "familiar|No internet connection. Connect to a network, then try again. Nothing was changed.",
    "familiar|The disk is full ({} free). Free up space with Control Center, then try again.",
    "familiar|The server does not answer. Try again in a few minutes.",
    "familiar|The report opens in your browser, filled in: the Sterenn OS version, the hardware and this error. No files or personal data. You read it before sending it. Write in your own language. Sending needs a GitHub account.",
];

static FAMILIAR: AtomicBool = AtomicBool::new(false);

/// For a window that says du / tu: the cards take FAMILIAR_TEXTS
pub fn speak_familiarly() {
    FAMILIAR.store(true, Ordering::Relaxed);
}

/// A text of the card in the session language, in the window's form
fn said(text: &'static str) -> &'static str {
    let familiar = FAMILIAR
        .load(Ordering::Relaxed)
        .then(|| {
            FAMILIAR_TEXTS
                .iter()
                .find(|familiar| without_context(familiar) == text)
        })
        .flatten();
    tr(familiar.copied().unwrap_or(text))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cause {
    Offline,
    /// With the free space read when it failed, so the card never asks again
    DiskFull(Option<u64>),
    Server,
    Other,
    /// Known, and told in the page's own words (`known`): a file still open
    /// on a disk, a site that does not answer
    Known(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    pub cause: Cause,
    /// The last lines of the error output, and the command's exit status
    pub details: String,
}

impl Failure {
    /// What went wrong and what to do, in words
    pub fn reason(&self) -> String {
        match &self.cause {
            Cause::Known(reason) => reason.clone(),
            Cause::Offline => said(
                "No internet connection. Connect to a network, then try again. Nothing was changed.",
            )
            .to_owned(),
            Cause::DiskFull(free) => said(
                "The disk is full ({} free). Free up space with Control Center, then try again.",
            )
            .replacen("{}", &free.map(size).unwrap_or_default(), 1),
            Cause::Server => said("The server does not answer. Try again in a few minutes.").to_owned(),
            Cause::Other => tr("Something unexpected went wrong. Nothing was changed.").to_owned(),
        }
    }
}

/// What a page hands to its window when a change did not work (the window
/// shows the card): what it was, why, and the page's message that tries
/// again
#[derive(Clone, Debug)]
pub struct Failed<M> {
    /// What did not work: the words of its button or of its row, translated
    pub title: String,
    pub failure: Failure,
    pub retry: M,
}

impl<M> Failed<M> {
    pub fn new(title: impl Into<String>, failure: Failure, retry: M) -> Self {
        Failed {
            title: title.into(),
            failure,
            retry,
        }
    }

    /// The same for the window, whose message carries the page's
    pub fn map<N>(self, wrap: impl FnOnce(M) -> N) -> Failed<N> {
        Failed {
            title: self.title,
            failure: self.failure,
            retry: wrap(self.retry),
        }
    }
}

/// What a command gave: done, canceled (the password prompt dismissed, or
/// the password wrong three times: pkexec's 126 and 127), or a failure
pub type Outcome = Option<Result<(), Failure>>;

/// The same with what the command printed
pub type Printed = Option<Result<Vec<u8>, Failure>>;

/// True when pkexec's exit code and error output say that the password
/// prompt was dismissed or the password refused. The same codes also come
/// from a shell that did not find a command (127) or could not run it
/// (126), or from pkexec without a password prompt to show: those are
/// failures, with their message. An error output left empty is a script
/// that hid pkexec's own message: canceled.
pub fn cancelled(code: Option<i32>, error: &str) -> bool {
    matches!(code, Some(126 | 127))
        && (error.trim().is_empty()
            || error.contains("Request dismissed")
            || error.contains("Not authorized"))
}

/// Runs a command in the background and keeps what it said on failure.
/// `input` goes to its standard input when given.
pub async fn run(program: &str, args: Vec<String>, input: Option<String>) -> Outcome {
    output(program, args, input, false)
        .await
        .map(|result| result.map(drop))
}

/// The same, with what the command printed when it worked (`keep`)
pub async fn output(
    program: &str,
    args: Vec<String>,
    input: Option<String>,
    keep: bool,
) -> Printed {
    let mut command = tokio::process::Command::from(crate::host::program(program));
    let printed = if keep { Stdio::piped() } else { Stdio::null() };
    command.args(&args).stdout(printed);
    match after_close::output(command, input).await {
        Ok(output) => {
            let outcome = outcome(program, output.status, &output.stderr);
            if let Some(Err(_)) = &outcome {
                let said = String::from_utf8_lossy(&output.stderr);
                eprintln!("{program} {args:?}: {}\n{said}", output.status);
            }
            outcome.map(|result| result.map(|()| output.stdout))
        }
        Err(error) => {
            eprintln!("{program}: {error}");
            Some(Err(failure(&format!("{program}: {error}"))))
        }
    }
}

/// How a program ended, from its status and what it said on its error output
pub(crate) fn outcome(program: &str, status: ExitStatus, said: &[u8]) -> Outcome {
    let error = String::from_utf8_lossy(said);
    if status.success() {
        return Some(Ok(()));
    }
    // pkexec, or a script that ran it and passed its exit code on
    if cancelled(status.code(), &error) {
        return None;
    }
    Some(Err(failure(&format!("{error}\n{program}: {status}"))))
}

/// How long a program that was started is watched: one that is not
/// installed, or that cannot open its window, ends with an error well before
const LAUNCH_WATCH: Duration = Duration::from_secs(2);

/// Starts a program that keeps running (another app, the browser) and tells
/// only when that did not work: the program could not be started, or it
/// ended with an error right away (an app that is not installed, no
/// browser). None when it runs, or ended well.
pub async fn started(program: &str, args: Vec<String>) -> Option<Failure> {
    started_within(program, args, LAUNCH_WATCH).await
}

async fn started_within(program: &str, args: Vec<String>, watch: Duration) -> Option<Failure> {
    // What it says on its error output goes to a file, not to a pipe: the
    // program outlives this window, and a pipe that nobody reads any more
    // would stop it at its next message
    let log = launch_log();
    let mut command = tokio::process::Command::from(crate::host::program(program));
    command.args(&args).stdin(Stdio::null());
    if let Some(file) = log.as_ref().and_then(|(_, file)| file.try_clone().ok()) {
        command.stderr(file);
    }
    let path = log.as_ref().map(|(path, _)| path.as_path());
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            log_said(path);
            eprintln!("Could not start {program}: {error}");
            return Some(local(&format!("{program}: {error}")));
        }
    };
    let ended = tokio::time::timeout(watch, child.wait()).await;
    let said = log_said(path).unwrap_or_default();
    let said = String::from_utf8_lossy(&said);
    match ended {
        // Still running: it works. Waited for aside, so that it does not
        // stay in the process list as a zombie once it ends
        Err(_) => {
            tokio::spawn(async move {
                let _ = child.wait().await;
            });
            None
        }
        Ok(Ok(status)) if status.success() => None,
        Ok(Ok(status)) => {
            eprintln!("{program} {args:?}: {status}\n{said}");
            let mut failure = local(&format!("{said}\n{program}: {status}"));
            if let [run, app, ..] = args.as_slice()
                && (program, run.as_str()) == ("flatpak", "run")
                && !system::app_installed(app)
                && system::preinstall_apps().contains(app)
            {
                failure.cause = Cause::Known(tr(NOT_INSTALLED).to_owned());
            }
            Some(failure)
        }
        Ok(Err(error)) => {
            eprintln!("{program}: {error}");
            Some(local(&format!("{program}: {error}")))
        }
    }
}

/// A file of its own for what a started program says (the cache folder: a
/// talkative program must not fill the memory that holds /tmp)
pub(crate) fn launch_log() -> Option<(std::path::PathBuf, std::fs::File)> {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let dir = std::env::var_os("XDG_CACHE_HOME")
        .map(std::path::PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| Some(std::path::PathBuf::from(std::env::var_os("HOME")?).join(".cache")))?
        .join("sterenn");
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join(format!(
        "started-{}-{}.log",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let file = std::fs::File::create(&path).ok()?;
    Some((path, file))
}

/// What the program said there. It keeps the file it writes to, whose name
/// goes
pub(crate) fn log_said(log: Option<&Path>) -> Option<Vec<u8>> {
    let said = std::fs::read(log?).ok();
    let _ = std::fs::remove_file(log?);
    said
}

/// Starts a program from a button (`started`), in the background. The page
/// hears back only when it did not work, with what its card needs (`title`:
/// the button's words, `retry`: the button's message) in its message
/// `failed`: each message draws the whole window again, so nothing is sent
/// for a program that started. A double click starts it once.
pub fn launch<M: Send + 'static>(
    program: &str,
    args: &[&str],
    title: impl Into<String>,
    retry: M,
    failed: fn(Box<Failed<M>>) -> M,
) -> cosmic::app::Task<M> {
    launch_within(LAUNCH_WATCH, program, args, title, retry, failed)
}

/// `launch`, for a program that can take longer to say that it does not work
pub fn launch_within<M: Send + 'static>(
    watch: Duration,
    program: &str,
    args: &[&str],
    title: impl Into<String>,
    retry: M,
    failed: fn(Box<Failed<M>>) -> M,
) -> cosmic::app::Task<M> {
    let Some(did_not_start) = crate::process::once(program, args) else {
        return cosmic::iced::Task::none();
    };
    let program = program.to_owned();
    let args: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
    let title = title.into();
    cosmic::iced::Task::future(async move {
        let failure = started_within(&program, args, watch).await?;
        did_not_start.store(true, Ordering::Relaxed);
        let failed = failed(Box::new(Failed::new(title, failure, retry)));
        Some(cosmic::Action::App(failed))
    })
    .and_then(cosmic::iced::Task::done)
}

/// The last lines of an error output, and why it most likely failed
pub fn failure(error: &str) -> Failure {
    let cause = cause(error, crate::network::online(), free_space());
    Failure {
        cause,
        details: details(error),
    }
}

/// The same for what needs no network (a setting written, a program
/// started, the system asked something): never blamed on the connection
pub fn local(error: &str) -> Failure {
    let cause = cause(error, None, free_space());
    Failure {
        cause: if matches!(cause, Cause::DiskFull(_)) {
            cause
        } else {
            Cause::Other
        },
        details: details(error),
    }
}

/// A failure whose reason is known and told as it is (translated, in
/// sentences): not a bug to report
pub fn known(reason: String) -> Failure {
    Failure {
        cause: Cause::Known(reason),
        details: String::new(),
    }
}

fn details(error: &str) -> String {
    let lines: Vec<&str> = error
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    lines[lines.len().saturating_sub(DETAIL_LINES)..].join("\n")
}

fn cause(error: &str, online: Option<bool>, free: Option<u64>) -> Cause {
    let error = error.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| error.contains(word));
    if has(&["no space left", "not enough disk space", "disk quota"])
        || free.is_some_and(|free| free < 300_000_000)
    {
        Cause::DiskFull(free)
    } else if online == Some(false)
        || has(&[
            "could not resolve",
            "temporary failure in name resolution",
            "network is unreachable",
            "name or service not known",
            "no route to host",
        ])
    {
        Cause::Offline
    } else if has(&[
        "timed out",
        "timeout",
        "503",
        "502",
        "504",
        "500 internal",
        "service unavailable",
        "connection refused",
        "connection reset",
    ]) {
        Cause::Server
    } else {
        Cause::Other
    }
}

/// Free space where apps and the system's data are (/var)
fn free_space() -> Option<u64> {
    let output = std::process::Command::new("df")
        .args(["--output=avail", "-B1", "/var"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .nth(1)?
        .trim()
        .parse()
        .ok()
}

/// What "Report the problem" says before it opens the report
const REPORT_NOTE: &str = "The report opens in your browser, filled in: the Sterenn OS version, the hardware and this error. No files or personal data. You read it before sending it. Write in your own language. Sending needs a GitHub account.";

#[derive(Clone, Debug)]
pub enum CardMessage {
    Retry,
    Network,
    /// Report the problem: first what the report holds, then open it
    Report,
    ReportOpen,
    ReportCancel,
    Details,
    Close,
}

/// A failure shown to the person, and what they opened in its card
#[derive(Clone, Debug)]
pub struct Card<J> {
    /// What did not work: the button's row title, translated
    title: String,
    failure: Failure,
    /// What "Try again" runs again
    pub job: J,
    reporting: bool,
    details: bool,
}

impl<M: Clone> From<Failed<M>> for Card<M> {
    fn from(failed: Failed<M>) -> Self {
        Card::new(&failed.title, failed.failure, failed.retry)
    }
}

/// What the page does after a message of the card
pub enum CardAction<J> {
    None,
    Retry(J),
    Close,
}

/// The same step back for a window's cards, the first one being shown
pub fn step_back<J: Clone>(cards: &mut Vec<Card<J>>) {
    if let Some(CardAction::Close) = cards.first_mut().map(Card::back) {
        cards.remove(0);
    }
}

impl<J: Clone> Card<J> {
    pub fn new(title: &str, failure: Failure, job: J) -> Self {
        // (in the journal too: the tests of the whole system look for it, in
        // each window that opens. Nothing of what the card says: it can name
        // a file or a site, and administrators read every account's journal)
        eprintln!("An error card shows");
        Card {
            title: title.to_owned(),
            failure,
            job,
            reporting: false,
            details: false,
        }
    }

    pub fn update(&mut self, message: CardMessage) -> CardAction<J> {
        match message {
            CardMessage::Retry => return CardAction::Retry(self.job.clone()),
            CardMessage::Network => spawn("cosmic-settings", &["network"]),
            CardMessage::Report => self.reporting = true,
            CardMessage::ReportCancel => self.reporting = false,
            CardMessage::ReportOpen => {
                self.reporting = false;
                let error = format!("{}\n{}", self.title, self.failure.details);
                spawn_with(REPORT, &["open"], Some(("STERENN_REPORT_ERROR", &error)));
            }
            CardMessage::Details => self.details = !self.details,
            CardMessage::Close => return CardAction::Close,
        }
        CardAction::None
    }

    /// Escape, or a step back: what the second button does
    pub fn back(&mut self) -> CardAction<J> {
        self.update(if self.reporting {
            CardMessage::ReportCancel
        } else {
            CardMessage::Close
        })
    }

    /// The card, as a dialog over the window: the reason, Try again and
    /// Close, the network settings or the report as a third button, and
    /// the technical details under a button
    pub fn dialog<'a, M: Clone + 'static>(
        &'a self,
        map: impl Fn(CardMessage) -> M + 'a,
    ) -> Element<'a, M> {
        let dialog = widget::dialog()
            .title(tr("“{}” did not work").replacen("{}", &self.title, 1))
            .body(self.failure.reason());
        if self.reporting {
            return dialog
                .control(text::body(said(REPORT_NOTE)).wrapping(Wrapping::Word))
                .primary_action(
                    widget::button::suggested(tr("Open the report"))
                        .on_press(map(CardMessage::ReportOpen)),
                )
                .secondary_action(
                    widget::button::standard(tr("Cancel")).on_press(map(CardMessage::ReportCancel)),
                )
                .into();
        }
        let mut dialog = dialog
            .primary_action(
                widget::button::suggested(tr("Try again")).on_press(map(CardMessage::Retry)),
            )
            .secondary_action(
                widget::button::standard(tr("Close")).on_press(map(CardMessage::Close)),
            );
        match self.failure.cause {
            Cause::Offline => {
                dialog = dialog.tertiary_action(
                    widget::button::text(tr("Network settings"))
                        .on_press(map(CardMessage::Network)),
                );
            }
            // A full disk, or a reason that is known, is not a bug
            Cause::Other | Cause::Server => {
                dialog = dialog.tertiary_action(
                    widget::button::text(tr("Report the problem"))
                        .on_press(map(CardMessage::Report)),
                );
            }
            Cause::DiskFull(_) | Cause::Known(_) => {}
        }
        if !self.failure.details.is_empty() {
            let mut details = widget::column::with_capacity(2)
                .spacing(theme::spacing().space_xxs)
                .push(
                    widget::button::standard(tr("Technical details"))
                        .trailing_icon(crate::style::symbol_handle(
                            if self.details {
                                "go-up-symbolic"
                            } else {
                                "go-down-symbolic"
                            },
                            0,
                        ))
                        .on_press(map(CardMessage::Details)),
                );
            if self.details {
                details = details.push(
                    text::monotext(self.failure.details.as_str())
                        .size(12)
                        .wrapping(Wrapping::WordOrGlyph),
                );
            }
            dialog = dialog.control(details);
        }
        dialog.into()
    }

    /// The card in a page, as its content (nothing else to show: Update,
    /// when the system version cannot be read), so without Close: the
    /// icon, then the title with the technical details at its end, the
    /// reason and the buttons
    pub fn view<'a, M: Clone + 'static>(
        &'a self,
        map: impl Fn(CardMessage) -> M + 'a,
    ) -> Element<'a, M> {
        let space = theme::spacing();
        let reason = self.failure.reason();
        let icon = crate::style::symbol("dialog-warning-symbolic", 24)
            .apply(widget::container)
            .class(theme::Container::custom(|theme| {
                cosmic::iced::widget::container::Style {
                    icon_color: Some(theme.cosmic().warning_color().into()),
                    ..Default::default()
                }
            }));
        let mut buttons = widget::row::with_capacity(3)
            .spacing(space.space_xs)
            .align_y(Alignment::Center)
            .push(widget::button::suggested(tr("Try again")).on_press(map(CardMessage::Retry)));
        if self.failure.cause == Cause::Offline {
            buttons = buttons.push(
                widget::button::standard(tr("Network settings"))
                    .on_press(map(CardMessage::Network)),
            );
        }
        // A full disk or no network is not a bug
        if matches!(self.failure.cause, Cause::Other | Cause::Server) {
            buttons = buttons.push(
                widget::button::standard(tr("Report the problem"))
                    .on_press(map(CardMessage::Report)),
            );
        }
        let mut title = widget::row::with_capacity(2)
            .spacing(space.space_xs)
            .align_y(Alignment::Center)
            .push(
                text::heading(tr("“{}” did not work").replacen("{}", &self.title, 1))
                    .wrapping(Wrapping::Word)
                    .width(Length::Fill),
            );
        if !self.failure.details.is_empty() {
            title = title.push(
                widget::button::standard(tr("Technical details"))
                    .trailing_icon(crate::style::symbol_handle(
                        if self.details {
                            "go-up-symbolic"
                        } else {
                            "go-down-symbolic"
                        },
                        0,
                    ))
                    .on_press(map(CardMessage::Details)),
            );
        }
        let mut column = widget::column::with_capacity(5)
            .spacing(space.space_xxs)
            .width(Length::Fill)
            .push(title)
            .push(text::body(reason).wrapping(Wrapping::Word));
        if self.reporting {
            column = column.push(
                widget::column::with_capacity(2)
                    .spacing(space.space_xs)
                    .push(crate::style::caption(said(REPORT_NOTE)).wrapping(Wrapping::Word))
                    .push(
                        widget::row::with_capacity(3)
                            .spacing(space.space_xs)
                            .push(widget::space::horizontal())
                            .push(
                                widget::button::standard(tr("Cancel"))
                                    .on_press(map(CardMessage::ReportCancel)),
                            )
                            .push(
                                widget::button::suggested(tr("Open the report"))
                                    .on_press(map(CardMessage::ReportOpen)),
                            ),
                    )
                    .apply(widget::container)
                    .padding(space.space_s)
                    .class(theme::Container::Card),
            );
        } else {
            column = column.push(buttons);
        }
        if self.details && !self.failure.details.is_empty() {
            column = column.push(
                text::monotext(self.failure.details.as_str())
                    .size(12)
                    .wrapping(Wrapping::WordOrGlyph),
            );
        }
        let column = widget::row::with_capacity(2)
            .spacing(space.space_s)
            .push(widget::container(icon).padding([4, 0, 0, 0]))
            .push(column);
        column
            .padding(space.space_s)
            .width(Length::Fill)
            .apply(widget::container)
            .class(theme::Container::custom(|theme| {
                let cosmic = theme.cosmic();
                let warning: cosmic::iced::Color = cosmic.warning_color().into();
                cosmic::iced::widget::container::Style {
                    background: Some(cosmic::iced::Color { a: 0.12, ..warning }.into()),
                    border: cosmic::iced::Border {
                        color: cosmic::iced::Color { a: 0.5, ..warning },
                        width: 1.0,
                        radius: cosmic.corner_radii.radius_s.into(),
                    },
                    ..Default::default()
                }
            }))
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn causes() {
        let flathub =
            "error: Unable to load summary from remote flathub: Could not resolve hostname";
        assert_eq!(cause(flathub, None, None), Cause::Offline);
        assert_eq!(cause("anything", Some(false), None), Cause::Offline);
        assert_eq!(
            cause("write: No space left on device", Some(true), None),
            Cause::DiskFull(None)
        );
        assert_eq!(
            cause("anything", Some(true), Some(100_000_000)),
            Cause::DiskFull(Some(100_000_000))
        );
        assert_eq!(
            cause("HTTP 503 Service Unavailable", Some(true), None),
            Cause::Server
        );
        assert_eq!(
            cause("exit status: 1", Some(true), Some(50_000_000_000)),
            Cause::Other
        );
    }

    /// From the report's question, back to what did not work, then out
    #[test]
    fn one_step_back_at_a_time() {
        let failed = |job| Card::new("Restart", local("exit status: 1"), job);
        let mut cards = vec![failed(1), failed(2)];
        cards[0].update(CardMessage::Report);
        step_back(&mut cards);
        assert!(!cards[0].reporting && cards[0].job == 1);
        step_back(&mut cards);
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].job, 2);
        step_back(&mut cards);
        step_back(&mut cards);
        assert!(cards.is_empty());
    }

    #[test]
    fn cancelled_only_by_the_password_prompt() {
        let dismissed = "Error executing command as another user: Request dismissed\n";
        assert!(cancelled(Some(126), dismissed));
        let refused = "Error executing command as another user: Not authorized\n\nThis incident has been reported.\n";
        assert!(cancelled(Some(127), refused));
        assert!(cancelled(Some(126), ""));
        // The helper failed: its message is shown
        assert!(!cancelled(
            Some(127),
            "/usr/libexec/sterenn-updates-helper: line 40: jq: command not found\n"
        ));
        assert!(!cancelled(
            Some(127),
            "Error executing command as another user: No authentication agent found.\n"
        ));
        assert!(!cancelled(Some(1), refused));
        assert!(!cancelled(None, ""));
    }

    fn wait<T>(future: impl std::future::Future<Output = T>) -> T {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(future)
    }

    /// A program started from a button: nothing to say when it runs or
    /// ended well, a failure with what it said when it is not there or
    /// ended with an error right away
    #[test]
    fn started_programs() {
        let short = Duration::from_millis(200);
        let args = |args: &[&str]| args.iter().map(|arg| (*arg).to_owned()).collect();
        wait(async {
            assert_eq!(started_within("true", Vec::new(), short).await, None);
            // Still running after the watch: it works
            assert_eq!(started_within("sleep", args(&["2"]), short).await, None);
            let missing = started_within("/usr/bin/sterenn-not-there", Vec::new(), short)
                .await
                .expect("a program that is not there is a failure");
            assert!(missing.details.contains("/usr/bin/sterenn-not-there"));
            let failed =
                started_within("sh", args(&["-c", "echo not installed >&2; exit 3"]), short)
                    .await
                    .expect("a program that ends with an error is a failure");
            assert!(
                failed.details.contains("not installed"),
                "{}",
                failed.details
            );
            assert!(
                failed.details.contains("exit status: 3"),
                "{}",
                failed.details
            );
        });
    }

    /// The familiar texts are the card's own, with their context
    #[test]
    fn familiar_texts_are_the_card_s() {
        for familiar in FAMILIAR_TEXTS {
            assert!(familiar.starts_with("familiar|"));
            assert!(TEXTS.contains(&without_context(familiar)), "{familiar}");
        }
        // (no window speaks familiarly in the tests: the usual texts)
        assert_eq!(said("Close"), "Close");
    }

    /// What needs no network is never blamed on the connection or on a
    /// server, whatever the error says
    #[test]
    fn local_failures_never_blame_the_network() {
        for error in [
            "Could not resolve host",
            "connection timed out",
            "503 Service Unavailable",
            "Permission denied (os error 13)",
        ] {
            let failure = local(error);
            assert!(
                matches!(failure.cause, Cause::Other | Cause::DiskFull(_)),
                "{error}: {:?}",
                failure.cause
            );
            assert_eq!(failure.details, error);
        }
        assert!(matches!(
            local("No space left on device").cause,
            Cause::DiskFull(_)
        ));
    }

    /// A reason that is known is told as it is, with nothing to unfold
    #[test]
    fn known_reasons_are_told_as_they_are() {
        let failure = known("A file is still open on this disk.".to_owned());
        assert_eq!(failure.details, "");
        let card = Card::new("Other disks", failure, ());
        assert_eq!(card.failure.reason(), "A file is still open on this disk.");
    }

    /// What a page hands to its window becomes the card, with the message
    /// that tries again as the window sees it
    #[test]
    fn a_card_tries_the_same_thing_again() {
        let failed = Failed::new("Clean up", local("exit status: 1"), 7).map(|job| job + 1);
        let mut card = Card::from(failed);
        assert!(matches!(
            card.update(CardMessage::Details),
            CardAction::None
        ));
        assert!(matches!(
            card.update(CardMessage::Retry),
            CardAction::Retry(8)
        ));
        assert!(matches!(card.update(CardMessage::Close), CardAction::Close));
    }

    #[test]
    fn details_keep_the_last_lines() {
        let error: String = (1..=20).map(|n| format!("line {n}\n")).collect();
        let details = failure(&error).details;
        assert!(details.starts_with("line 9\n"));
        assert!(details.ends_with("line 20"));
    }
}
