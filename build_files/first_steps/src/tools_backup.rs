// Control Center, Protect your files: the family backup. A parent picks a
// USB drive once (tools_backup_form.rs). Every account and the Family
// folder are then copied to it by themselves, each time it is plugged in
// (sterenn-backup, backup.rs, as root). Files come back from a copy opened
// in Files (tools_backup_restore.rs). The Backups app (Déjà Dup) stays for
// copies on the network or online. The page itself: tools_backup_view.rs.

use super::*;
use crate::i18n::tr_n;
use std::collections::BTreeMap;
use std::time::Duration;
use sterenn_apps::accounts;
use sterenn_apps::backup_status::{
    self as status, Backup, Config, FAMILY, Family, State, backup_files::OTHERS,
};

#[path = "tools_backup_form.rs"]
mod form;
#[path = "tools_backup_restore.rs"]
mod restore;
#[cfg(test)]
#[path = "tools_backup_states_tests.rs"]
pub mod states;
#[path = "tools_backup_view.rs"]
mod view;

/// The family backup's helper, run as root through pkexec (one polkit
/// action for each of its first words, io.github.sterenn_os.backup.policy)
const HELPER: &str = "/usr/libexec/sterenn-backup";
/// What it answers when the drive has no room for the first copy, holds a
/// copy with another password, or is not plugged in (backup.rs)
const NO_ROOM: i32 = 23;
const OTHER_PASSWORD: i32 = 24;
const NOT_PLUGGED: i32 = 30;
/// Where the copy stands is read again this often while the page shows
const EVERY: Duration = Duration::from_secs(2);

pub fn texts() -> Vec<&'static str> {
    [TEXTS, view::TEXTS, form::TEXTS, restore::TEXTS].concat()
}

const TEXTS: &[&str] = &[
    "the Family folder",
    "{first} and {last}",
    "Today at {}",
    "Yesterday at {}",
    "{weekday}, {date} at {time}",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
    "Copied.",
];

pub(crate) const WEEKDAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

/// An account of the computer, as the page shows it
#[derive(Clone, Debug)]
pub struct Person {
    login: String,
    name: String,
    picture: Option<widget::image::Handle>,
}

/// A copy on the drive (restic's snapshot): when it was made, its id,
/// when as people say it. For one of the drive's other copies, its
/// computer and its name (restic's host and tag)
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    at: u64,
    id: String,
    said: String,
    from: Option<(String, String)>,
}

/// What the helper answered: its exit code, what it printed, and the
/// copies it listed (dates)
#[derive(Clone, Debug, Default)]
pub struct Answer {
    code: Option<i32>,
    out: String,
    error: String,
    copies: Vec<Snapshot>,
}

impl Answer {
    fn worked(&self) -> bool {
        self.code == Some(0)
    }

    /// Why it did not work
    fn failure(&self) -> failure::Failure {
        if self.code == Some(NOT_PLUGGED) {
            failure::known(tr("The drive is not plugged in.").to_owned())
        } else {
            failure::local(&self.error)
        }
    }

    /// The password prompt was dismissed: nothing to say
    fn cancelled(&self) -> bool {
        failure::cancelled(self.code, &self.error)
    }
}

/// What the helper was asked
#[derive(Clone, Debug)]
pub enum Asked {
    Sizes,
    SetUp,
    Who,
    Password,
    Now,
    Stop,
    Renew,
    Dates(String),
    /// Whether the drive holds other copies (an administrator's)
    Others,
    /// A copy, by its number in those this page asked to open: only the
    /// last one shows
    Open(u32),
    Close,
}

/// What is read in the background
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Read {
    family: Option<Family>,
    /// Set up once, its settings unreadable
    lost: bool,
    /// A copy this account opened in Files: whose, from when
    open: Option<(String, u64)>,
    /// The day of the open copy, as people say it
    open_day: String,
}

