// Control Center: the family board, notes left between the accounts of
// this computer and shown when the person signs in. The boxes and what a
// note may be: family_board.rs; what the account keeps: board_state.rs;
// the window's look: board_view.rs.
//
// sterenn-tools --board          the window
// sterenn-tools --board-login    at sign-in (autostart): the window, or a
//                                notification, when notes wait
// sterenn-tools --board-notice   a note arrived (sterenn-board-notice.path):
//                                a notification, unless the window is open

use crate::i18n::{fill, tr, tr_n};
use crate::page_keys::{self, PageKey};
use cosmic::app::{Core, Settings, Task};
use cosmic::iced::futures::{SinkExt, Stream};
use cosmic::iced::{Limits, Subscription, event, window};
use cosmic::widget::text_editor::{self, Edit};
use cosmic::{Application, ApplicationExt, Element, executor};
use state::{Copy, Sent};
use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use sterenn_apps::backup_status::{self as status, Local};
use sterenn_apps::failure::{self, Card, CardAction, CardMessage};
use sterenn_apps::family_board::{self, MAX_CHARS, MAX_LINES, Note, PENDING};

#[path = "board_state.rs"]
mod state;
#[path = "board_view.rs"]
mod view;

const TOOLS: &str = "/usr/libexec/sterenn-tools";
/// The board's own symbol, its launcher's
pub const ICON: &str = "sterenn-board";
/// The box is read again this often while the window is open
const EVERY: Duration = Duration::from_secs(3);

pub const TEXTS: &[&str] = &[
    "Family board",
    "Notes left between the accounts of this computer.",
    "Help on this app",
    "Notes received",
    "Notes sent",
    "No notes for now.",
    "Reply…",
    "Family board|Read",
    "Remove",
    "To the whole family.",
    "For {}",
    "For the whole family",
    "Sent today at {}",
    "Sent yesterday at {}",
    "Sent {date} at {time}",
    "Not received yet.",
    "Received, not read yet.",
    "Read at {}.",
    "Read.",
    "Read by {}.",
    "Received by {}.",
    "Not received yet by {}.",
    "Write a note…",
    "Write a note",
    "It shows when the person logs in.",
    "Who is it for?",
    "The whole family",
    "The note",
    "{} character left.",
    "{} characters left.",
    "The note stays on the board for a week.",
    "Cancel",
    "Leave the note",
    "Choose who it is for.",
    "Write a few words first.",
    "{} already has 10 notes from you waiting. Wait until some are read.",
    "The note could not be left. Try again.",
    "Open the board when I log in",
    "Off: a notification tells you about new notes.",
    "The family board is for computers with several accounts.",
    "A parent turned the family board off.",
    "The family board is not ready yet. It will be after the computer restarts.",
    "A new note from {}.",
    "{} new note, from {}.",
    "{} new notes, from {}.",
    "Read",
    "Remove…",
    "Remove this note?",
    "It is taken off the board of everyone it was for, read or not.",
];

/// The board's command-line modes (None: not one of them)
pub fn command_line(options: &[String]) -> Option<i32> {
    if options.iter().any(|arg| arg == "--board") {
        return Some(run());
    }
    if options.iter().any(|arg| arg == "--board-login") {
        return Some(login());
    }
    if options.iter().any(|arg| arg == "--board-notice") {
        notice();
        return Some(0);
    }
    None
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |now| now.as_secs() as i64)
}

/// This account: its login, its user id
fn me() -> (String, u32) {
    let uid = std::fs::metadata("/proc/self").map_or(u32::MAX, |metadata| metadata.uid());
    (std::env::var("USER").unwrap_or_default(), uid)
}

