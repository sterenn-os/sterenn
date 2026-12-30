// Control Center: the family board, notes left between the accounts of
// this computer. The boxes and what a note may be are in family_board.rs,
// what the account keeps in board_state.rs, the window's look in
// board_view.rs, the notifications in watch_board.rs (the session's watch).
//
// sterenn-tools --board          the window
// sterenn-tools --board-login    at sign-in (autostart): the window, when
//                                notes wait

use crate::i18n::{fill, tr};
use crate::page_keys::{self, PageKey};
use cosmic::app::{Core, Settings, Task};
use cosmic::iced::futures::{SinkExt, Stream};
use cosmic::iced::{Event, Limits, Subscription, event, window};
use cosmic::widget::segmented_button;
use cosmic::widget::text_editor::{self, Edit};
use cosmic::{Application, ApplicationExt, Element, executor};
use state::{Copy, Received, Sent};
use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use sterenn_apps::backup_status::{self as status, Local};
use sterenn_apps::failure::{self, Card, CardAction, CardMessage};
use sterenn_apps::family_board::{self, MAX_CHARS, MAX_LINES, Note, PENDING};
use sterenn_apps::host;
use sterenn_apps::parental_rules::clock_set;
use sterenn_apps::style::Tabs;

#[path = "board_state.rs"]
pub mod state;
#[path = "board_view.rs"]
mod view;

/// The board's own symbol, its launcher's
pub const ICON: &str = "sterenn-board";
/// The box is read again this often while the window is open
const EVERY: Duration = Duration::from_secs(3);

pub const TEXTS: &[&str] = &[
    "Family board",
    "Notes left on this computer.",
    "Help on this app",
    // (the tabs, then the groups of notes received)
    "Family board|Received",
    "Family board|Sent",
    "Family board|New",
    "Family board|Already read",
    "No notes for now.",
    "Reply…",
    "Mark as read",
    "Remove",
    "To the whole family.",
    "{}, to the whole family",
    // {} is the start of the note it answers
    "In reply to “{}”",
    "For {}",
    "For the whole family",
    "Today at {}",
    "Yesterday at {}",
    "{weekday} at {time}",
    "{date} at {time}",
    "Not received yet.",
    "Received, not read yet.",
    "Read at {}.",
    "Read.",
    "Read by {}.",
    "Received by {}.",
    "Not received yet by {}.",
    "Write a note…",
    "Write a note",
    "It shows once the person is at the screen.",
    "Who is it for?",
    "The whole family",
    "The note",
    "{} character left.",
    "{} characters left.",
    "Once read, a note stays for 30 days.",
    "Cancel",
    "Leave the note",
    "Reply to {}",
    "Their note will be marked as read.",
    "Their note",
    "Your reply",
    "Reply",
    "Choose who it is for.",
    "Write a few words first.",
    "{} already has 10 notes from you waiting. Wait until some are read.",
    "The note could not be left. Try again.",
    "Open the board when I log in",
    "The family board is for computers with several accounts.",
    "A parent turned the family board off.",
    "The family board is not ready yet. It will be after the computer restarts.",
    "Remove…",
    "Remove this note?",
    "It also goes from the boards where it has not been read.",
    "It only goes from your own board.",
];

/// The board's command-line modes (None: not one of them)
pub fn command_line(options: &[String]) -> Option<i32> {
    if options.iter().any(|arg| arg == "--board") {
        return Some(run());
    }
    options.iter().any(|arg| arg == "--board-login").then(login)
}

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |now| now.as_secs() as i64)
}

/// This account: its login, its user id
pub fn me() -> (String, u32) {
    let uid = std::fs::metadata("/proc/self").map_or(u32::MAX, |metadata| metadata.uid());
    (std::env::var("USER").unwrap_or_default(), uid)
}

