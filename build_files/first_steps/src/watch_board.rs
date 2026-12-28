// The session's watch: the notes that arrive on the family board (board.rs).
// A notification tells about them once this session is on screen and not
// locked, unless the board's window shows them, and the board of those who
// left them then says "Received". The one before it closes: every new note
// shows, whatever became of the last notification.

use super::{Notice, Notices};
use crate::board::{ICON, me, now, state};
use crate::i18n::{fill, tr, tr_n};
use std::collections::BTreeSet;
use std::time::Duration;
use sterenn_apps::family_board::{self, Note, Other};
use sterenn_apps::parental_news::Watch;
use tokio::sync::mpsc::UnboundedSender;
use tokio::time::Instant;

const TOOLS: &str = "/usr/libexec/sterenn-tools";
const LAUNCHER: &str = "io.github.sterenn_os.Board";

pub const TEXTS: &[&str] = &[
    // {} is a name, or several
    "A new note from {}.",
    "{} new note, from {}.",
    "{} new notes, from {}.",
    "Read",
];

/// How long the notes found at sign-in are left to the window, which opens
/// with them (sterenn-tools --board-login)
const SIGN_IN: Duration = Duration::from_secs(60);
/// The window reads the box every 3 seconds: a note is in it by then
const SHOWN: Duration = Duration::from_secs(4);
/// Between two looks at a window about to open
const OPENING: Duration = Duration::from_secs(2);
/// Before another try, when nothing shows notifications yet
const AGAIN: Duration = Duration::from_secs(15);

/// What the watch knows of the board
pub struct Board {
    login: String,
    uid: u32,
    /// The notification that tells about notes (0: none)
    notice: u32,
    /// The notes told already. Kept here too: a full disk does not make
    /// the watch tell them again
    told: BTreeSet<String>,
    /// Until when the notes found at sign-in are the window's, and these
    /// notes (None: the box was not read yet)
    sign_in: Instant,
    found: Option<BTreeSet<String>>,
    /// Since when the window shows the notes not told yet
    in_view: Option<Instant>,
    /// Notes wait for the session to come on screen
    waits: bool,
    next: Option<Instant>,
}

/// What becomes of the notes in the box
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    /// Every one was told
    Nothing,
    /// Not now: at `next`, or once the session is on screen (`waits`)
    Wait,
    /// The window showed them
    Shown,
    Notify,
}

impl Board {
    pub fn new() -> Board {
        let (login, uid) = me();
        let opens = !state::quiet() && !crate::system::tour_opens();
        let sign_in = Instant::now() + if opens { SIGN_IN } else { Duration::ZERO };
        Board::of(login, uid, state::announced(), sign_in)
    }

    fn of(login: String, uid: u32, told: BTreeSet<String>, sign_in: Instant) -> Board {
        Board {
            login,
            uid,
            notice: 0,
            told,
            sign_in,
            found: None,
            in_view: None,
            waits: false,
            next: None,
        }
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.next
    }

    /// The time to look again came
    pub async fn due(&mut self, notices: &Notices) {
        if self.next.is_some_and(|next| next <= Instant::now()) {
            self.look(notices).await;
        }
    }

    /// A login session changed: shown, left, locked, unlocked
    pub async fn session_changed(&mut self, notices: &Notices) {
        if self.waits {
            self.look(notices).await;
        }
    }

    /// The notification's button: the board's window
    pub fn action(&mut self, id: u32, action: &str) {
        if id != 0 && id == self.notice && action == "open" {
            self.notice = 0;
            open_window();
        }
    }

    /// Reads the box, and tells about the notes not told yet when someone
    /// can see it
    pub async fn look(&mut self, notices: &Notices) {
        let boxes = family_board::boxes(&self.login, self.uid);
        let notes = boxes
            .mine
            .and_then(|dir| family_board::read(&dir, self.uid, &boxes.others, now()).ok())
            .map(|contents| contents.notes)
            .unwrap_or_default();
        if notes.is_empty() {
            self.close(notices).await;
        }
        let present: BTreeSet<String> = notes.iter().map(|note| note.id.clone()).collect();
        let known = self.told.len();
        self.told.retain(|id| present.contains(id));
        if self.told.len() != known {
            state::save_announced(&self.told);
        }
        let now = Instant::now();
        let login = self.login.clone();
        let on_screen = || sterenn_apps::login_sessions::on_screen(&login);
        match self.step(now, &present, state::in_view(), on_screen) {
            Step::Nothing | Step::Wait => return,
            Step::Shown => {}
            Step::Notify => {
                self.close(notices).await;
                self.notice = notices
                    .show(&Notice {
                        app: tr("Family board"),
                        icon: ICON,
                        title: tr("Family board"),
                        body: &text(&names(&notes, &boxes.others), notes.len()),
                        button: Some(tr("Read")),
                        replaces: 0,
                        desktop_entry: Some(LAUNCHER),
                    })
                    .await;
                if self.notice == 0 {
                    self.next = Some(now + AGAIN);
                    return;
                }
            }
        }
        let fresh = notes.iter().filter(|note| !self.told.contains(&note.id));
        tell_shown(fresh, &boxes.others);
        self.told = present;
        state::save_announced(&self.told);
    }

