// Explorer's missions: short missions that teach a child the real desktop,
// one constellation per Sterenn OS edition. Each mission done lights a star.
// The tour's program (main.rs):
//
//   sterenn-tour --missions         the window
//   sterenn-tour --missions-login   at sign-in (autostart): the launcher a
//                                   child sees, and one notification, once
//
// What the child reads: missions_data.rs. What lights a star:
// missions_checks.rs. The window's look: missions_view.rs. What the
// parents see: missions_progress.rs.

use crate::failure::{self, Card, CardAction, CardMessage, Failed};
use crate::i18n::{tr, tr_n};
use checks::{Places, State};
use cosmic::app::{Core, Settings, Task};
use cosmic::iced::{Event, Limits, Subscription, event, window};
use cosmic::{Application, ApplicationExt, Element, executor};
use data::{Constellation, Place};
use std::path::{Path, PathBuf};
use std::time::Duration;
use sterenn_apps::page_keys::{self, PageKey};
use sterenn_apps::parental_rules::Rules;

#[path = "missions_checks.rs"]
mod checks;
#[path = "missions_data.rs"]
pub mod data;
#[path = "missions_view.rs"]
mod view;

pub const APP_ID: &str = "io.github.sterenn_os.Missions";
/// The launcher's symbol, a star on the accent disc
const ICON: &str = "sterenn-missions";
const LAUNCHER: &str = "/usr/share/applications/io.github.sterenn_os.Missions.desktop";
/// What marks the copy of the launcher written for a child
const OURS: &str = "X-Sterenn-Missions=true";
const SKY: &str = "/usr/libexec/sterenn-sky";
const SKY_ID: &str = "io.github.sterenn_os.Sky";
/// A mission's page looks again this often
const EVERY: Duration = Duration::from_secs(2);

pub const TEXTS: &[&str] = &[
    "Explorer’s missions",
    "Continue",
    "Help on this app",
    "See it tonight",
    "{done} star out of {total}",
    "{done} stars out of {total}",
    "Completed",
    "Next mission",
    "Ask a parent to allow {} for this mission.",
    "Your turn",
    "The star is waiting",
    "Its star shines on your sky map.",
    "Need a hint?",
    "One more sentence to help you.",
    "Show me",
    "A star lights up",
    "Mission completed. {} now shines on your sky map.",
    "Close",
    "Open",
    "Files",
    "Enter",
    "Delete",
    "Shift",
    "Escape",
];

/// Every text of the missions, for the translation check
pub fn texts() -> Vec<&'static str> {
    let mut texts = TEXTS.to_vec();
    texts.extend(data::texts());
    texts.extend(failure::FAMILIAR_TEXTS);
    texts
}

/// The missions' command-line modes (None: not one of them)
pub fn command_line(args: &[String]) -> Option<i32> {
    match args.first().map(String::as_str) {
        Some("--missions") => Some(run()),
        Some("--missions-login") => {
            login();
            Some(0)
        }
        _ => None,
    }
}

/// The constellation of this edition, else the newest one there is
pub fn current() -> &'static Constellation {
    let edition = sterenn_apps::edition::release_name();
    data::ALL
        .iter()
        .find(|constellation| Some(constellation.figure.star) == edition.as_deref())
        .or(data::ALL.last())
        .copied()
        .unwrap_or(&data::POLARIS)
}

/// A picture or a wallpaper chosen in the child's tour: the same gesture
/// as the mission's, its star lights (the window, open meanwhile, keeps it:
/// Missions::merge_done)
pub fn done_in_tour(check: data::Check) {
    let constellation = current();
    let mut state = State::load();
    let mut lit = false;
    for (mission, (id, _)) in constellation
        .missions
        .iter()
        .zip(constellation.figure.missions)
    {
        if mission.check == check && !state.done.contains_key(*id) {
            state.done.insert((*id).to_owned(), now());
            state.marks.remove(*id);
            lit = true;
        }
    }
    if lit && let Err(error) = state.save() {
        eprintln!("Explorer's missions: {error}");
    }
}

/// The rules of the child whose session this is (None: not a child)
fn child_rules() -> Option<Rules> {
    if crate::system::is_admin() {
        return None;
    }
    Rules::load(&std::env::var("USER").ok()?)
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |now| now.as_secs() as i64)
}

/// The window's default size (docs/interface.md)
pub(super) const SIZE: (f32, f32) = (760.0, 620.0);