/// At sign-in: the window when notes wait. Nothing when the person turned
/// that off, or when the first steps tour opens (the board never covers
/// it): the session's watch then shows a notification.
fn login() -> i32 {
    if state::quiet() || crate::system::tour_opens() {
        return 0;
    }
    let (login, uid) = me();
    let boxes = family_board::boxes(&login, uid);
    let waiting = boxes
        .mine
        .and_then(|dir| family_board::read(&dir, uid, &boxes.others, now()).ok())
        .is_some_and(|contents| !contents.notes.is_empty());
    if waiting { run() } else { 0 }
}

/// The window's default size
pub(super) const SIZE: (f32, f32) = (480.0, 760.0);

fn run() -> i32 {
    let settings = Settings::default()
        .size(cosmic::iced::Size::new(SIZE.0, SIZE.1))
        .size_limits(Limits::NONE.min_width(440.0).min_height(340.0));
    // One window: started again (its launcher, a notification's button), it
    // comes to the front. Two would each write what the account keeps
    match cosmic::app::run_single_instance::<Board>(settings, Flags) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("Family board: {error}");
            1
        }
    }
}

/// The board starts with nothing to say to one already open
pub struct Flags;

impl cosmic::app::CosmicFlags for Flags {
    type SubCommand = String;
    type Args = Vec<String>;
}

/// Someone else with a box, as the board shows them
#[derive(Clone, Debug)]
pub struct Person {
    pub user: String,
    pub uid: u32,
    pub name: String,
    pub picture: Option<cosmic::widget::image::Handle>,
    /// A child whose parent turned the board off: its notes stay, none goes
    /// to it
    pub off: bool,
}

impl Person {
    fn is(&self, uid: u32, user: &str) -> bool {
        self.uid == uid && self.user == user
    }
}

/// Who a note goes to
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum To {
    All,
    One(u32),
}

/// The notes shown
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Received,
    Sent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Home,
    /// A note being written, or a reply (Board::answering)
    Write,
}

/// The note a reply answers
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answered {
    pub note: Note,
    /// Not read until the reply is left
    pub unread: bool,
}

/// Who a note is for, and its words
type Draft = (Option<To>, text_editor::Content<cosmic::Renderer>);