#[derive(Clone, Debug)]
pub enum Message {
    Opened,
    Tick,
    Read(Box<Read>),
    /// The accounts, and the Backups app's copy of this account
    People(Vec<Person>, Option<Backup>),
    SetUp,
    /// Out of the set-up or of Get files back
    Cancel,
    Form(form::Message),
    Who(form::WhoMessage),
    Restore(restore::Message),
    GetBack,
    /// The size of each account's files, measured
    Measure,
    Now,
    /// A new backup, the copies being damaged
    Renew,
    Stop,
    ChangeWho,
    ShowPassword,
    CopyPassword,
    ClosePassword,
    CloseCopy,
    OpenDejaDup,
    /// What was asked, what tries it again, the answer
    Answered(Asked, Box<Message>, Box<Answer>),
    Toast(ToastAsk<Message>),
    Failed(Box<Failed<Message>>),
}

enum View {
    Status,
    SetUp(form::Form),
    Restore(restore::Restore),
}

pub struct Page {
    /// None: not set up (or not read yet, `read`)
    family: Option<Family>,
    /// Set up once, its settings unreadable: to set up again
    lost: bool,
    read: bool,
    open: Option<(String, u64)>,
    open_day: String,
    people: Vec<Person>,
    /// The Backups app's copy of this account (None: the app is not
    /// installed)
    deja_dup: Option<Backup>,
    /// The size of each account's files and of the Family folder
    /// (FAMILY), as root measures them
    sizes: Option<BTreeMap<String, u64>>,
    view: View,
    /// Who is in the copy, being chosen
    who: Option<form::Who>,
    /// The backup's password, shown
    password: Option<String>,
    /// A copy being started, stopped or closed
    busy: bool,
    /// How many copies this page asked to open
    opens: u32,
    /// The drive holds copies of another computer, or of someone no
    /// longer in the copy (asked once Get files back opens, for an
    /// administrator)
    others: Option<bool>,
    failed: Option<Failed<Message>>,
    /// What the set-up's page says must change, for the person who is on
    /// another page
    refused: Option<String>,
}

impl Page {
    pub fn new() -> Self {
        Page {
            family: None,
            lost: false,
            read: false,
            open: None,
            open_day: String::new(),
            people: Vec::new(),
            deja_dup: None,
            sizes: None,
            view: View::Status,
            who: None,
            password: None,
            busy: false,
            opens: 0,
            others: None,
            failed: None,
            refused: None,
        }
    }

    /// What did not work, for the window's dialog (tools.rs)
    pub fn take_failed(&mut self) -> Option<Failed<Message>> {
        self.failed.take()
    }

    /// Why the first copy has not started, which only the set-up's page
    /// says: for the window's dialog, on another page
    pub fn take_refused(&mut self) -> Option<Failed<()>> {
        let reason = failure::known(self.refused.take()?);
        Some(Failed::new(tr("Start the first copy"), reason, ()))
    }

    pub fn opened(&mut self) -> Task<Message> {
        self.update(Message::Opened)
    }

    /// The page, where the copy stands read now when the window opens on it
    pub fn first(opens_here: bool) -> (Self, Task<Message>) {
        let mut page = Page::new();
        let task = if opens_here {
            page.opened()
        } else {
            Task::none()
        };
        (page, task)
    }

    /// Where the copy stands, read again while the page shows
    pub fn subscription(&self) -> cosmic::iced::Subscription<Message> {
        let reads = crate::common::changes(EVERY, read).map(|read| Message::Read(Box::new(read)));
        // (the set-up and Get files back also look for drives)
        if matches!(self.view, View::Status) {
            return reads;
        }
        cosmic::iced::Subscription::batch([
            reads,
            cosmic::iced::time::every(EVERY).map(|_| Message::Tick),
        ])
    }

    /// Back (Escape, Alt + Left): out of a question, then out of the set-up
    /// or of Get files back
    pub fn back(&self) -> Back<Message> {
        if self.who.is_some() {
            Back::Page(Message::Who(form::WhoMessage::Cancel))
        } else if self.password.is_some() {
            Back::Page(Message::ClosePassword)
        } else if matches!(self.view, View::Status) {
            Back::Leave
        } else {
            Back::Page(Message::Cancel)
        }
    }