fn run() -> i32 {
    // (the missions say du / tu where the tour says Sie / vous)
    failure::speak_familiarly();
    let settings = Settings::default()
        .size(cosmic::iced::Size::new(SIZE.0, SIZE.1))
        .size_limits(Limits::NONE.min_width(700.0).min_height(480.0));
    match cosmic::app::run::<Missions>(settings, ()) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("Explorer's missions: {error}");
            1
        }
    }
}

// --- At sign-in --------------------------------------------------------

/// The marker of the one notification an account gets
fn told_path() -> PathBuf {
    crate::system::home().join(".local/state/sterenn/missions-told")
}

/// The copy of the launcher a child's session shows
fn own_launcher() -> PathBuf {
    crate::system::xdg("XDG_DATA_HOME", ".local/share")
        .join("applications")
        .join(format!("{APP_ID}.desktop"))
}

/// The system's launcher (hidden), shown
fn shown(system: &str) -> String {
    let mut lines: Vec<&str> = system
        .lines()
        .filter(|line| !line.starts_with("NoDisplay="))
        .collect();
    lines.push(OURS);
    lines.join("\n") + "\n"
}

/// A child sees the missions in its app library: the launcher written for
/// it. Anyone else: the copy it may have had as a child taken away.
fn place_launcher(child: bool, system: Option<&str>, own: &Path) -> std::io::Result<()> {
    let present = std::fs::read_to_string(own).ok();
    match system.filter(|_| child) {
        Some(system) => {
            let wanted = shown(system);
            if present.as_deref() != Some(wanted.as_str()) {
                if let Some(dir) = own.parent() {
                    std::fs::create_dir_all(dir)?;
                }
                crate::system::write_whole(own, wanted)?;
            }
            Ok(())
        }
        None if present.is_some_and(|text| text.lines().any(|line| line == OURS)) => {
            std::fs::remove_file(own)
        }
        None => Ok(()),
    }
}

/// The notification is due: a child who never opened the missions, never
/// told yet, whose tour does not open now (it has their row), and with a
/// mission left (the tour's picks light stars too)
fn due(opened: bool, told: bool, tour: bool, left: usize) -> bool {
    !opened && !told && !tour && left > 0
}

/// The missions of a constellation still to do
fn left(constellation: &Constellation, state: &State) -> usize {
    constellation
        .figure
        .missions
        .iter()
        .filter(|(id, _)| !state.done.contains_key(*id))
        .count()
}

/// At sign-in: the launcher, then the one notification when it is due.
/// The missions never open by themselves: the button of the notification
/// opens them.
fn login() {
    let child = child_rules().is_some();
    let system = std::fs::read_to_string(sterenn_apps::host::file(LAUNCHER)).ok();
    if let Err(error) = place_launcher(child, system.as_deref(), &own_launcher()) {
        eprintln!("Explorer's missions: the launcher: {error}");
    }
    if !child {
        return;
    }
    let told = told_path();
    let (state, constellation) = (State::load(), current());
    let left = left(constellation, &state);
    if !due(
        state.opened,
        told.exists(),
        crate::system::tour_opens(),
        left,
    ) {
        return;
    }
    if let Err(error) = told
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&told, ""))
    {
        // Not told when it cannot be noted: never twice
        eprintln!("Explorer's missions: {}: {error}", told.display());
        return;
    }
    let action = format!("open={}", tr("Open"));
    let (one, more) = constellation.waiting;
    let title = tr_n(one, more, left as u64).replace("{}", &left.to_string());
    let output = sterenn_apps::host::program("notify-send")
        .args([
            "--app-name",
            tr("Explorer’s missions"),
            "--icon",
            ICON,
            "--action",
            &action,
            "--wait",
            &title,
            tr(constellation.waiting_more),
        ])
        .stdin(std::process::Stdio::null())
        .output();
    if output.is_ok_and(|output| String::from_utf8_lossy(&output.stdout).trim() == "open") {
        // As a unit of its own, so that the window stays once this ends
        let started = sterenn_apps::host::program("systemd-run")
            .args([
                "--user",
                "--quiet",
                "--collect",
                "--",
                crate::TOUR,
                "--missions",
            ])
            .stdin(std::process::Stdio::null())
            .status();
        if !started.is_ok_and(|status| status.success()) {
            crate::process::spawn(crate::TOUR, &["--missions"]);
        }
    }
}

// --- The window --------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Home,
    Mission(usize),
}

#[derive(Clone, Debug)]
pub enum Message {
    Page(Page),
    /// Continue, Next mission: the first mission still to do
    Continue,
    Place(Place),
    Hint,
    /// Look whether the mission shown is done
    Tick,
    /// What the look found: the mission, done, its mark
    Checked(usize, bool, Option<String>),
    Close,
    Sky,
    Back,
    Keys(PageKey),
    Failed(Box<Failed<Message>>),
    Card(CardMessage),
    /// The "?": this window's part of the guide
    Help,
    /// Keep the progress again, after it could not be
    Save,
}