/// The boxes there are: this account's (None: it takes no part) and the
/// others', by login and user id
fn boxes(login: &str, uid: u32) -> (Option<PathBuf>, Vec<(String, u32)>) {
    let mut mine = None;
    let mut others = Vec::new();
    for entry in std::fs::read_dir(family_board::BOXES)
        .into_iter()
        .flatten()
        .flatten()
    {
        let Ok(metadata) = std::fs::symlink_metadata(entry.path()) else {
            continue;
        };
        let Some(user) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if !metadata.is_dir() || family_board::box_of(&user).is_none() {
            continue;
        }
        if user == login && metadata.uid() == uid {
            mine = Some(entry.path());
        } else if metadata.uid() != uid {
            others.push((user, metadata.uid()));
        }
    }
    others.sort();
    (mine, others)
}

/// The notes waiting in this account's box (none without a box)
fn waiting() -> Vec<Note> {
    let (login, uid) = me();
    let (mine, others) = boxes(&login, uid);
    let authors: BTreeSet<u32> = others.iter().map(|(_, uid)| *uid).collect();
    mine.and_then(|dir| family_board::read(&dir, uid, &authors, now()).ok())
        .map(|contents| contents.notes)
        .unwrap_or_default()
}

/// At sign-in: nothing without a note waiting; else the window, or the
/// notification when the person chose it or when the first steps tour
/// opens (the board never covers it)
fn login() -> i32 {
    if waiting().is_empty() || state::window_open() {
        return 0;
    }
    if state::quiet() || crate::system::tour_opens() {
        notice();
        return 0;
    }
    run()
}

/// One notification for the notes not announced yet, unless the window
/// shows them. Its button opens the window. Once it closes, the box is
/// read again: a note that came meanwhile gets its own (the path unit does
/// not watch while this runs).
fn notice() {
    loop {
        if state::window_open() {
            return;
        }
        let notes = waiting();
        let mut announced = state::announced();
        let present: BTreeSet<String> = notes.iter().map(|note| note.id.clone()).collect();
        announced.retain(|id| present.contains(id));
        let fresh: Vec<&Note> = notes
            .iter()
            .filter(|note| !announced.contains(&note.id))
            .collect();
        state::save_announced(&present);
        if fresh.is_empty() {
            return;
        }
        let (login, uid) = me();
        tell_shown(&fresh, &boxes(&login, uid).1);
        if notify(&notice_text(&notes)) {
            open_window();
            return;
        }
    }
}

/// Tells the authors of notes just announced or shown in the window that
/// they were: their board says "Received" (`others`: the boxes, by login
/// and user id)
fn tell_shown(notes: &[&Note], others: &[(String, u32)]) {
    for note in notes {
        let Some((user, uid)) = others.iter().find(|(_, uid)| *uid == note.from) else {
            continue;
        };
        if let Some(dir) = family_board::box_of(user)
            && let Err(error) = family_board::drop_seen(&dir, *uid, &note.id)
        {
            eprintln!("Family board: the author could not be told: {error}");
        }
    }
}

/// "A new note from Paul.", "2 new notes, from Paul and Marie."
fn notice_text(notes: &[Note]) -> String {
    let (login, uid) = me();
    let (_, others) = boxes(&login, uid);
    let mut names: Vec<String> = Vec::new();
    for note in notes {
        let name = others
            .iter()
            .find(|(_, author)| *author == note.from)
            .map(|(user, _)| crate::system::first_name_of(user))
            .unwrap_or_default();
        if !name.is_empty() && !names.contains(&name) {
            names.push(name);
        }
    }
    let names = crate::tools_backup::joined(&names);
    match notes.len() {
        1 => fill(tr("A new note from {}."), &names),
        count => tr_n(
            "{} new note, from {}.",
            "{} new notes, from {}.",
            count as u64,
        )
        .replacen("{}", &count.to_string(), 1)
        .replacen("{}", &names, 1),
    }
}