    /// The set-up is under way: its page stays until the helper has answered
    pub fn is_starting(&self) -> bool {
        matches!(&self.view, View::SetUp(form) if form.starting)
    }

    fn read(&self) -> Task<Message> {
        Task::perform(
            async { tokio::task::spawn_blocking(read).await.unwrap_or_default() },
            |read| cosmic::Action::App(Message::Read(Box::new(read))),
        )
    }

    /// Asks the helper, in the background. Its answer comes back with
    /// what was asked
    fn ask(
        &self,
        asked: Asked,
        retry: Message,
        args: Vec<String>,
        input: Option<String>,
    ) -> Task<Message> {
        let dates = matches!(asked, Asked::Dates(_) | Asked::Others);
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    let mut answer = run(&args, input.as_deref());
                    if dates && answer.worked() {
                        answer.copies = copies(&answer.out);
                    }
                    answer
                })
                .await
                .unwrap_or_default()
            },
            move |answer| {
                cosmic::Action::App(Message::Answered(
                    asked.clone(),
                    Box::new(retry.clone()),
                    Box::new(answer),
                ))
            },
        )
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Opened => {
                let people = Task::perform(
                    async {
                        tokio::task::spawn_blocking(|| (people(), status::last_backup()))
                            .await
                            .unwrap_or_default()
                    },
                    |(people, deja_dup)| cosmic::Action::App(Message::People(people, deja_dup)),
                );
                return Task::batch([self.read(), people]);
            }
            Message::Tick => {
                let mut tasks = Vec::new();
                if let View::SetUp(_) = self.view {
                    tasks.push(form::read_drives().map(|action| action.map(Message::Form)));
                }
                // (the drive plugged in while Get files back waits for it)
                let plugged = self.family.as_ref().is_some_and(|family| family.plugged);
                if let View::Restore(restore) = &self.view
                    && restore.waits_for_drive()
                    && plugged
                {
                    let who = restore.who.clone();
                    tasks.push(self.update(Message::Restore(restore::Message::Who(who))));
                }
                return Task::batch(tasks);
            }
            Message::Read(read) => {
                self.read = true;
                self.family = read.family;
                self.lost = read.lost;
                self.open = read.open;
                self.open_day = read.open_day;
                // (a copy that ended, stopped or closed: the buttons again)
                self.busy = false;
            }
            Message::People(people, deja_dup) => {
                self.people = people;
                self.deja_dup = deja_dup;
            }
            // (Set up on The essentials: the one under way goes on)
            Message::SetUp | Message::Cancel if self.is_starting() => {}
            Message::SetUp => {
                self.view = View::SetUp(form::Form::new(self.family.as_ref().map(|f| &f.config)));
                return Task::batch([
                    form::read_drives().map(|action| action.map(Message::Form)),
                    self.measure(),
                ]);
            }
            Message::Cancel => {
                let close = self.close_given_up();
                self.view = View::Status;
                return close;
            }
            Message::Form(message) => return self.form_update(message),
            Message::Who(message) => return self.who_update(message),
            Message::Restore(message) => return self.restore_update(message),
            Message::GetBack => {
                let own = std::env::var("USER").unwrap_or_default();
                let who = self
                    .whose()
                    .into_iter()
                    .find(|who| *who == own)
                    .or_else(|| self.whose().into_iter().next())
                    .unwrap_or_else(|| FAMILY.to_owned());
                self.view = View::Restore(restore::Restore::new(who.clone()));
                self.others = None;
                return self.update(Message::Restore(restore::Message::Who(who)));
            }
            Message::Measure => return self.measure(),
            Message::Now => {
                self.busy = true;
                return self.ask(Asked::Now, Message::Now, words(&["now"]), None);
            }
            Message::Renew => {
                self.busy = true;
                return self.ask(Asked::Renew, Message::Renew, words(&["renew"]), None);
            }
            Message::Stop => {
                self.busy = true;
                return self.ask(Asked::Stop, Message::Stop, words(&["stop"]), None);
            }
            Message::ChangeWho => {
                let config = self.family.as_ref().map(|family| &family.config);
                self.who = Some(form::Who::new(config, false));
                return self.measure();
            }
            Message::ShowPassword => {
                return self.ask(
                    Asked::Password,
                    Message::ShowPassword,
                    words(&["password"]),
                    None,
                );
            }
            Message::CopyPassword => {
                let Some(password) = self.password.clone() else {
                    return Task::none();
                };
                return Task::batch([
                    cosmic::iced::clipboard::write(password),
                    crate::common::toast(tr("Copied.").to_owned(), None, Message::Toast),
                ]);
            }
            Message::ClosePassword => self.password = None,
            Message::CloseCopy => {
                self.busy = true;
                return self.ask(Asked::Close, Message::CloseCopy, words(&["close"]), None);
            }
            Message::OpenDejaDup => {
                return failure::launch(
                    status::DEJA_DUP,
                    &[],
                    crate::common::open_title(tr("Backups")),
                    Message::OpenDejaDup,
                    Message::Failed,
                );
            }
            Message::Answered(asked, retry, answer) => {
                return self.answered(asked, *retry, *answer);
            }
            Message::Failed(failed) => self.failed = Some(*failed),
            // (tools.rs shows it)
            Message::Toast(_) => {}
        }
        Task::none()
    }

    /// The size of each account's files, once (an administrator measures
    /// them without a password)
    fn measure(&self) -> Task<Message> {
        if self.sizes.is_some() || crate::common::preview("backup") {
            return Task::none();
        }
        self.ask(Asked::Sizes, Message::Measure, words(&["sizes"]), None)
    }

    fn answered(&mut self, asked: Asked, retry: Message, answer: Answer) -> Task<Message> {
        if let Asked::Open(nth) = asked {
            return self.opened_copy(nth, retry, &answer);
        }
        self.busy = false;
        if answer.cancelled() {
            if let View::SetUp(form) = &mut self.view {
                form.starting = false;
            }
            return Task::none();
        }
        match asked {
            Asked::SetUp => return self.set_up_answered(&answer),
            Asked::Dates(who) => {
                let read = answer.code == Some(0);
                if let View::Restore(restore) = &mut self.view
                    && restore.who == who
                {
                    restore.copies = Some(match answer.code {
                        Some(0) => Ok(answer.copies),
                        Some(NOT_PLUGGED) => Err(restore::Missing::Drive),
                        _ => Err(restore::Missing::Unread),
                    });
                }
                // (then, for an administrator, whether there are others:
                // one at a time, the drive is mounted for each)
                if read && self.others.is_none() && system::is_admin() {
                    self.others = Some(false);
                    return self.ask(
                        Asked::Others,
                        Message::Tick,
                        words(&["dates", OTHERS]),
                        None,
                    );
                }
                return Task::none();
            }
            Asked::Others => {
                self.others = Some(answer.worked() && !answer.copies.is_empty());
                return Task::none();
            }
            _ if !answer.worked() => {
                let title = match asked {
                    Asked::Sizes | Asked::Who => tr("What is backed up"),
                    Asked::Password => tr("Password of the backup"),
                    Asked::Now => tr("Back up now"),
                    Asked::Renew => tr("Start a new backup"),
                    Asked::Stop => tr("Stop"),
                    _ => tr("Close the copy"),
                };
                self.failed = Some(Failed::new(title, answer.failure(), retry));
                return Task::none();
            }
            Asked::Sizes => self.sizes = Some(sizes(&answer.out)),
            Asked::Password => self.password = Some(answer.out.trim_end().to_owned()),
            Asked::Open(_) | Asked::Who => {}
            // (the button comes back with what the page then says)
            Asked::Now | Asked::Stop | Asked::Renew | Asked::Close => self.busy = true,
        }
        self.read()
    }

    /// The page goes while it opens a copy: closed, so that the next one
    /// does not wait for it
    fn close_given_up(&mut self) -> Task<Message> {
        if matches!(&self.view, View::Restore(restore) if restore.opening) {
            return self.update(Message::CloseCopy);
        }
        Task::none()
    }

    /// The `nth` copy asked for is open in its folder, or not
    fn opened_copy(&mut self, nth: u32, retry: Message, answer: &Answer) -> Task<Message> {
        // The next one asked for takes its place
        if nth != self.opens {
            return Task::none();
        }
        let waits = match &mut self.view {
            View::Restore(restore) => std::mem::take(&mut restore.opening),
            _ => false,
        };
        // Cancelled meanwhile: the copy closes again
        if !waits {
            return if answer.worked() {
                self.update(Message::CloseCopy)
            } else {
                Task::none()
            };
        }
        if answer.cancelled() {
            return Task::none();
        }
        let title = tr("Open in Files");
        if !answer.worked() {
            self.failed = Some(Failed::new(title, answer.failure(), retry));
            return Task::none();
        }
        self.view = View::Status;
        let path = answer.out.trim().to_owned();
        Task::batch([
            self.read(),
            failure::launch(
                "cosmic-files",
                &[&path],
                title.to_owned(),
                retry,
                Message::Failed,
            ),
        ])
    }

    /// The accounts whose copies this account may open: an administrator
    /// everyone's in the copy, another adult their own, and the Family
    /// folder (the helper checks it again)
    fn whose(&self) -> Vec<String> {
        let Some(family) = &self.family else {
            return Vec::new();
        };
        let own = std::env::var("USER").unwrap_or_default();
        let mut whose: Vec<String> = self
            .people
            .iter()
            .map(|person| person.login.clone())
            .filter(|login| family.config.includes(login))
            .filter(|login| system::is_admin() || *login == own)
            .collect();
        if family.config.family {
            whose.push(FAMILY.to_owned());
        }
        whose
    }

    /// Whose files: a first name, or the Family folder
    fn name_of(&self, who: &str) -> String {
        if who == FAMILY {
            return tr("the Family folder").to_owned();
        }
        self.people
            .iter()
            .find(|person| person.login == who)
            .map_or_else(|| who.to_owned(), |person| person.name.clone())
    }

    /// "Marie, Paul and the Family folder", with its size when measured.
    /// An empty line until the accounts are read
    fn who_line(&self, left_out: &[String], family: bool) -> String {
        if self.people.is_empty() {
            return " ".to_owned();
        }
        let mut names: Vec<String> = self
            .people
            .iter()
            .filter(|person| !left_out.contains(&person.login))
            .map(|person| person.name.clone())
            .collect();
        if family && family_folder() {
            names.push(tr("the Family folder").to_owned());
        }
        let line = capitalized(&joined(&names));
        let Some(sizes) = &self.sizes else {
            return line;
        };
        let size: u64 = sizes
            .iter()
            .filter(|(who, _)| {
                if who.as_str() == FAMILY {
                    family
                } else {
                    !left_out.contains(who)
                }
            })
            .map(|(_, size)| size)
            .sum();
        format!("{line} · {}", crate::units::size(size))
    }
}