/// The note whose removal is asked, by its id (of its first copy, for one
/// sent)
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Removing {
    Received(String),
    Sent(String),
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
    Tab(segmented_button::Entity),
    Write,
    /// The page where the note of this id is answered
    Reply(String),
    To(To),
    Edit(text_editor::Action),
    Leave,
    /// Escape, or the link above the title: what is written stays for the
    /// next time
    Back,
    /// What is written is not wanted any more
    Cancel,
    Read(String),
    /// Asks first
    Remove(Removing),
    KeepNote,
    ConfirmRemove(Removing),
    /// The notes kept, written again after it did not work
    Save,
    /// The window came to the front, or left it
    Front(window::Id, bool),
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
    /// The notes waiting to be read
    pub(crate) notes: Vec<Note>,
    /// Those read, the latest left first
    pub(crate) received: Vec<Received>,
    pub(crate) sent: Vec<Sent>,
    pub(crate) page: Page,
    pub(crate) tabs: segmented_button::SingleSelectModel,
    pub(crate) tab: Tab,
    pub(crate) to: Option<To>,
    pub(crate) answering: Option<Answered>,
    pub(crate) editor: text_editor::Content<cosmic::Renderer>,
    /// What was written and not left, until the window closes, by the note
    /// it answers (None: a note of its own)
    drafts: BTreeMap<Option<String>, Draft>,
    pub(crate) problem: Option<String>,
    pub(crate) quiet: bool,
    /// Now and the moments shown (notes written, read), in local time
    today: Option<Local>,
    times: BTreeMap<i64, Local>,
    /// The minute they were read at
    minute: i64,
    /// Why there is no board here, as last read (None: there is one)
    without: Option<Without>,
    pub(crate) removing: Option<Removing>,
    /// Whether the window is in front, and what the session's watch was
    /// last told (state::set_in_view)
    front: bool,
    in_view: bool,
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
        let empty = self.notes.is_empty() && self.received.is_empty() && self.sent.is_empty();
        if self.my_box.is_some() && (self.someone() || !empty) {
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

    /// The person of a note kept in the account: a new account can have
    /// the user id of one that was removed
    pub(crate) fn person_of(&self, uid: u32, user: &str) -> Option<&Person> {
        self.people.iter().find(|person| person.is(uid, user))
    }

    /// The people a note can go to
    pub(crate) fn takers(&self) -> impl Iterator<Item = &Person> {
        self.people.iter().filter(|person| !person.off)
    }

    /// Whether a note can go to someone
    pub(crate) fn someone(&self) -> bool {
        self.takers().next().is_some()
    }

    /// Reads the boxes again: who has one, the notes waiting, the receipts
    /// of the notes left
    fn refresh(&mut self) {
        let now = now();
        let boxes = family_board::boxes(&self.login, self.uid);
        // (before the receipts: see state::gone)
        let gone = state::gone(&self.sent);
        let contents = boxes
            .mine
            .as_ref()
            .and_then(|dir| family_board::read(dir, self.uid, &boxes.others, now).ok());
        // The names and pictures of the people already known stay
        let known = std::mem::take(&mut self.people);
        self.people = boxes
            .others
            .into_iter()
            .map(|other| {
                let off = other.off.is_some();
                match known
                    .iter()
                    .find(|person| person.is(other.uid, &other.user))
                {
                    Some(person) => Person {
                        off,
                        ..person.clone()
                    },
                    None => Person {
                        name: crate::system::first_name_of(&other.user),
                        picture: crate::tools_account::picture(&other.user, crate::style::PICTURE),
                        user: other.user,
                        uid: other.uid,
                        off,
                    },
                }
            })
            .collect();
        self.my_box = boxes.mine;
        let clock_set = std::cell::LazyCell::new(clock_set);
        let mut changed = state::expire_sent(&mut self.sent, now, || *clock_set);
        if let (Some(dir), Some(contents)) = (&self.my_box, &contents) {
            changed |= state::apply_receipts(&mut self.sent, &contents.receipts, dir);
            changed |= state::leave_out(&mut self.sent, &gone);
        }
        if changed && let Err(error) = state::save_sent(&self.sent) {
            eprintln!("Family board: {error}");
        }
        if state::expire_received(&mut self.received, now, || *clock_set)
            && let Err(error) = state::save_received(&self.received)
        {
            eprintln!("Family board: {error}");
        }
        self.notes = contents.map(|contents| contents.notes).unwrap_or_default();
        // A note read whose file could not be taken out: again
        let (read, waiting) = std::mem::take(&mut self.notes)
            .into_iter()
            .partition(|note| self.received.iter().any(|kept| kept.note.id == note.id));
        self.notes = waiting;
        self.take_out_read(&read);
        self.without = self.find_without();
        self.read_times(now);
    }

    /// Takes notes that were read out of this account's box
    fn take_out_read(&self, read: &[Note]) {
        for note in read {
            if let Some(dir) = &self.my_box
                && let Err(error) = family_board::remove(dir, &note.id, family_board::Kind::Note)
            {
                eprintln!("Family board: a note could not be taken out: {error}");
            }
        }
    }

    /// The local times of the moments shown, read again when they change,
    /// and once a minute ("Today" turns into "Yesterday" at midnight)
    fn read_times(&mut self, now: i64) {
        let mut moments: BTreeSet<i64> = self.notes.iter().map(|note| note.written).collect();
        moments.extend(self.received.iter().map(|entry| entry.note.written));
        moments.extend(self.answering.iter().map(|answered| answered.note.written));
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
            (Some(today), Some(then)) => view::said(today, then),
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
        let to = self
            .answering
            .as_ref()
            .map_or(self.to, |answered| Some(To::One(answered.note.from)));
        let Some(to) = to else {
            self.problem = Some(tr("Choose who it is for.").to_owned());
            return;
        };
        let Some(text) = family_board::valid_text(&self.editor.text()) else {
            self.problem = Some(tr("Write a few words first.").to_owned());
            return;
        };
        let all = to == To::All;
        let people: Vec<Person> = self
            .takers()
            .filter(|person| all || to == To::One(person.uid))
            .cloned()
            .collect();
        // A note to the whole family takes the place of the oldest one
        // still unread: an account nobody opens does not stop the others'
        let full: Vec<&Person> = people
            .iter()
            .filter(|person| state::waiting_for(&self.sent, person.uid) >= PENDING)
            .collect();
        if let Some(full) = full
            .iter()
            .find(|person| !(all && state::has_family_note(&self.sent, person.uid)))
        {
            self.problem = Some(fill(
                tr("{} already has 10 notes from you waiting. Wait until some are read."),
                &full.name,
            ));
            return;
        }
        for person in full {
            state::make_room(&mut self.sent, person.uid);
        }
        let answers = self
            .answering
            .as_ref()
            .map(|answered| answered.note.text.clone());
        let copies: Vec<Copy> = people
            .iter()
            .filter_map(|person| {
                let dir = family_board::box_of(&person.user)?;
                match family_board::drop_note(&dir, person.uid, all, &text, answers.as_deref()) {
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
                answers,
                at: now(),
                copies,
            },
        );
        // (left on the boards, but not kept among the notes sent)
        if let Err(error) = state::save_sent(&self.sent) {
            self.failed("Leave the note", &error.to_string(), Message::Save);
        }
        let answered = self.answering.take().filter(|answered| answered.unread);
        if let Some(answered) = answered {
            self.read(&answered.note.id);
        }
        // Its time shows at once, not at the next change of the boxes
        self.read_times(now());
        self.back();
        self.show(Tab::Sent);
    }

    /// The note read: kept by this account, its author told, then out of
    /// the box (state::gone counts on this order)
    fn read(&mut self, id: &str) {
        let Some(at) = self.notes.iter().position(|note| note.id == id) else {
            return;
        };
        let note = self.notes[at].clone();
        let author = self.person(note.from).cloned();
        let kept = Received {
            user: author
                .as_ref()
                .map(|author| author.user.clone())
                .unwrap_or_default(),
            note: note.clone(),
            read: now(),
        };
        // (the latest left first)
        let place = self
            .received
            .partition_point(|other| other.note.written > note.written);
        self.received.insert(place, kept);
        if let Err(error) = state::save_received(&self.received) {
            self.received.remove(place);
            self.failed(
                "Mark as read",
                &error.to_string(),
                Message::Read(id.to_owned()),
            );
            return;
        }
        if let Some(author) = author
            && let Some(dir) = family_board::box_of(&author.user)
            && let Err(error) = family_board::drop_receipt(&dir, author.uid, id)
        {
            eprintln!("Family board: the author could not be told: {error}");
        }
        self.take_out_read(&[note]);
        self.notes.remove(at);
    }

    /// Removes a note from this account's board, and one sent from the
    /// boards of those who have not read it
    fn remove(&mut self, removing: &Removing) {
        match removing {
            Removing::Received(id) => self.received.retain(|entry| entry.note.id != *id),
            Removing::Sent(id) => {
                let Some(at) = self.sent.iter().position(|entry| entry.is(id)) else {
                    return;
                };
                state::take_out(&self.sent.remove(at).copies);
            }
        }
        self.save("Remove");
    }

    /// Writes the notes kept, `title` naming what was asked
    fn save(&mut self, title: &'static str) {
        let saved = state::save_sent(&self.sent).and(state::save_received(&self.received));
        if let Err(error) = saved {
            self.failed(title, &error.to_string(), Message::Save);
        }
    }

    /// The page where a note, waiting or read, is answered
    fn reply(&mut self, id: &str) -> Task<Message> {
        let waiting = self.notes.iter().find(|note| note.id == id);
        let read = self.received.iter().map(|entry| &entry.note);
        let Some(note) = waiting.or_else(|| read.into_iter().find(|note| note.id == id)) else {
            return Task::none();
        };
        self.answering = Some(Answered {
            note: note.clone(),
            unread: waiting.is_some(),
        });
        self.write()
    }

    /// The page where a note is written, its field ready for the keyboard
    fn write(&mut self) -> Task<Message> {
        self.page = Page::Write;
        self.problem = None;
        if let Some((to, editor)) = self.drafts.remove(&self.answers()) {
            let there = |to: &To| self.takers().any(|person| *to == To::One(person.uid));
            self.to = to.filter(|to| *to == To::All || there(to));
            self.editor = editor;
        }
        focus_note()
    }

    /// The note that the one being written answers
    fn answers(&self) -> Option<String> {
        self.answering
            .as_ref()
            .map(|answered| answered.note.id.clone())
    }

    /// Keeps what is written for the next time, when it is anything
    fn keep_draft(&mut self) {
        if !self.editor.text().trim().is_empty() {
            let draft = (self.to, std::mem::take(&mut self.editor));
            self.drafts.insert(self.answers(), draft);
        }
    }

    fn show(&mut self, tab: Tab) {
        let entity = self
            .tabs
            .iter()
            .find(|entity| self.tabs.data::<Tab>(*entity) == Some(&tab));
        if let Some(entity) = entity {
            self.tabs.choose(entity);
            self.tab = tab;
        }
    }

    /// Tells the session's watch when the notes received come before the
    /// person's eyes, or leave them
    fn tell_in_view(&mut self) {
        let in_view = self.front && self.page == Page::Home && self.tab == Tab::Received;
        if in_view != self.in_view {
            self.in_view = in_view;
            state::set_in_view(in_view);
        }
    }

    fn handle(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Refresh => self.refresh(),
            Message::Help => sterenn_apps::open_guide("docs/family/#family-board"),
            Message::Tab(entity) => {
                if let Some(tab) = self.tabs.data::<Tab>(entity).copied() {
                    self.show(tab);
                }
            }
            Message::Write => return self.write(),
            Message::Reply(id) => return self.reply(&id),
            Message::To(to) => {
                self.to = Some(to);
                self.problem = None;
                return focus_note();
            }
            Message::Edit(action) => self.edit(action),
            Message::Leave => self.leave(),
            // (over the page: what did not work, then the question)
            Message::Back if !self.cards.is_empty() => failure::step_back(&mut self.cards),
            Message::Back if self.removing.is_some() => self.removing = None,
            Message::Back => {
                self.keep_draft();
                self.back();
            }
            Message::Cancel => self.back(),
            Message::Read(id) => self.read(&id),
            Message::Remove(removing) => self.removing = Some(removing),
            Message::KeepNote => self.removing = None,
            Message::ConfirmRemove(removing) => {
                self.removing = None;
                self.remove(&removing);
            }
            Message::Quiet(quiet) => match state::set_quiet(quiet) {
                Ok(()) => self.quiet = quiet,
                Err(error) => self.failed(
                    "Open the board when I log in",
                    &error.to_string(),
                    Message::Quiet(quiet),
                ),
            },
            Message::Save => self.save("Family board"),
            Message::Front(id, front) => {
                if self.core.main_window_is(id) {
                    self.front = front;
                }
            }
            Message::Page(key) => return page_keys::scroll(key, Message::Page),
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
                        return self.handle(retry);
                    }
                }
            }
        }
        Task::none()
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
        self.answering = None;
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
/// goes), the boards turned off or on, this account's box (a note or a
/// receipt arrives) and the minute (the times shown, 30 days gone)
fn stamp(login: &str) -> ([Option<SystemTime>; 3], u64) {
    let changed = |path: &Path| {
        std::fs::metadata(path)
            .and_then(|data| data.modified())
            .ok()
    };
    let minute = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() / 60);
    let folders = [
        changed(&host::file(family_board::BOXES)),
        changed(&host::file(family_board::OFF)),
        family_board::box_of(login).and_then(|path| changed(&path)),
    ];
    (folders, minute)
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