/// The notification, waiting for it to close: whether its button was
/// pressed
fn notify(body: &str) -> bool {
    let action = format!("open={}", tr("Read"));
    let output = std::process::Command::new("notify-send")
        .args([
            "--app-name",
            tr("Family board"),
            "--icon",
            ICON,
            "--action",
            &action,
            "--wait",
            tr("Family board"),
            body,
        ])
        .stdin(std::process::Stdio::null())
        .output();
    match output {
        Ok(output) => String::from_utf8_lossy(&output.stdout).trim() == "open",
        Err(error) => {
            eprintln!("notify-send: {error}");
            false
        }
    }
}

/// Opens the window from a user service: as a unit of its own, so that it
/// stays open once the service ends
fn open_window() {
    let started = std::process::Command::new("systemd-run")
        .args(["--user", "--quiet", "--collect", "--", TOOLS, "--board"])
        .stdin(std::process::Stdio::null())
        .status();
    if !started.is_ok_and(|status| status.success()) {
        crate::common::spawn(TOOLS, &["--board"]);
    }
}

/// The window's default size: notes sent still show under a few received
const SIZE: (f32, f32) = (480.0, 760.0);

fn run() -> i32 {
    let settings = Settings::default()
        .size(cosmic::iced::Size::new(SIZE.0, SIZE.1))
        .size_limits(Limits::NONE.min_width(440.0).min_height(340.0));
    match cosmic::app::run::<Board>(settings, ()) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("Family board: {error}");
            1
        }
    }
}

/// Someone else who takes part, as the board shows them
#[derive(Clone, Debug)]
pub struct Person {
    pub user: String,
    pub uid: u32,
    pub name: String,
    pub picture: Option<cosmic::widget::image::Handle>,
}

