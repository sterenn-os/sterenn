// Control Center, Get help from someone close: RustDesk, open for the time
// of a call so that someone you trust sees this screen, then closed from
// here. Its own window shows the ID and the one-time password: RustDesk
// gives them to no other program. Installed for everyone the first time
// it is needed, never on a child's account (tools_account.rs).

use super::*;
use crate::tool_steps::Steps;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub const RUSTDESK: &str = "com.rustdesk.RustDesk";
const RUN: &str = "flatpak run com.rustdesk.RustDesk";
const KILL: &str = "flatpak kill com.rustdesk.RustDesk";
/// Whether RustDesk runs is read again this often while the page shows
const EVERY: Duration = Duration::from_secs(2);
/// RustDesk takes a moment to start: until then, "not running" is not
/// believed
const STARTING: Duration = Duration::from_secs(10);

pub const TEXTS: &[&str] = &[
    "Receive help",
    "Your helper sees your screen only while the help lasts.",
    "Start",
    "Only with someone you know",
    "No company calls you to fix your computer. If a stranger asks for the ID or the password, hang up.",
    "Help someone close",
    "Are you the one helping? RustDesk shows you their screen.",
    "Open RustDesk",
    "RustDesk is open",
    "Read its ID and one-time password out to your helper.",
    "Stop the help",
    "Next steps",
];

/// Before: how the help goes
pub const BEFORE: Steps = &[
    (
        "Call your helper",
        "On the phone: you talk to each other during the help.",
    ),
    (
        "Your helper installs RustDesk",
        "Free, for Windows, Mac, Linux, Android and iPhone: rustdesk.com.",
    ),
    (
        "Read out the ID and the password",
        "RustDesk shows them after “Start”. The password works only once.",
    ),
];

/// RustDesk open: what comes next, until it is stopped
pub const OPEN: Steps = &[
    (
        "Your helper types the ID, then the password",
        "In RustDesk, on their computer or phone.",
    ),
    (
        "Accept sharing the screen",
        "The computer asks you when your helper connects.",
    ),
    (
        "Keep your passwords to yourself",
        "Your helper sees what is on the screen. Bank, mail: log in to them after the help.",
    ),
    (
        "Stop whenever you want",
        "“Stop the help” closes RustDesk and cuts it at once. The password no longer works.",
    ),
];

/// Every text, for the translation check (sterenn-tools --check)
pub fn texts() -> Vec<&'static str> {
    let mut texts = TEXTS.to_vec();
    for (step, line) in BEFORE.iter().chain(OPEN) {
        texts.extend([*step, *line]);
    }
    texts
}

/// The button that was pressed: both open RustDesk, installing it first
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Start: someone helps you
    Receive,
    /// Open RustDesk: you help someone
    Help,
}

impl Role {
    fn button(self) -> &'static str {
        match self {
            Role::Receive => "Start",
            Role::Help => "Open RustDesk",
        }
    }
}

#[derive(Clone, Debug)]
pub enum Message {
    /// The page was opened: whether RustDesk is there, and runs
    Opened,
    Tick,
    Read(Found),
    Start(Role),
    Installed(Role, failure::Outcome),
    Stop,
    Stopped(Result<(), String>),
    Failed(Box<Failed<Message>>),
}

/// What was read: RustDesk installed, and running
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Found {
    pub installed: bool,
    pub running: bool,
}

pub struct Page {
    found: Found,
    /// Read once since the window opened: until then the page shows its
    /// header only (tools.rs, ready)
    read: bool,
    /// Started from here, a moment ago: shown open before it is seen
    /// running
    started: Option<Instant>,
    /// Being installed, for the button that was pressed
    installing: Option<Role>,
    stopping: bool,
    /// Stopped since it was last started
    stopped: bool,
    /// The last start ended with an error: a stop that waits for RustDesk
    /// waits no longer
    gave_up: Arc<AtomicBool>,
    failed: Option<Failed<Message>>,
}