pub struct Missions {
    core: Core,
    pub(crate) constellation: &'static Constellation,
    pub(crate) state: State,
    places: Places,
    pub(crate) page: Page,
    /// The hint of the mission shown
    pub(crate) hint: bool,
    /// The star just lit: its mission
    pub(crate) lit: Option<usize>,
    /// For each mission, the application a parent did not allow (its name)
    pub(crate) blocked: Vec<Option<&'static str>>,
    /// Tonight's sky is there, and allowed
    pub(crate) sky: bool,
    /// The figure, on the home page and in the dialog
    pub(crate) figure: (cosmic::widget::svg::Handle, cosmic::widget::svg::Handle),
    checking: bool,
    cards: Vec<Card<Message>>,
}

impl Missions {
    pub(crate) fn id(&self, at: usize) -> &'static str {
        self.constellation.figure.missions[at].0
    }

    pub(crate) fn is_done(&self, at: usize) -> bool {
        self.state.done.contains_key(self.id(at))
    }

    pub(crate) fn done_count(&self) -> usize {
        (0..self.constellation.missions.len())
            .filter(|at| self.is_done(*at))
            .count()
    }

    /// The first mission still to do that can be done
    pub(crate) fn next(&self) -> Option<usize> {
        (0..self.constellation.missions.len())
            .find(|at| !self.is_done(*at) && self.blocked[*at].is_none())
    }

    fn redraw(&mut self) {
        let lit: Vec<bool> = (0..self.constellation.missions.len())
            .map(|at| self.is_done(at))
            .collect();
        self.figure = (
            view::figure(self.constellation, &lit, 216.0, 300.0),
            view::figure(self.constellation, &lit, 216.0, 260.0),
        );
    }

    /// The missions' progress kept. A card when it could not be (once)
    fn save(&mut self) {
        self.merge_done();
        if let Err(error) = self.state.save()
            && !self
                .cards
                .iter()
                .any(|card| matches!(card.job, Message::Save))
        {
            self.cards.push(Card::new(
                tr("Explorer’s missions"),
                failure::local(&error),
                Message::Save,
            ));
        }
    }

    /// The stars the child's tour lit meanwhile (done_in_tour), kept when
    /// this window writes the file. True when there are new ones
    fn merge_done(&mut self) -> bool {
        let mut new = false;
        for (id, when) in State::load().done {
            if !self.state.done.contains_key(&id) {
                self.state.marks.remove(&id);
                self.state.done.insert(id, when);
                new = true;
            }
        }
        new
    }

    fn open(&mut self, at: usize) -> Task<Message> {
        if at >= self.constellation.missions.len() || self.blocked[at].is_some() {
            return Task::none();
        }
        self.page = Page::Mission(at);
        self.hint = false;
        self.lit = None;
        let top = cosmic::iced::widget::scrollable::snap_to(
            cosmic::iced::widget::Id::new(page_keys::PAGE),
            cosmic::iced::widget::scrollable::RelativeOffset {
                x: Some(0.0),
                y: Some(0.0),
            },
        );
        if self.is_done(at) {
            return top;
        }
        let id = self.id(at);
        match checks::start(self.constellation.missions[at].check, &self.places, now()) {
            Ok(mark) => {
                if let Some(mark) = mark
                    && !self.state.marks.contains_key(id)
                {
                    self.state.marks.insert(id.to_owned(), mark);
                    self.save();
                }
            }
            Err(error) => self.cards.push(Card::new(
                tr(self.constellation.figure.missions[at].1),
                failure::local(&error),
                Message::Page(Page::Mission(at)),
            )),
        }
        Task::batch([top, self.update(Message::Tick)])
    }

    fn place(&self, place: Place) -> Task<Message> {
        match place {
            Place::FirstSteps => failure::launch(
                crate::TOUR,
                &[],
                tr("Open First steps"),
                Message::Place(place),
                Message::Failed,
            ),
            Place::MissionsFolder => failure::launch(
                "xdg-open",
                &[&self.places.missions().to_string_lossy()],
                tr("Open the folder"),
                Message::Place(place),
                Message::Failed,
            ),
        }
    }

    fn checked(&mut self, at: usize, done: bool, mark: Option<String>) {
        let id = self.id(at);
        if done {
            self.state.done.insert(id.to_owned(), now());
            self.state.marks.remove(id);
            self.save();
            self.redraw();
            self.lit = Some(at);
        } else if let Some(mark) = mark
            && self.state.marks.get(id) != Some(&mark)
        {
            self.state.marks.insert(id.to_owned(), mark);
            self.save();
        }
    }
}