/// Puts the keyboard in the note
fn focus_note() -> Task<Message> {
    cosmic::iced::widget::operation::focus(cosmic::widget::Id::new(view::NOTE))
}

impl Application for Board {
    type Executor = executor::Default;
    type Flags = Flags;
    type Message = Message;
    const APP_ID: &'static str = "io.github.sterenn_os.Board";

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(core: Core, _: Flags) -> (Self, Task<Message>) {
        let (login, uid) = me();
        let tabs = segmented_button::Model::builder()
            .insert(|tab| {
                tab.text(tr("Family board|Received"))
                    .data(Tab::Received)
                    .activate()
            })
            .insert(|tab| tab.text(tr("Family board|Sent")).data(Tab::Sent))
            .build()
            .marked();
        let mut app = Board {
            core,
            login,
            uid,
            my_box: None,
            people: Vec::new(),
            notes: Vec::new(),
            received: state::load_received(),
            sent: state::load_sent(),
            page: Page::Home,
            tabs,
            tab: Tab::Received,
            to: None,
            answering: None,
            editor: text_editor::Content::new(),
            drafts: BTreeMap::new(),
            problem: None,
            quiet: state::quiet(),
            today: None,
            times: BTreeMap::new(),
            minute: 0,
            without: None,
            removing: None,
            front: false,
            in_view: false,
            cards: Vec::new(),
        };
        app.refresh();
        let title = match app.core.main_window_id() {
            Some(id) => app.set_window_title(tr("Family board").to_owned(), id),
            None => Task::none(),
        };
        app.set_header_title(tr("Family board").to_owned());
        (app, title)
    }