impl Page {
    pub fn new() -> Self {
        Page {
            found: Found {
                installed: installed(),
                running: false,
            },
            read: false,
            started: None,
            installing: None,
            stopping: false,
            stopped: false,
            gave_up: Arc::default(),
            failed: None,
        }
    }

    /// The page, and what it reads at once when the window opens on it
    pub fn first(shown: bool) -> (Self, Task<Message>) {
        let mut page = Page::new();
        let task = if shown { page.opened() } else { Task::none() };
        (page, task)
    }

    /// What did not work, for the window's dialog (tools.rs)
    pub fn take_failed(&mut self) -> Option<Failed<Message>> {
        self.failed.take()
    }

    pub fn is_read(&self) -> bool {
        self.read
    }

    /// Its row on When something is wrong: its own caption, or what runs
    /// while RustDesk is installed
    pub fn summary(&self) -> Summary {
        match self.installing {
            Some(_) => Summary::Working(fill(tr("Installing {}…"), "RustDesk")),
            None => Summary::Unknown,
        }
    }

    pub fn opened(&mut self) -> Task<Message> {
        self.update(Message::Opened)
    }

    /// Read again while the page shows, to follow RustDesk closed from its
    /// own window
    pub fn subscription(&self) -> cosmic::iced::Subscription<Message> {
        let reads = common::changes(EVERY, read).map(Message::Read);
        // (RustDesk just started, or not heard back yet: looked at each tick)
        if self.read && self.started.is_none() {
            return reads;
        }
        cosmic::iced::Subscription::batch([
            reads,
            cosmic::iced::time::every(EVERY).map(|_| Message::Tick),
        ])
    }

    /// Shown open: running, or started a moment ago
    fn open(&self) -> bool {
        self.found.running || self.started.is_some()
    }