impl Application for Missions {
    type Executor = executor::Default;
    type Flags = ();
    type Message = Message;
    const APP_ID: &'static str = APP_ID;

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(core: Core, _: ()) -> (Self, Task<Message>) {
        let constellation = current();
        let rules = child_rules();
        // A mission's application that a parent's list of applications
        // leaves out (one the list never shows is never stopped)
        let listed = match &rules {
            Some(rules) if rules.apps_enabled => {
                sterenn_apps::parental_apps::installed(&crate::i18n::locale())
                    .into_iter()
                    .map(|app| app.id)
                    .collect()
            }
            _ => Vec::new(),
        };
        let refused = |id: &str| {
            rules
                .as_ref()
                .is_some_and(|rules| !rules.allows_app(id) && listed.iter().any(|app| app == id))
        };
        // (COSMIC Files is the only application a mission needs)
        let blocked = constellation
            .missions
            .iter()
            .map(|mission| mission.app.filter(|id| refused(id)).map(|_| "Files"))
            .collect();
        let sky = Path::new(SKY).is_file() && !refused(SKY_ID);
        let mut state = State::load();
        let empty = cosmic::widget::svg::Handle::from_memory(Vec::new());
        let mut app = Missions {
            core,
            constellation,
            state: State::default(),
            places: Places::here(),
            page: Page::Home,
            hint: false,
            lit: None,
            blocked,
            sky,
            figure: (empty.clone(), empty),
            checking: false,
            cards: Vec::new(),
        };
        if !state.opened {
            state.opened = true;
            app.state = state;
            app.save();
        } else {
            app.state = state;
        }
        app.redraw();
        let title = match app.core.main_window_id() {
            Some(id) => app.set_window_title(tr("Explorer’s missions").to_owned(), id),
            None => Task::none(),
        };
        (app, title)
    }

    /// Escape: closes a dialog, then goes back to the missions
    fn on_escape(&mut self) -> Task<Message> {
        self.update(Message::Back)
    }

    fn on_close_requested(&self, id: window::Id) -> Option<Message> {
        sterenn_apps::quit_if_main(&self.core, id);
        None
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Page(Page::Mission(at)) => return self.open(at),
            Message::Page(Page::Home) => {
                self.page = Page::Home;
                self.lit = None;
            }
            Message::Help => sterenn_apps::open_guide("docs/kids/#for-you"),
            Message::Continue => {
                return match self.next() {
                    Some(at) => self.open(at),
                    None => self.update(Message::Page(Page::Home)),
                };
            }
            Message::Place(place) => return self.place(place),
            Message::Hint => self.hint = true,
            Message::Tick => {
                // Back from the tour, its stars shine here too (the
                // mission shown: lit as if seen here)
                if self.merge_done() {
                    self.redraw();
                    if let Page::Mission(at) = self.page
                        && self.is_done(at)
                    {
                        self.lit = Some(at);
                    }
                }
                let Page::Mission(at) = self.page else {
                    return Task::none();
                };
                if self.checking || self.is_done(at) {
                    return Task::none();
                }
                self.checking = true;
                let check = self.constellation.missions[at].check;
                let places = self.places.clone();
                let mut mark = self.state.marks.get(self.id(at)).cloned();
                return Task::perform(
                    tokio::task::spawn_blocking(move || {
                        let done = checks::done(check, &places, &mut mark, checks::session_locked);
                        (done, mark)
                    }),
                    move |found| {
                        let (done, mark) = found.unwrap_or((false, None));
                        cosmic::Action::App(Message::Checked(at, done, mark))
                    },
                );
            }
            Message::Checked(at, done, mark) => {
                self.checking = false;
                self.checked(at, done, mark);
            }
            Message::Close => self.lit = None,
            Message::Sky => {
                return failure::launch(
                    SKY,
                    &["--show", self.constellation.sky],
                    tr("See it tonight"),
                    Message::Sky,
                    Message::Failed,
                );
            }
            Message::Back => {
                if !self.cards.is_empty() {
                    failure::step_back(&mut self.cards);
                } else if self.lit.is_some() {
                    self.lit = None;
                } else if self.page != Page::Home {
                    return self.update(Message::Page(Page::Home));
                }
            }
            Message::Keys(key) => return page_keys::scroll(key, Message::Keys),
            Message::Failed(failed) => self.cards.push(Card::from(*failed)),
            Message::Save => self.save(),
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
        // Back as in a web browser. The window back in front: a mission's
        // page looks again at once
        let events = event::listen_with(|event, status, _| match event {
            _ if page_keys::is_back(&event, status) => Some(Message::Back),
            Event::Window(window::Event::Focused) => Some(Message::Tick),
            _ => None,
        });
        let looking = matches!(self.page, Page::Mission(at) if !self.is_done(at));
        let mut all = vec![events, page_keys::keys().map(Message::Keys)];
        if looking {
            all.push(cosmic::iced::time::every(EVERY).map(|_| Message::Tick));
        }
        Subscription::batch(all)
    }