    /// Closes the notification, if there is one
    async fn close(&mut self, notices: &Notices) {
        if self.notice != 0 {
            notices.close(std::mem::take(&mut self.notice)).await;
        }
    }

    /// What to do of the notes `present` in the box: `in_view` when the
    /// window shows them, `on_screen` asked only when it matters
    fn step(
        &mut self,
        now: Instant,
        present: &BTreeSet<String>,
        in_view: bool,
        on_screen: impl FnOnce() -> bool,
    ) -> Step {
        self.next = None;
        self.waits = false;
        let found = self.found.get_or_insert_with(|| present.clone());
        let mut fresh = present.difference(&self.told).peekable();
        if fresh.peek().is_none() {
            self.in_view = None;
            return Step::Nothing;
        }
        if !in_view && now < self.sign_in && fresh.all(|id| found.contains(id)) {
            self.next = Some(now + OPENING);
            return Step::Wait;
        }
        if !on_screen() {
            self.in_view = None;
            self.waits = true;
            return Step::Wait;
        }
        if !in_view {
            self.in_view = None;
            return Step::Notify;
        }
        let since = *self.in_view.get_or_insert(now);
        if now < since + SHOWN {
            self.next = Some(since + SHOWN);
            return Step::Wait;
        }
        self.in_view = None;
        Step::Shown
    }
}

/// Tells the authors of notes that these were shown: their board says
/// "Received"
fn tell_shown<'a>(notes: impl Iterator<Item = &'a Note>, others: &[Other]) {
    for note in notes {
        let Some(author) = others.iter().find(|other| other.uid == note.from) else {
            continue;
        };
        if let Some(dir) = family_board::box_of(&author.user)
            && let Err(error) = family_board::drop_seen(&dir, author.uid, &note.id)
        {
            eprintln!("Family board: the author could not be told: {error}");
        }
    }
}

/// The first names of those who left notes, each once
fn names(notes: &[Note], others: &[Other]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for note in notes {
        let author = others.iter().find(|other| other.uid == note.from);
        if let Some(author) = author {
            let name = crate::system::first_name_of(&author.user);
            if !name.is_empty() && !names.contains(&name) {
                names.push(name);
            }
        }
    }
    names
}