    fn launch(&mut self, role: Role) -> Task<Message> {
        self.started = Some(Instant::now());
        self.stopped = false;
        self.gave_up = Arc::default();
        failure::launch(
            "flatpak",
            &["run", RUSTDESK],
            tr(role.button()),
            Message::Start(role),
            Message::Failed,
        )
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            // (always heard back, the first time: the page waits for it)
            Message::Opened => {
                return Task::perform(
                    async {
                        tokio::task::spawn_blocking(read).await.unwrap_or(Found {
                            installed: false,
                            running: false,
                        })
                    },
                    |found| cosmic::Action::App(Message::Read(found)),
                );
            }
            // (not heard back yet: the page still waits for it)
            Message::Tick if !self.read => return self.update(Message::Opened),
            Message::Tick => {
                let known = Found {
                    running: self.open(),
                    ..self.found
                };
                return common::read_if_changed(known, read, Message::Read);
            }
            Message::Read(found) => {
                self.read = true;
                self.found.installed = found.installed;
                if found.running {
                    self.started = None;
                    self.found.running = true;
                } else if self
                    .started
                    .is_none_or(|started| started.elapsed() > STARTING)
                {
                    self.started = None;
                    self.found.running = false;
                }
            }
            Message::Start(_) if self.installing.is_some() => {}
            Message::Start(role) if self.found.installed => return self.launch(role),
            Message::Start(role) => {
                self.installing = Some(role);
                // (then RustDesk opens)
                let install = after_close::step(true, flatpaks::install(vec![RUSTDESK.to_owned()]));
                return Task::perform(
                    after_close::told(tr(Tool::RemoteHelp.title()), install),
                    move |outcome| cosmic::Action::App(Message::Installed(role, outcome)),
                );
            }
            Message::Installed(role, outcome) => {
                self.installing = None;
                match outcome {
                    Some(Ok(())) => {
                        self.found.installed = true;
                        return self.launch(role);
                    }
                    // (the password prompt dismissed: nothing changes)
                    None => {}
                    Some(Err(failure)) => {
                        self.failed = Some(Failed::new(
                            tr(role.button()),
                            failure,
                            Message::Start(role),
                        ));
                    }
                }
            }
            Message::Stop => {
                if self.stopping {
                    return Task::none();
                }
                self.stopping = true;
                let started = self.started.map(|at| (at, self.gave_up.clone()));
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || stop(started))
                            .await
                            .unwrap_or_else(|error| Err(error.to_string()))
                    },
                    |result| cosmic::Action::App(Message::Stopped(result)),
                );
            }
            Message::Stopped(result) => {
                self.stopping = false;
                match result {
                    Ok(()) => {
                        self.started = None;
                        self.stopped = true;
                        self.found.running = false;
                    }
                    Err(error) => {
                        self.failed = Some(Failed::new(
                            tr("Stop the help"),
                            failure::local(&error),
                            Message::Stop,
                        ));
                    }
                }
            }
            // RustDesk did not start: the page shows it closed
            Message::Failed(failed) => {
                if matches!(failed.retry, Message::Start(_)) {
                    self.gave_up.store(true, Ordering::Relaxed);
                    // (closed while it started: as asked)
                    if self.stopping || self.stopped {
                        return Task::none();
                    }
                    self.started = None;
                    self.found.running = false;
                }
                self.failed = Some(*failed);
            }
        }
        Task::none()
    }

    pub fn view(&self) -> Element<'_, Message> {
        let space_s = theme::spacing().space_s;
        let warning = row(
            common::state_icon("dialog-warning-symbolic", false),
            common::label(
                tr("Only with someone you know"),
                tr("No company calls you to fix your computer. If a stranger asks for the ID or the password, hang up.").to_owned(),
            ),
            None,
        );
        if self.open() {
            let stop = widget::button::suggested(tr("Stop the help"))
                .on_press_maybe((!self.stopping).then_some(Message::Stop))
                .into();
            let first = row(
                common::state_icon("screen-shared-symbolic", true),
                common::status_text(
                    tr("RustDesk is open").to_owned(),
                    tr("Read its ID and one-time password out to your helper.").to_owned(),
                ),
                Some(stop),
            );
            return widget::column::with_capacity(2)
                .spacing(space_s)
                .push(
                    widget::settings::section()
                        .add(crate::tools_details::with_command(first, KILL))
                        .add(warning),
                )
                .push(crate::tool_steps::view_under("Next steps", OPEN))
                .into();
        }
        // (the first row, as high as once RustDesk is open)
        let receive = row(
            common::state_icon("screen-shared-symbolic", false),
            common::status_text(
                tr("Receive help").to_owned(),
                self.caption(
                    Role::Receive,
                    "Your helper sees your screen only while the help lasts.",
                ),
            ),
            Some(self.button(Role::Receive)),
        );
        let help = row(
            common::state_icon("system-users-symbolic", false),
            common::label(
                tr("Help someone close"),
                self.caption(
                    Role::Help,
                    "Are you the one helping? RustDesk shows you their screen.",
                ),
            ),
            Some(self.button(Role::Help)),
        );
        // (the command that installs it is Install apps' business)
        let command = self.found.installed.then_some(RUN);
        widget::column::with_capacity(3)
            .spacing(space_s)
            .push(
                widget::settings::section()
                    .add(crate::tools_details::with_command(receive, command))
                    .add(warning),
            )
            .push(crate::tool_steps::view(BEFORE))
            .push(
                widget::settings::section().add(crate::tools_details::with_command(help, command)),
            )
            .into()
    }

    /// A row's caption, or what runs while RustDesk is installed for its
    /// button
    fn caption(&self, role: Role, caption: &'static str) -> String {
        if self.installing == Some(role) {
            fill(tr("Installing {}…"), "RustDesk")
        } else {
            tr(caption).to_owned()
        }
    }

    /// Start or Open RustDesk. A spinner in its place while RustDesk is
    /// installed for it, the other one off
    fn button<'a>(&self, role: Role) -> Element<'a, Message> {
        if self.installing == Some(role) {
            return overview::spinner();
        }
        let button = match role {
            Role::Receive => widget::button::suggested(tr(role.button())),
            Role::Help => widget::button::standard(tr(role.button())),
        }
        .on_press_maybe(self.installing.is_none().then_some(Message::Start(role)))
        .into();
        if self.found.installed {
            button
        } else {
            common::admin_only(button)
        }
    }
}