/// Who a note goes to
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum To {
    All,
    One(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Home,
    Write,
}

/// Why this account has no board
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Without {
    /// Alone on the computer, or the only one taking part
    Alone,
    /// A child whose parent turned it off
    TurnedOff,
    /// No box yet: made at the next start
    NotReady,
}

#[derive(Clone, Debug)]
pub enum Message {
    Refresh,
    Write(Option<u32>),
    To(To),
    Edit(text_editor::Action),
    Leave,
    Back,
    Read(String),
    /// A note sent: asks first, as it leaves the others' boards
    Remove(usize),
    KeepNote,
    ConfirmRemove(usize),
    /// Notes sent, written again after it did not work
    SaveSent,
    Quiet(bool),
    Page(PageKey),
    /// The "?": this window's part of the guide
    Help,
    Card(CardMessage),
}

pub struct Board {
    core: Core,
    login: String,
    uid: u32,
    my_box: Option<PathBuf>,
    pub(crate) people: Vec<Person>,
    pub(crate) notes: Vec<Note>,
    pub(crate) sent: Vec<Sent>,
    /// The notes shown, as last written to board-announced
    shown: BTreeSet<String>,
    pub(crate) page: Page,
    pub(crate) to: Option<To>,
    pub(crate) editor: text_editor::Content<cosmic::Renderer>,
    pub(crate) problem: Option<String>,
    pub(crate) quiet: bool,
    /// Now and the moments shown (notes written, read), in local time
    today: Option<Local>,
    times: BTreeMap<i64, Local>,
    /// The minute they were read at
    minute: i64,
    /// Why there is no board here, as last read (None: there is one)
    without: Option<Without>,
    /// The note sent whose removal is asked
    pub(crate) removing: Option<usize>,
    cards: Vec<Card<Message>>,
}

impl Board {
    /// Why there is no board here (None: there is one)
    pub(crate) fn without(&self) -> Option<Without> {
        self.without
    }

    /// The same, read again (refresh(): not from the drawing, as it may
    /// list the accounts)
    fn find_without(&self) -> Option<Without> {
        if self.my_box.is_some() && !self.people.is_empty() {
            return None;
        }
        let rules = sterenn_apps::parental_rules::Rules::load(&self.login);
        Some(if rules.is_some_and(|rules| !rules.board) {
            Without::TurnedOff
        } else if self.my_box.is_some() || people_count() < 2 {
            Without::Alone
        } else {
            Without::NotReady
        })
    }

    pub(crate) fn person(&self, uid: u32) -> Option<&Person> {
        self.people.iter().find(|person| person.uid == uid)
    }

    /// Reads the boxes again: who takes part, the notes waiting, the
    /// receipts of the notes left
    fn refresh(&mut self) {
        let now = now();
        let (mine, others) = boxes(&self.login, self.uid);
        // The names and pictures of the people already known stay
        let known = std::mem::take(&mut self.people);
        self.people = others
            .into_iter()
            .map(|(user, uid)| {
                known
                    .iter()
                    .find(|person| person.user == user && person.uid == uid)
                    .cloned()
                    .unwrap_or_else(|| Person {
                        name: crate::system::first_name_of(&user),
                        picture: crate::tools_account::picture(&user, crate::style::PICTURE),
                        user,
                        uid,
                    })
            })
            .collect();
        self.my_box = mine;
        self.without = self.find_without();
        let authors: BTreeSet<u32> = self.people.iter().map(|person| person.uid).collect();
        let contents = self
            .my_box
            .as_ref()
            .and_then(|dir| family_board::read(dir, self.uid, &authors, now).ok());
        let mut changed = state::expire(&mut self.sent, now);
        if let (Some(dir), Some(contents)) = (&self.my_box, &contents) {
            changed |= state::apply_receipts(&mut self.sent, &contents.receipts, dir);
        }
        if changed && let Err(error) = state::save_sent(&self.sent) {
            eprintln!("Family board: {error}");
        }
        self.notes = contents.map(|contents| contents.notes).unwrap_or_default();
        let shown: BTreeSet<String> = self.notes.iter().map(|note| note.id.clone()).collect();
        if shown != self.shown {
            let fresh: Vec<&Note> = self
                .notes
                .iter()
                .filter(|note| !self.shown.contains(&note.id))
                .collect();
            let others: Vec<(String, u32)> = self
                .people
                .iter()
                .map(|person| (person.user.clone(), person.uid))
                .collect();
            tell_shown(&fresh, &others);
            state::save_announced(&shown);
            self.shown = shown;
        }
        self.read_times(now);
    }

    /// The local times of the moments shown, read again when they change,
    /// and once a minute ("Today" turns into "Yesterday" at midnight)
    fn read_times(&mut self, now: i64) {
        let mut moments: BTreeSet<i64> = self.notes.iter().map(|note| note.written).collect();
        for entry in &self.sent {
            moments.insert(entry.at);
            moments.extend(entry.copies.iter().filter_map(|copy| copy.read));
        }
        let known: BTreeSet<i64> = self.times.keys().copied().collect();
        if known == moments && self.minute == now / 60 && self.today.is_some() {
            return;
        }
        let asked: Vec<u64> = std::iter::once(now)
            .chain(moments.iter().copied())
            .map(|moment| u64::try_from(moment).unwrap_or_default())
            .collect();
        let mut local = status::local(&asked).into_iter();
        self.today = local.next();
        self.times = moments.into_iter().zip(local).collect();
        self.minute = now / 60;
    }

    /// "Today at 7:42" (empty when the time could not be read)
    pub(crate) fn said(&self, moment: i64) -> String {
        match (&self.today, self.times.get(&moment)) {
            (Some(today), Some(then)) => crate::tools_backup::said(today, then),
            _ => String::new(),
        }
    }

    /// "7:58" when it was today, else None
    pub(crate) fn clock_today(&self, moment: i64) -> Option<String> {
        let (today, then) = (self.today.as_ref()?, self.times.get(&moment)?);
        (today.day == then.day).then(|| then.clock.clone())
    }

    /// Leaves the note written, in the box of each person it is for
    fn leave(&mut self) {
        let Some(to) = self.to else {
            self.problem = Some(tr("Choose who it is for.").to_owned());
            return;
        };
        let Some(text) = family_board::valid_text(&self.editor.text()) else {
            self.problem = Some(tr("Write a few words first.").to_owned());
            return;
        };
        let people: Vec<Person> = match to {
            To::All => self.people.clone(),
            To::One(uid) => self.person(uid).cloned().into_iter().collect(),
        };
        if let Some(full) = people
            .iter()
            .find(|person| state::waiting_for(&self.sent, person.uid) >= PENDING)
        {
            self.problem = Some(fill(
                tr("{} already has 10 notes from you waiting. Wait until some are read."),
                &full.name,
            ));
            return;
        }
        let all = to == To::All;
        let copies: Vec<Copy> = people
            .iter()
            .filter_map(|person| {
                let dir = family_board::box_of(&person.user)?;
                match family_board::drop_note(&dir, person.uid, all, &text) {
                    Ok(id) => Some(Copy {
                        user: person.user.clone(),
                        uid: person.uid,
                        id,
                        seen: None,
                        read: None,
                    }),
                    Err(error) => {
                        eprintln!("Family board: a note could not be left: {error}");
                        None
                    }
                }
            })
            .collect();
        if copies.is_empty() {
            self.problem = Some(tr("The note could not be left. Try again.").to_owned());
            return;
        }
        self.sent.insert(
            0,
            Sent {
                all,
                text,
                at: now(),
                copies,
            },
        );
        // Its time shows at once, not at the next change of the boxes
        self.read_times(now());
        // (left on the boards, but not kept in Notes sent)
        if let Err(error) = state::save_sent(&self.sent) {
            self.failed("Leave the note", &error.to_string(), Message::SaveSent);
        }
        self.back();
    }

    /// The note read: out of the box, and its author told
    fn read(&mut self, id: &str) {
        let Some(note) = self.notes.iter().find(|note| note.id == id).cloned() else {
            return;
        };
        if let Some(dir) = &self.my_box
            && let Err(error) = family_board::remove(dir, id, family_board::Kind::Note)
        {
            self.failed(
                "Family board|Read",
                &error.to_string(),
                Message::Read(id.to_owned()),
            );
            return;
        }
        if let Some(author) = self.person(note.from)
            && let Some(dir) = family_board::box_of(&author.user)
            && let Err(error) = family_board::drop_receipt(&dir, author.uid, id)
        {
            eprintln!("Family board: the author could not be told: {error}");
        }
        self.notes.retain(|note| note.id != id);
    }

    /// What did not work, in the card every window uses
    fn failed(&mut self, title: &'static str, error: &str, retry: Message) {
        eprintln!("Family board: {error}");
        self.cards
            .push(Card::new(tr(title), failure::local(error), retry));
    }

    /// The page with the notes, the note written left out
    fn back(&mut self) {
        self.page = Page::Home;
        self.to = None;
        self.editor = text_editor::Content::new();
        self.problem = None;
    }

    /// An edit of the note, kept within MAX_CHARS characters and
    /// MAX_LINES lines: what is pasted is cut to fit
    fn edit(&mut self, action: text_editor::Action) {
        let mut action = action;
        if let text_editor::Action::Edit(edit) = &action {
            let text = self.editor.text();
            let selected = self.editor.selection().unwrap_or_default();
            let room = (MAX_CHARS + selected.chars().count()).saturating_sub(text.chars().count());
            let lines_left = MAX_LINES
                .saturating_sub(self.editor.line_count())
                .saturating_add(selected.matches('\n').count());
            match edit {
                Edit::Insert(_) if room == 0 => return,
                Edit::Enter if room == 0 || lines_left == 0 => return,
                Edit::Indent | Edit::Unindent => return,
                Edit::Paste(pasted) => {
                    let mut breaks = 0;
                    let fitted: String = pasted
                        .chars()
                        .map(|c| {
                            let keep = c == '\n' && breaks < lines_left;
                            breaks += usize::from(keep);
                            if c.is_control() && !keep { ' ' } else { c }
                        })
                        .take(room)
                        .collect();
                    action = text_editor::Action::Edit(Edit::Paste(Arc::new(fitted)));
                }
                _ => {}
            }
        }
        self.editor.perform(action);
        self.problem = None;
    }
}

/// The people's accounts of the computer
fn people_count() -> usize {
    let passwd = std::process::Command::new("getent")
        .arg("passwd")
        .output()
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
        .unwrap_or_default();
    family_board::people(&passwd).len()
}

/// What the board's tick looks at: the boxes' folder (an account comes or
/// goes), this account's box (a note or a receipt arrives) and the minute
/// (the times shown, a week's end)
fn stamp(login: &str) -> (Option<SystemTime>, Option<SystemTime>, u64) {
    let changed = |path: &Path| {
        std::fs::metadata(path)
            .and_then(|data| data.modified())
            .ok()
    };
    let minute = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() / 60);
    let mine = family_board::box_of(login).and_then(|path| changed(&path));
    (changed(Path::new(family_board::BOXES)), mine, minute)
}