/// "A new note from Paul.", "2 new notes, from Paul and Marie."
fn text(names: &[String], count: usize) -> String {
    let names = crate::tools_backup::joined(names);
    match count {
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

/// Opens the window in a unit of its own, so that it does not end with this
/// service. One already open comes to the front.
fn open_window() {
    let started = std::process::Command::new("systemd-run")
        .args(["--user", "--quiet", "--collect", "--", TOOLS, "--board"])
        .stdin(std::process::Stdio::null())
        .status();
    if !started.is_ok_and(|status| status.success()) {
        crate::common::spawn(TOOLS, &["--board"]);
    }
}

/// Wakes the watch when a box changes, a note dropped or read, and when a
/// board is made, turned off or on
pub fn follow(changed: UnboundedSender<()>) {
    let (login, _) = me();
    std::thread::spawn(move || {
        let folders = [
            family_board::box_of(&login).unwrap_or_default(),
            family_board::BOXES.into(),
            family_board::OFF.into(),
        ];
        let folders: Vec<&std::path::Path> = folders.iter().map(|dir| dir.as_path()).collect();
        loop {
            // (watched before the box is read: nothing is missed between)
            let watch = Watch::on(&folders);
            if changed.send(()).is_err() {
                return;
            }
            match watch {
                Some(mut watch) => while !watch.wait(Duration::from_secs(24 * 3600)) {},
                // No box yet: made at the next start, if not before
                None => std::thread::sleep(Duration::from_secs(600)),
            }
            // A file dropped makes several events
            std::thread::sleep(Duration::from_millis(200));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(ids: &[&str]) -> BTreeSet<String> {
        ids.iter().map(|id| (*id).to_owned()).collect()
    }

    /// A watch that started at `now`, `opening` the window at sign-in
    fn watch(now: Instant, opening: bool, told: &[&str]) -> Board {
        let sign_in = now + if opening { SIGN_IN } else { Duration::ZERO };
        Board::of("lea".to_owned(), 1001, ids(told), sign_in)
    }

    #[test]
    fn a_note_is_told_once_someone_can_see_it() {
        let now = Instant::now();
        let mut board = watch(now, false, &["a"]);
        // Told already, gone: the session is not even asked for
        let not_asked = || -> bool { unreachable!() };
        assert_eq!(
            board.step(now, &ids(&["a"]), false, not_asked),
            Step::Nothing
        );
        assert_eq!(board.step(now, &ids(&[]), false, not_asked), Step::Nothing);
        // Behind another session, or locked: until the session changes
        let notes = ids(&["a", "b"]);
        assert_eq!(board.step(now, &notes, false, || false), Step::Wait);
        assert!(board.waits && board.next.is_none());
        assert_eq!(board.step(now, &notes, false, || true), Step::Notify);
        assert!(!board.waits);
        // Told: nothing more to say, until another one comes
        board.told = notes.clone();
        assert_eq!(board.step(now, &notes, false, not_asked), Step::Nothing);
        let more = ids(&["a", "b", "c"]);
        assert_eq!(board.step(now, &more, false, || true), Step::Notify);
    }

    #[test]
    fn the_window_opens_at_sign_in_with_the_notes_found() {
        let now = Instant::now();
        let mut board = watch(now, true, &[]);
        let found = ids(&["a", "b"]);
        let not_asked = || -> bool { unreachable!() };
        assert_eq!(board.step(now, &found, false, not_asked), Step::Wait);
        assert_eq!((board.next, board.waits), (Some(now + OPENING), false));
        // One that comes meanwhile is told
        let more = ids(&["a", "b", "c"]);
        assert_eq!(
            board.step(now + OPENING, &more, false, || true),
            Step::Notify
        );
        // The window did not open in time
        let late = now + SIGN_IN;
        assert_eq!(board.step(late, &found, false, || true), Step::Notify);
        // It does not open at all
        let mut board = watch(now, false, &[]);
        assert_eq!(board.step(now, &found, false, || true), Step::Notify);
    }

    #[test]
    fn the_window_shows_the_notes() {
        let now = Instant::now();
        // (at sign-in too: it opened)
        let mut board = watch(now, true, &[]);
        let notes = ids(&["a"]);
        let later = |ms| now + Duration::from_millis(ms);
        assert_eq!(board.step(now, &notes, true, || true), Step::Wait);
        assert_eq!(board.next, Some(now + SHOWN));
        assert_eq!(board.step(later(3_999), &notes, true, || true), Step::Wait);
        // Another session came on screen: from the start again
        assert_eq!(board.step(later(4_000), &notes, true, || false), Step::Wait);
        assert!(board.waits);
        assert_eq!(board.step(later(5_000), &notes, true, || true), Step::Wait);
        assert_eq!(board.next, Some(later(5_000) + SHOWN));
        assert_eq!(board.step(later(9_000), &notes, true, || true), Step::Shown);
        // The next one takes as long
        assert_eq!(board.step(later(9_000), &notes, true, || true), Step::Wait);
        // Closed before the time: a notification tells
        let mut board = watch(now, false, &[]);
        assert_eq!(board.step(now, &notes, true, || true), Step::Wait);
        assert_eq!(
            board.step(later(1_000), &notes, false, || true),
            Step::Notify
        );
    }

    #[test]
    fn who_left_how_many_notes() {
        let names = |names: &[&str]| {
            names
                .iter()
                .map(|name| (*name).to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            text(&names(&["Paul"]), 1),
            fill(tr("A new note from {}."), "Paul")
        );
        if sterenn_apps::host::in_english(crate::i18n::language()) {
            assert_eq!(text(&names(&["Paul"]), 2), "2 new notes, from Paul.");
            assert_eq!(
                text(&names(&["Paul", "Marie"]), 3),
                "3 new notes, from Paul and Marie."
            );
        }
    }
}