    fn view(&self) -> Element<'_, Message> {
        let page = match self.page {
            Page::Home => view::home(self),
            Page::Mission(at) => view::mission(self, at),
        };
        sterenn_apps::space_key::like_enter(page)
    }

    fn dialog(&self) -> Option<Element<'_, Message>> {
        let dialog = match self.cards.first() {
            Some(card) => Some(card.dialog(Message::Card)),
            None => self.lit.map(|at| view::lit_dialog(self, at)),
        };
        dialog.map(sterenn_apps::space_key::in_dialog)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn told_once_never_with_the_tour() {
        assert!(due(false, false, false, 7));
        // Opened once, told once, the tour opening (it has their row), or
        // every star already lit
        assert!(!due(true, false, false, 7));
        assert!(!due(false, true, false, 7));
        assert!(!due(false, false, true, 7));
        assert!(!due(false, false, false, 0));
    }

    #[test]
    fn the_notification_counts_the_missions_left() {
        let mut state = State::read("{}");
        assert_eq!(left(&data::POLARIS, &state), 7);
        // A picture and a wallpaper chosen in the tour
        for (id, _) in &data::POLARIS.figure.missions[..2] {
            state.done.insert((*id).to_owned(), 1);
        }
        state.done.insert("another-constellation-1".to_owned(), 1);
        assert_eq!(left(&data::POLARIS, &state), 5);
    }

    #[test]
    fn the_launcher_shows_for_a_child_only() {
        let dir =
            std::env::temp_dir().join(format!("sterenn-missions-launcher-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let own = dir.join("applications").join(format!("{APP_ID}.desktop"));
        let system =
            "[Desktop Entry]\nType=Application\nName=Explorer’s missions\nNoDisplay=true\n";
        place_launcher(true, Some(system), &own).unwrap();
        let written = std::fs::read_to_string(&own).unwrap();
        assert!(!written.contains("NoDisplay"));
        assert!(written.ends_with(&format!("{OURS}\n")));
        // A grown-up's session: taken away, but never a launcher of its own
        place_launcher(false, Some(system), &own).unwrap();
        assert!(!own.exists());
        std::fs::write(&own, system).unwrap();
        place_launcher(false, Some(system), &own).unwrap();
        assert!(own.exists());
    }
}

#[cfg(test)]
mod fits_tests {
    use super::*;
    use crate::fits_check;

    /// At the default size, in every language: the missions' home, then
    /// each mission, its hint shown, then the home of a child without Files,
    /// and each page once every mission is done
    #[test]
    fn everything_fits() {
        fits_check::each_language("missions::fits_tests::everything_fits", || {
            crate::i18n::init(&crate::i18n::TOUR);
            failure::speak_familiarly();
            let (mut app, _) = Missions::init(Core::default(), ());
            let mut wrong = Vec::new();
            fits_check::look_first(&mut wrong, &app, SIZE, "Missions");
            for at in 0..app.constellation.missions.len() {
                app.page = Page::Mission(at);
                fits_check::look(&mut wrong, &app, SIZE, &format!("Mission {}", at + 1));
                let _ = app.update(Message::Hint);
                fits_check::look(
                    &mut wrong,
                    &app,
                    SIZE,
                    &format!("Mission {}, its hint", at + 1),
                );
            }
            app.page = Page::Home;
            let missions = app.constellation.missions;
            app.blocked = missions.iter().map(|m| m.app.map(|_| "Files")).collect();
            fits_check::look_first(&mut wrong, &app, SIZE, "Missions without Files");
            app.blocked.fill(None);
            app.sky = true;
            for at in 0..missions.len() {
                let id = app.id(at).to_owned();
                app.state.done.insert(id, 1_798_135_200);
            }
            fits_check::look_first(&mut wrong, &app, SIZE, "Missions, all done");
            for at in 0..missions.len() {
                app.page = Page::Mission(at);
                let what = format!("Mission {}, done", at + 1);
                fits_check::look(&mut wrong, &app, SIZE, &what);
            }
            wrong
        });
    }
}