/// "3 files could not be copied", and why
pub fn files_missing(family: &Family) -> (String, String) {
    let files = family.state.unread;
    (
        fill(
            tr_n(
                "{} file could not be copied",
                "{} files could not be copied",
                files.into(),
            ),
            &files.to_string(),
        ),
        tr("This computer’s disk may be failing. Earlier copies may still have what is missing.")
            .to_owned(),
    )
}

/// "12 GB left on “SanDisk Extreme”: free up room on it, or choose a
/// bigger drive." (the drive almost full)
pub fn room_left(family: &Family) -> String {
    let free = crate::units::size(family.state.free.unwrap_or_default());
    fill(
        &fill(
            tr("{} left on “{}”: free up room on it, or choose a bigger drive."),
            &free,
        ),
        &family.config.name,
    )
}
fn words(args: &[&str]) -> Vec<String> {
    args.iter().map(|arg| (*arg).to_owned()).collect()
}

/// Whether the computer has a Family folder (family_folder.rs makes it)
fn family_folder() -> bool {
    sterenn_apps::host::file(status::backup_files::FAMILY_FOLDER).is_dir()
}

/// The helper, through pkexec (on this thread: the page runs it in the
/// background)
fn run(args: &[String], input: Option<&str>) -> Answer {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let child = Command::new("pkexec")
        .arg(HELPER)
        .args(args)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match child {
        Ok(child) => child,
        Err(error) => {
            return Answer {
                error: format!("pkexec: {error}"),
                ..Answer::default()
            };
        }
    };
    if let (Some(input), Some(mut stdin)) = (input, child.stdin.take()) {
        let _ = stdin.write_all(input.as_bytes());
    }
    match child.wait_with_output() {
        Ok(output) => {
            let error = String::from_utf8_lossy(&output.stderr).into_owned();
            if !output.status.success() {
                eprintln!("{HELPER} {args:?}: {}\n{error}", output.status);
            }
            Answer {
                code: output.status.code(),
                out: String::from_utf8_lossy(&output.stdout).into_owned(),
                error,
                copies: Vec::new(),
            }
        }
        Err(error) => Answer {
            error: format!("pkexec: {error}"),
            ..Answer::default()
        },
    }
}