/// Refresh, only when the stamp moved: a tick that finds nothing new does
/// not redraw the window
fn changes(login: &std::sync::Arc<str>) -> impl Stream<Item = Message> + use<> {
    let login = login.to_string();
    cosmic::iced::stream::channel(1, async move |mut output| {
        let mut last = stamp(&login);
        loop {
            tokio::time::sleep(EVERY).await;
            let now = stamp(&login);
            if now != last {
                last = now;
                if output.send(Message::Refresh).await.is_err() {
                    return;
                }
            }
        }
    })
}

impl Application for Board {
    type Executor = executor::Default;
    type Flags = ();
    type Message = Message;
    const APP_ID: &'static str = "io.github.sterenn_os.Board";

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(core: Core, _: ()) -> (Self, Task<Message>) {
        let (login, uid) = me();
        let mut app = Board {
            core,
            login,
            uid,
            my_box: None,
            people: Vec::new(),
            notes: Vec::new(),
            sent: state::load_sent(),
            shown: state::announced(),
            page: Page::Home,
            to: None,
            editor: text_editor::Content::new(),
            problem: None,
            quiet: state::quiet(),
            today: None,
            times: BTreeMap::new(),
            minute: 0,
            without: None,
            removing: None,
            cards: Vec::new(),
        };
        app.refresh();
        state::mark_window(Some(std::process::id()));
        let title = match app.core.main_window_id() {
            Some(id) => app.set_window_title(tr("Family board").to_owned(), id),
            None => Task::none(),
        };
        (app, title)
    }