/// A row: its symbol, its title and caption, its button
fn row<'a>(
    symbol: Element<'a, Message>,
    text: Element<'a, Message>,
    control: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let mut items = vec![symbol, text];
    items.extend(control);
    widget::settings::item_row(items)
        .spacing(theme::spacing().space_s)
        .into()
}

fn installed() -> bool {
    let user = crate::system::xdg("XDG_DATA_HOME", ".local/share")
        .join("flatpak/app")
        .join(RUSTDESK);
    std::path::Path::new("/var/lib/flatpak/app")
        .join(RUSTDESK)
        .exists()
        || user.exists()
}

/// The ids of the Flatpak apps running in this session
fn running_apps() -> String {
    std::process::Command::new("flatpak")
        .args(["ps", "--columns=application"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
        .unwrap_or_default()
}

fn runs(listed: &str) -> bool {
    listed.lines().any(|line| line.trim() == RUSTDESK)
}

fn read() -> Found {
    Found {
        installed: installed(),
        running: runs(&running_apps()),
    }
}

/// Closes RustDesk, its window and the connection with it. Done once it no
/// longer runs (it may have been closed from its own window already).
/// `started`: not seen running since then, it closes as soon as it is there,
/// unless that start gave up
fn stop(started: Option<(Instant, Arc<AtomicBool>)>) -> Result<(), String> {
    let pause = || std::thread::sleep(Duration::from_millis(300));
    let starts = || {
        started.as_ref().is_some_and(|(at, gave_up)| {
            at.elapsed() < STARTING && !gave_up.load(Ordering::Relaxed)
        })
    };
    while starts() && !runs(&running_apps()) {
        pause();
    }
    let killed = std::process::Command::new("flatpak")
        .args(["kill", RUSTDESK])
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|error| format!("flatpak: {error}"))?;
    for _ in 0..10 {
        if !runs(&running_apps()) {
            return Ok(());
        }
        pause();
    }
    Err(format!(
        "{}\nflatpak kill {RUSTDESK}: {}",
        String::from_utf8_lossy(&killed.stderr).trim(),
        killed.status
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_whether_rustdesk_runs() {
        assert!(runs("org.mozilla.firefox\ncom.rustdesk.RustDesk\n"));
        assert!(runs("Application\ncom.rustdesk.RustDesk"));
        assert!(!runs("org.mozilla.firefox\n"));
        assert!(!runs("com.rustdesk.RustDesk.Locale\n"));
        assert!(!runs(""));
    }

    /// Before: how it works, as the other tools. Open: what comes next,
    /// one step more (stopping it)
    #[test]
    fn says_what_comes_next() {
        assert_eq!(BEFORE.len(), 3);
        assert_eq!(OPEN.len(), 4);
        assert!(
            OPEN.iter()
                .any(|(_, line)| line.contains("“Stop the help”"))
        );
        assert!(BEFORE.iter().any(|(_, line)| line.contains("“Start”")));
    }

    /// Started a moment ago, it shows open before RustDesk is seen. Once
    /// seen gone, the page shows it closed
    #[test]
    fn shows_open_while_it_starts() {
        let mut page = Page::new();
        page.found.installed = true;
        page.started = Some(Instant::now());
        let not_running = Found {
            installed: true,
            running: false,
        };
        let _ = page.update(Message::Read(not_running));
        assert!(page.open());
        let _ = page.update(Message::Read(Found {
            installed: true,
            running: true,
        }));
        assert!(page.open() && page.started.is_none());
        let _ = page.update(Message::Read(not_running));
        assert!(!page.open());
        let _ = page.update(Message::Stopped(Ok(())));
        assert!(!page.open());
    }

    /// A password prompt dismissed: nothing changes, no card
    #[test]
    fn a_dismissed_prompt_changes_nothing() {
        let mut page = Page::new();
        page.installing = Some(Role::Receive);
        let _ = page.update(Message::Installed(Role::Receive, None));
        assert!(page.installing.is_none() && !page.open());
        assert!(page.take_failed().is_none());
    }
}