    /// Escape and Back: the question taken back, else from the note being
    /// written to the notes
    fn on_escape(&mut self) -> Task<Message> {
        self.update(Message::Back)
    }

    fn on_close_requested(&self, id: window::Id) -> Option<Message> {
        if self.core.main_window_is(id) {
            state::set_in_view(false);
        }
        sterenn_apps::quit_if_main(&self.core, id);
        None
    }

    /// Started again: the notes received come to the front, but a note
    /// being written stays
    fn dbus_activation(&mut self, _: cosmic::dbus_activation::Message) -> Task<Message> {
        if self.editor.text().trim().is_empty() {
            self.back();
        }
        self.show(Tab::Received);
        self.tell_in_view();
        sterenn_apps::front::to_front(&self.core, Self::APP_ID)
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        let task = self.handle(message);
        self.tell_in_view();
        task
    }

    fn subscription(&self) -> Subscription<Message> {
        let back = event::listen_with(|event, status, _| {
            page_keys::is_back(&event, status).then_some(Message::Back)
        });
        let front = event::listen_with(|event, _, id| match event {
            Event::Window(window::Event::Focused) => Some(Message::Front(id, true)),
            Event::Window(window::Event::Unfocused) => Some(Message::Front(id, false)),
            _ => None,
        });
        Subscription::batch([
            back,
            front,
            page_keys::keys().map(Message::Page),
            Subscription::run_with(std::sync::Arc::<str>::from(self.login.as_str()), changes),
        ])
    }

    fn view(&self) -> Element<'_, Message> {
        sterenn_apps::space_key::like_enter(view::view(self))
    }

    fn dialog(&self) -> Option<Element<'_, Message>> {
        if let Some(card) = self.cards.first() {
            return Some(sterenn_apps::space_key::in_dialog(
                card.dialog(Message::Card),
            ));
        }
        view::remove_dialog(self).map(sterenn_apps::space_key::in_dialog)
    }
}

#[cfg(test)]
#[path = "board_tests.rs"]
mod fits_tests;

#[cfg(test)]
#[path = "board_use_tests.rs"]
mod use_tests;