/// "marie 48000000000" on each line (sizes)
fn sizes(out: &str) -> BTreeMap<String, u64> {
    out.lines()
        .filter_map(|line| {
            let (who, size) = line.split_once(' ')?;
            Some((who.to_owned(), size.trim().parse().ok()?))
        })
        .collect()
}

/// "1796575212 bbbb2222" on each line, newest first (dates), with when
/// each was made as people say it
fn copies(out: &str) -> Vec<Snapshot> {
    let mut listed: Vec<Snapshot> = out
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let at: u64 = words.next()?.parse().ok()?;
            Some(Snapshot {
                said: at.to_string(),
                at,
                id: words.next()?.to_owned(),
                from: words
                    .next()
                    .zip(words.next())
                    .map(|(host, tag)| (host.to_owned(), tag.to_owned())),
            })
        })
        .collect();
    let mut moments = vec![now()];
    moments.extend(listed.iter().map(|copy| copy.at));
    let local = status::local(&moments);
    if let Some(today) = local.first() {
        for (copy, then) in listed.iter_mut().zip(&local[1..]) {
            copy.said = said(today, then);
        }
    }
    listed
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |now| now.as_secs())
}

/// "Today at 18:02", "Yesterday at 18:02", "Sunday, December 6 at 17:40"
pub(crate) fn said(today: &status::Local, then: &status::Local) -> String {
    match today.day - then.day {
        0 => fill(tr("Today at {}"), &then.clock),
        1 => fill(tr("Yesterday at {}"), &then.clock),
        _ => {
            let weekday = usize::try_from(then.weekday)
                .ok()
                .and_then(|day| WEEKDAYS.get(day.checked_sub(1)?))
                .map_or("", |day| tr(day));
            // (the time last, as fill puts it: "a la 1:05" in Spanish)
            let text = tr("{weekday}, {date} at {time}")
                .replace("{weekday}", weekday)
                .replace(
                    "{date}",
                    &crate::when::day(then.month, then.mday).unwrap_or_default(),
                )
                .replace("{time}", "{}");
            fill(&text, &then.clock)
        }
    }
}