    /// Escape and Back: the question taken back, else from the note being
    /// written to the notes
    fn on_escape(&mut self) -> Task<Message> {
        if self.removing.is_some() {
            return self.update(Message::KeepNote);
        }
        self.update(Message::Back)
    }

    fn on_close_requested(&self, id: window::Id) -> Option<Message> {
        if self.core.main_window_id() == Some(id) {
            state::mark_window(None);
        }
        sterenn_apps::quit_if_main(&self.core, id);
        None
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Refresh => self.refresh(),
            Message::Help => sterenn_apps::open_guide("docs/family/#family-board"),
            Message::Write(to) => {
                self.page = Page::Write;
                self.to = to.map(To::One);
                self.problem = None;
                return cosmic::iced::widget::operation::focus(cosmic::widget::Id::new(view::NOTE));
            }
            Message::To(to) => {
                self.to = Some(to);
                self.problem = None;
            }
            Message::Edit(action) => self.edit(action),
            Message::Leave => self.leave(),
            Message::Back => self.back(),
            Message::Read(id) => self.read(&id),
            Message::Remove(at) => self.removing = (at < self.sent.len()).then_some(at),
            Message::KeepNote => self.removing = None,
            Message::ConfirmRemove(at) => {
                self.removing = None;
                if at < self.sent.len() {
                    let entry = self.sent.remove(at);
                    state::take_out(&entry);
                    if let Err(error) = state::save_sent(&self.sent) {
                        self.failed("Remove", &error.to_string(), Message::SaveSent);
                    }
                }
            }
            Message::Quiet(quiet) => match state::set_quiet(quiet) {
                Ok(()) => self.quiet = quiet,
                Err(error) => self.failed(
                    "Open the board when I log in",
                    &error.to_string(),
                    Message::Quiet(quiet),
                ),
            },
            Message::SaveSent => {
                if let Err(error) = state::save_sent(&self.sent) {
                    self.failed("Notes sent", &error.to_string(), Message::SaveSent);
                }
            }
            Message::Page(key) => return page_keys::scroll(key),
            Message::Card(message) => {
                let Some(card) = self.cards.first_mut() else {
                    return Task::none();
                };
                match card.update(message) {
                    CardAction::None => {}
                    CardAction::Close => {
                        self.cards.remove(0);
                    }
                    CardAction::Retry(retry) => {
                        self.cards.remove(0);
                        return self.update(retry);
                    }
                }
            }
        }
        Task::none()
    }

    fn subscription(&self) -> Subscription<Message> {
        let back = event::listen_with(|event, status, _| {
            page_keys::is_back(&event, status).then_some(Message::Back)
        });
        Subscription::batch([
            back,
            page_keys::keys().map(Message::Page),
            Subscription::run_with(std::sync::Arc::<str>::from(self.login.as_str()), changes),
        ])
    }

    fn view(&self) -> Element<'_, Message> {
        sterenn_apps::space_key::like_enter(view::view(self))
    }

    fn dialog(&self) -> Option<Element<'_, Message>> {
        if let Some(card) = self.cards.first() {
            return Some(sterenn_apps::space_key::like_enter(
                card.dialog(Message::Card),
            ));
        }
        view::remove_dialog(self).map(sterenn_apps::space_key::like_enter)
    }
}