/// "Léa", "Léa and Tom", "Léa, Tom and Zoé"
pub(crate) fn joined(names: &[String]) -> String {
    match names.split_last() {
        None => String::new(),
        Some((last, [])) => last.clone(),
        Some((last, first)) => tr("{first} and {last}")
            .replace("{first}", &first.join(", "))
            .replace("{last}", last),
    }
}

/// The first letter in capitals ("The Family folder" alone)
fn capitalized(line: &str) -> String {
    let mut chars = line.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// The accounts of the computer, their first names and pictures
fn people() -> Vec<Person> {
    let passwd = std::process::Command::new("getent")
        .arg("passwd")
        .output()
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
        .unwrap_or_default();
    accounts::people(&passwd)
        .into_iter()
        .map(|account| Person {
            name: system::first_name_of(&account.user),
            picture: crate::tools_account::picture(&account.user, style::PICTURE),
            login: account.user,
        })
        .collect()
}

/// Where the copy stands, and a copy this account opened in Files
fn read() -> Read {
    if crate::common::preview("backup") {
        return preview();
    }
    let family = Family::read();
    // (the helper writes whose copy it is, in this account's own folder)
    let about = std::fs::metadata("/proc/self").ok().and_then(|me| {
        use std::os::unix::fs::MetadataExt;
        let path = sterenn_apps::host::file(status::backup_files::OPEN)
            .join(me.uid().to_string())
            .join("about");
        std::fs::read_to_string(path).ok()
    });
    let open = about.and_then(|about| {
        let mut lines = about.lines();
        Some((lines.next()?.to_owned(), lines.next()?.parse().ok()?))
    });
    let open_day = open
        .as_ref()
        .and_then(|(_, at)| status::local(&[*at]).pop())
        .and_then(|then| crate::when::day(then.month, then.mday))
        .unwrap_or_default();
    Read {
        lost: family.is_none() && Config::lost(),
        family,
        open,
        open_day,
    }
}

/// STERENN_TOOLS_PREVIEW=backup (tests/vm-lib.sh): the family's copy made
/// yesterday, its drive plugged in, for the guide's picture
fn preview() -> Read {
    Read {
        family: Some(Family {
            config: Config {
                disk: "1b2c-3d4e".to_owned(),
                name: "SanDisk Extreme".to_owned(),
                capacity: 1_000_000_000_000,
                left_out: Vec::new(),
                family: true,
                protected: true,
                computer: "marie-pc_3f9a1c".to_owned(),
            },
            state: State {
                last: Some(now() - 86_400),
                size: 212_000_000_000,
                ..State::default()
            },
            plugged: true,
            last: Some((1, sterenn_apps::hours::clock(18 * 60 + 2))),
        }),
        ..Read::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_the_helper_lists() {
        let sizes = sizes("marie 48000000000\nlea 12000000000\nfamily-folder 5\nbroken\n");
        assert_eq!(sizes.get("lea"), Some(&12_000_000_000));
        assert_eq!(sizes.get(FAMILY), Some(&5));
        assert_eq!(sizes.len(), 3);
        let listed = copies("1796575212 bbbb2222\nnot a line\n");
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].from, None);
        let other = copies("1796575212 cccc3333 old-pc_77aa01 account-tom\n");
        assert_eq!(
            other[0].from,
            Some(("old-pc_77aa01".to_owned(), "account-tom".to_owned()))
        );
        assert_eq!(
            (listed[0].at, listed[0].id.as_str()),
            (1_796_575_212, "bbbb2222")
        );
    }

    /// The accounts are not read yet: the page does not say that the Family
    /// folder alone is backed up
    #[test]
    fn who_is_backed_up_waits_for_the_accounts() {
        let host = sterenn_apps::host::Host::new("backup-who");
        host.write("/var/home/Family/list.txt", "");
        let mut page = Page::new();
        assert_eq!(page.who_line(&[], true).trim(), "");
        page.people = vec![Person {
            login: "tom".to_owned(),
            name: "Tom".to_owned(),
            picture: None,
        }];
        assert!(page.who_line(&[], true).starts_with("Tom"));
    }

    #[test]
    fn says_when_a_copy_was_made() {
        let local = |day: i64, weekday: u32| status::Local {
            day,
            weekday,
            month: 12,
            mday: 6,
            clock: "17:40".to_owned(),
        };
        let today = local(100, 2);
        if sterenn_apps::host::in_english(crate::i18n::language()) {
            assert_eq!(said(&today, &local(100, 2)), "Today at 17:40");
            assert_eq!(said(&today, &local(99, 1)), "Yesterday at 17:40");
            assert_eq!(said(&today, &local(98, 7)), "Sunday, December 6 at 17:40");
            assert_eq!(
                joined(&["Léa".to_owned(), "Tom".to_owned(), "Zoé".to_owned()]),
                "Léa, Tom and Zoé"
            );
        }
        assert_eq!(capitalized("the Family folder"), "The Family folder");
    }
}