#[cfg(test)]
mod fits_tests {
    use super::*;
    use crate::fits_check;

    /// At the default size, in every language, for a family of four: three
    /// notes received, or one received and one sent, read by one of three
    /// and shown to another; then a note being written. More notes may
    /// scroll.
    #[test]
    fn no_page_scrolls() {
        fits_check::each_language("board::fits_tests::no_page_scrolls", || {
            crate::i18n::init(&crate::i18n::TOOLS);
            let (mut app, _) = Board::init(Core::default(), ());
            app.without = None;
            app.people = ["Léa", "Tom", "Maximilian"]
                .iter()
                .zip(1001..)
                .map(|(name, uid)| Person {
                    user: name.to_lowercase(),
                    uid,
                    name: (*name).to_owned(),
                    picture: None,
                })
                .collect();
            let long = "Mot ".repeat(15).trim_end().to_owned();
            app.notes = (0..3)
                .map(|at| family_board::Note {
                    id: format!("note-{at}"),
                    from: 1001 + at,
                    all: at == 0,
                    text: long.clone(),
                    written: 1_765_000_000 + i64::from(at) * 60,
                })
                .collect();
            app.sent = vec![state::Sent {
                all: true,
                text: long.clone(),
                at: 1_765_000_000,
                // (one read, one received, one not yet: the longest words)
                copies: (1001..1004)
                    .map(|uid| state::Copy {
                        user: format!("user{uid}"),
                        uid,
                        id: format!("sent-{uid}"),
                        seen: (uid < 1003).then_some(1_765_000_050),
                        read: (uid == 1001).then_some(1_765_000_100),
                    })
                    .collect(),
            }];
            let mut wrong = Vec::new();
            let sent = std::mem::take(&mut app.sent);
            fits_check::look(&mut wrong, &app, SIZE, "Three notes received");
            app.notes.truncate(1);
            app.sent = sent;
            fits_check::look(&mut wrong, &app, SIZE, "A note received, a note sent");
            let _ = app.update(Message::Write(None));
            fits_check::look(&mut wrong, &app, SIZE, "Write a note");
            wrong
        });
    }
}
