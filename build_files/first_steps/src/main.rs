// Sterenn OS tours, built with libcosmic to look like COSMIC's own first-run
// assistant (cosmic-initial-setup, whose App::view the layout follows).

//   sterenn-tour               "First steps", opened once at the first login
//                              of a new account (a child has its own pages)
//   sterenn-tour --live        the live ISO's welcome, with its installer button
//   sterenn-tour --live-start  the live ISO's language screen, before the
//                              desktop (--window: opened from the welcome)
//   sterenn-tour --open FILE   what a downloaded .exe, .msi, .deb or .rpm
//                              opens: why it does not install, and a search
//   sterenn-tour --shortcuts   the "Keyboard shortcuts" app
//   sterenn-tour --belongings  "Bring your things" from the old computer
//   sterenn-tour --missions    a child's explorer's missions (missions.rs)
//   sterenn-tour --check       every text has its translations (no window)

use cosmic::app::{Core, Settings, Task};
use cosmic::iced::core::text::Wrapping;
use cosmic::iced::keyboard::{self, Key, key::Named};
use cosmic::iced::{Alignment, Event, Length, Limits, Subscription, event};
use cosmic::widget::{self, settings, text, toaster::Toasts};
use cosmic::{Application, ApplicationExt, Apply, Element, cosmic_theme, executor, theme};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

// What the apps share (lib.rs), reached from this program's own modules as
// crate::failure, crate::i18n...
use sterenn_apps::toasts::{Toasts, to_read};
use sterenn_apps::{
    after_close, apps, devtools, display_size, double_click, failure, flatpaks, hardware, host,
    i18n, layout, process, space_key, style, system, toggle, units, web_apps,
};

#[cfg(test)]
mod fits_check;
mod live_locale;
mod live_start;
mod missions;
#[cfg(test)]
mod press_check;
mod readiness;
mod shortcuts;
mod tour_apps;
mod tour_child;
mod tour_desktop;
mod tour_frame;
mod tour_keys;
mod tour_live;
mod tour_pages;
mod tour_view;
mod tour_windows;
#[cfg(test)]
mod use_check;
use apps::{CATEGORIES, DEVELOPMENT};
use devtools::{
    BITWARDEN, BITWARDEN_EXTENSION, DevTool, ToolKind, brew_install, brew_installed, dev_tools,
};
use failure::{Card, CardAction, CardMessage, Failed, Failure, Outcome};
use i18n::{fill, tr};
use process::spawn;
use shortcuts::{KEY_LABELS, SHORTCUTS, close_open_sheet};
use style::{Mark, dim_caption};
use system::{Computer, Package, in_path};
use tour_apps::*;
use tour_child::Child;
use tour_frame::*;
use tour_keys::*;
use tour_pages::*;
use tour_view::*;
use tour_windows::*;

const SITE: &str = "https://sterenn-os.org/";
const LOGO: &str = "/usr/share/icons/hicolor/scalable/apps/sterenn-logo.svg";
/// Welcome page illustration of the live tour: the default wallpaper in
/// miniature (branding/tour/build.py)
const HERO: &str = "/usr/share/sterenn/tour-welcome.svg";
const UPDATES_APP: &str = "/usr/libexec/sterenn-updates";
/// This program, for the windows it opens (--belongings)
const TOUR: &str = "/usr/libexec/sterenn-tour";
const TOOLS: &str = "/usr/libexec/sterenn-tools";

/// One shortcut per line (the Settings button next to it opens the rest)
const ACCESSIBILITY: &str = "Screen reader: Super + Alt + S\nZoom: Super + = and Super + -";

/// The windows' sizes (docs/interface.md). The tours: as wide as
/// cosmic-initial-setup, a little taller, so that every page fits without
/// scrolling (the page scrolls on smaller screens). The small windows are
/// as wide as one another, as high as their content.
const TOUR_SIZE: (f32, f32) = (900.0, 720.0);
const OPEN_SIZE: (f32, f32) = (680.0, 380.0);
const BELONGINGS_SIZE: (f32, f32) = (680.0, 660.0);
const SHORTCUTS_SIZE: (f32, f32) = (1120.0, 680.0);

#[derive(Clone, Debug, PartialEq)]
enum Mode {
    FirstSteps,
    Live,
    Open(PathBuf),
    Shortcuts,
    /// "Bring your things": files, photos, bookmarks and email from before
    Belongings,
}

/// The app, run as sterenn-tour (multicall.rs starts it)
pub fn main() -> Result<(), Box<dyn std::error::Error>> {
    i18n::init(&i18n::TOUR);
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--check") {
        let checked = i18n::check(&i18n::TOUR, &all_texts());
        std::process::exit(if checked { 0 } else { 1 });
    }
    // The image's tests: every shortcut of the sheet is one COSMIC has
    // (its defaults and our custom shortcuts, the files given)
    if args.first().map(String::as_str) == Some("--check-shortcuts") {
        std::process::exit(if shortcuts::check(&args[1..]) { 0 } else { 1 });
    }
    if let Some(code) = missions::command_line(&args) {
        std::process::exit(code);
    }
    let tour = Settings::default()
        .size(cosmic::iced::Size::new(TOUR_SIZE.0, TOUR_SIZE.1))
        .size_limits(Limits::NONE.max_width(TOUR_SIZE.0).max_height(TOUR_SIZE.1));
    match args.first().map(String::as_str) {
        Some("--live") => cosmic::app::run::<App<LiveTour>>(tour, Mode::Live)?,
        Some("--live-start") => {
            let window = args.iter().any(|arg| arg == "--window");
            let (width, height) = live_start::WINDOW_SIZE;
            let settings = if window {
                Settings::default()
                    .size(cosmic::iced::Size::new(width, height))
                    .resizable(None)
            } else {
                Settings::default()
            };
            cosmic::app::run::<live_start::LanguageScreen>(settings, window)?;
        }
        Some("--open") => {
            let file = PathBuf::from(args.get(1).ok_or("--open needs a file")?);
            let settings = Settings::default()
                .size(cosmic::iced::Size::new(OPEN_SIZE.0, OPEN_SIZE.1))
                .resizable(None);
            cosmic::app::run::<App<OpenDialog>>(settings, Mode::Open(file))?;
        }
        Some("--belongings") => {
            let settings = Settings::default()
                .size(cosmic::iced::Size::new(
                    BELONGINGS_SIZE.0,
                    BELONGINGS_SIZE.1,
                ))
                .resizable(None);
            cosmic::app::run::<App<BelongingsDialog>>(settings, Mode::Belongings)?;
        }
        Some("--shortcuts") => {
            // Super + F1 opens the sheet, and closes it when it is open
            if close_open_sheet() {
                return Ok(());
            }
            let settings = Settings::default()
                .size(cosmic::iced::Size::new(SHORTCUTS_SIZE.0, SHORTCUTS_SIZE.1))
                .size_limits(Limits::NONE.min_width(480.0).min_height(400.0));
            cosmic::app::run::<App<ShortcutsApp>>(settings, Mode::Shortcuts)?;
        }
        // (sterenn-first-steps-autostart: the pending mark goes once this
        // process runs, so that the sign-in notices see one or the other)
        Some("--first-login") => {
            system::tour_forget(PENDING);
            cosmic::app::run::<App<FirstStepsTour>>(tour, Mode::FirstSteps)?;
        }
        _ => cosmic::app::run::<App<FirstStepsTour>>(tour, Mode::FirstSteps)?,
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq)]
enum Nvidia {
    Idle,
    Switching,
    Switched,
}

#[derive(Clone, Debug)]
enum Message {
    PageOpen(usize),
    /// Next (1) or previous (-1) page
    Turn(isize),
    /// Enter: what the suggested button at the bottom does
    Enter,
    /// Page Up, Page Down, Tab...: move the page
    Keys(sterenn_apps::page_keys::PageKey),
    /// A button that starts a program or opens a page: the words of its
    /// card when that does not work (the button's, or the title of its
    /// row), and what it does
    Run(&'static str, Action),
    CloseToast(widget::ToastId),
    Exit,
    /// Later, or Escape on a page of the first steps: closes the tour, which
    /// comes back once, at the next login
    Later,
    /// Get started, on the last page: the tour is done
    Finish,
    Origin(Origin),
    Dark(bool),
    /// Display: Large (true) or Normal, what the screens allow, done
    Display(bool),
    DisplayState(Option<bool>),
    DisplayDone(bool, Result<(), String>),
    Wallpaper(usize),
    Avatar(usize),
    /// The pictures cut round, and the one the account has
    Avatars(Vec<style::Picture>, Option<PathBuf>),
    /// The picture is set, or not: the one before it, in that case
    AvatarDone(Option<usize>, usize, Result<(), String>),
    /// One bar at the bottom (true), or the top bar and the dock
    Layout(bool),
    /// Tick or untick an app: its category, its number in it
    Pick(usize, usize, bool),
    /// Open a category's list (a number of CATEGORIES), or show the tiles
    /// again (None)
    Sub(Option<usize>),
    /// New to this (false) or experienced (true): the long or short tour
    Level(bool),
    /// Install what was chosen, then turn the page
    InstallAndNext,
    InstallDone(Outcome),
    /// "Try again" of an install that did not work: its apps and its
    /// developer tools
    InstallAgain(Vec<String>, Vec<usize>),
    /// Every few seconds: which apps are installed now
    Tick,
    /// Flatpak apps, Homebrew tools, first-boot apps still installing, the
    /// web apps' names
    Apps(BTreeSet<String>, BTreeSet<usize>, bool, Vec<String>),
    /// A child opens one of its apps (a number of Child::apps)
    OpenApp(usize),
    Computer(Computer),
    /// The live session's hardware checks
    Readiness(Vec<readiness::Check>),
    /// The live welcome's Change: the language screen in a window, then
    /// what it changed
    ChangeLanguage,
    LanguageChanged,
    /// Copy the checks as text, to ask for help on a forum
    CopyReport,
    SwitchNvidia,
    NvidiaDone(Outcome),
    /// The last page lists each thing the computer needs, rather than one
    /// row that names them
    ShowComputer,
    Battery(bool),
    BatteryDone(bool, Result<(), String>),
    Try(Try),
    /// Something that did not work: its card (failure.rs)
    Failed(Box<Failed<Message>>),
    Card(CardMessage),
    /// A button of the window of a downloaded file: its words, and the
    /// program that opens before the window closes, with what it is given
    Open(&'static str, &'static str, Vec<String>),
}

/// Application ID of each window: the name of its launcher (.desktop file),
/// which gives the window its name and icon in the dock
trait Tour: 'static {
    const APP_ID: &'static str;
}
struct FirstStepsTour;
impl Tour for FirstStepsTour {
    const APP_ID: &'static str = "io.github.sterenn_os.FirstSteps";
}
struct LiveTour;
impl Tour for LiveTour {
    const APP_ID: &'static str = "io.github.sterenn_os.Welcome";
}
struct OpenDialog;
impl Tour for OpenDialog {
    const APP_ID: &'static str = "io.github.sterenn_os.OpenPackage";
}
struct BelongingsDialog;
impl Tour for BelongingsDialog {
    const APP_ID: &'static str = "io.github.sterenn_os.Belongings";
}
struct ShortcutsApp;
impl Tour for ShortcutsApp {
    const APP_ID: &'static str = "io.github.sterenn_os.Shortcuts";
}

struct App<T: Tour> {
    tour: std::marker::PhantomData<T>,
    core: Core,
    mode: Mode,
    /// The window's width, for the columns of the shortcuts
    width: f32,
    origin: Option<Origin>,
    /// The short tour (kept in ~/.config/sterenn/tour-level)
    experienced: bool,
    /// The child whose first steps these are: an account with parental
    /// controls rules gets its own tour (tour_child.rs)
    child: Option<Child>,
    pages: Vec<Page>,
    page_i: usize,
    toasts: Toasts<Message>,
    /// Welcome illustration, or the logo when it is missing
    welcome: Option<widget::svg::Handle>,
    // Look
    dark: bool,
    /// (wallpaper, its small copy)
    wallpapers: Vec<(PathBuf, widget::image::Handle)>,
    wallpaper: Option<PathBuf>,
    avatars: Vec<style::Picture>,
    avatar: Option<usize>,
    bottom_bar: bool,
    look_changed: bool,
    // Apps
    installed: BTreeSet<String>,
    /// The web apps added (Control Center's Web apps): their names
    web_apps: Vec<String>,
    preinstall: Vec<String>,
    preinstall_running: bool,
    /// The apps ticked in each category's list (numbers of
    /// Category::tools())
    picks: Vec<BTreeSet<usize>>,
    /// The developer tools installed with Homebrew (numbers of dev_tools())
    brew: BTreeSet<usize>,
    /// The category whose list is shown in place of the tiles
    sub: Option<usize>,
    /// Bitwarden is installing: its Firefox extension's page opens once it
    /// is there
    bitwarden_pending: bool,
    install: Install,
    /// What did not work, one card at a time in a dialog over the window
    /// (App::dialog), each with the message that tries again
    cards: Vec<Card<Message>>,
    /// A program is starting, and the window closes once it runs
    /// (App::leave)
    leaving: bool,
    // Computer
    computer: Option<Computer>,
    /// Live session: None while the checks run
    readiness: Option<Vec<readiness::Check>>,
    nvidia: Nvidia,
    /// Show, on the last page's row of what the computer needs
    computer_shown: bool,
    tried: BTreeSet<Try>,
    tiling: bool,
    /// The welcome page's Display: Large (true) or Normal, None when the
    /// screens are too small for Large (display_size.rs)
    display: Option<bool>,
    /// The screens were looked at: `display` says what they allow
    display_read: bool,
    /// Live session: its language and keyboard
    language: live_locale::Current,
}

impl<T: Tour> App<T> {
    fn rebuild_pages(&mut self) {
        self.pages = pages(
            &self.mode,
            self.origin,
            self.experienced,
            self.child.as_ref(),
        );
        self.page_i = self.page_i.min(self.pages.len().saturating_sub(1));
    }

    fn toast(&mut self, message: &'static str) -> Task<Message> {
        self.toasts
            .push(widget::toaster::Toast::new(tr(message)).duration(to_read(tr(message))))
            .map(cosmic::Action::App)
    }

    /// Something did not work: its card (failure.rs), with the message
    /// that tries again
    fn fail(&mut self, title: &str, failure: Failure, retry: Message) {
        self.cards.push(Card::new(title, failure, retry));
    }

    /// Starts a program from a button: the window hears back only when that
    /// did not work
    fn launch(&self, title: &'static str, command: &[&str], retry: Message) -> Task<Message> {
        failure::launch(command[0], &command[1..], tr(title), retry, Message::Failed)
    }

    /// Starts a program, then closes the window once it runs (the
    /// installer, the app a small window opens). When it does not start,
    /// the window stays and says so.
    fn leave(
        &mut self,
        title: &'static str,
        program: &str,
        args: Vec<String>,
        retry: Message,
    ) -> Task<Message> {
        self.leaving = true;
        let program = program.to_owned();
        Task::perform(
            async move { failure::started(&program, args).await },
            move |failure| {
                cosmic::Action::App(match failure {
                    None => Message::Exit,
                    Some(failure) => {
                        Message::Failed(Box::new(Failed::new(tr(title), failure, retry)))
                    }
                })
            },
        )
    }

    /// What a button of a page does (Message::Run)
    fn run(&mut self, title: &'static str, action: Action) -> Task<Message> {
        let retry = Message::Run(title, action.clone());
        match &action {
            Action::Launch(command) => self.launch(title, command, retry),
            Action::OpenUri(uri) => self.launch(title, &["xdg-open", uri], retry),
            Action::Guide(page) => self.launch(title, &[sterenn_apps::GUIDE, page], retry),
            Action::Install => match tour_live::installer() {
                Some(desktop) => {
                    let args = vec!["launch".to_owned(), desktop.to_owned()];
                    self.leave(title, "gio", args, retry)
                }
                None => Task::none(),
            },
            Action::Try(thing) => self.update(Message::Try(*thing)),
            // (a child's tour: it ends there, as with its last button)
            Action::Missions => {
                system::tour_forget(PENDING);
                self.leave(title, TOUR, vec!["--missions".to_owned()], retry)
            }
        }
    }

    /// What the suggested button at the bottom of a tour page does (also
    /// Enter): the next page, installing the apps chosen on the apps page.
    /// On the last page, "Get started" closes the first steps tour
    fn next_message(&self) -> Option<Message> {
        if !matches!(self.mode, Mode::FirstSteps | Mode::Live) {
            return None;
        }
        let page = self.pages.get(self.page_i)?;
        if self.page_i + 1 < self.pages.len() {
            Some(
                if matches!(page.body, Body::Profiles | Body::Essentials(_))
                    && self.anything_chosen()
                {
                    Message::InstallAndNext
                } else {
                    Message::PageOpen(self.page_i + 1)
                },
            )
        } else {
            (self.mode == Mode::FirstSteps).then_some(Message::Finish)
        }
    }
}

/// Runs a blocking function off the window's thread
fn blocking<R: Send + 'static>(
    function: impl FnOnce() -> R + Send + 'static,
    message: impl FnOnce(R) -> Message + Send + 'static,
) -> Task<Message> {
    cosmic::iced::Task::future(async move {
        // (No message when the function panicked: it said so on the error
        // output, and nothing here can try it again)
        let value = tokio::task::spawn_blocking(function).await.ok()?;
        Some(cosmic::Action::App(message(value)))
    })
    .and_then(cosmic::iced::Task::done)
}

impl<T: Tour> Application for App<T> {
    type Executor = executor::Default;
    type Flags = Mode;
    type Message = Message;
    const APP_ID: &'static str = T::APP_ID;

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(mut core: Core, mode: Mode) -> (Self, Task<Message>) {
        if mode != Mode::Shortcuts {
            core.window.show_headerbar = false;
        }
        core.window.show_close = mode == Mode::Shortcuts;
        core.window.show_maximize = false;
        core.window.show_minimize = false;

        let first_steps = mode == Mode::FirstSteps;
        let origin = system::tour_read("tour-origin")
            .as_deref()
            .and_then(Origin::from_key);
        let experienced = system::tour_read("tour-level").as_deref() == Some(EXPERIENCED);
        let child = first_steps.then(Child::load).flatten();
        let (wallpapers, avatars) = if first_steps {
            (
                system::wallpapers()
                    .into_iter()
                    .map(|(wallpaper, thumb)| (wallpaper, widget::image::Handle::from_path(thumb)))
                    .collect(),
                style::waiting_pictures(&system::avatars()),
            )
        } else {
            (Vec::new(), Vec::new())
        };
        let mut app = App {
            tour: std::marker::PhantomData,
            core,
            pages: pages(&mode, origin, experienced, child.as_ref()),
            mode: mode.clone(),
            width: SHORTCUTS_SIZE.0,
            origin,
            experienced,
            child,
            page_i: 0,
            toasts: Toasts::new(Message::CloseToast),
            welcome: [HERO, LOGO]
                .into_iter()
                .map(host::file)
                .find(|path| path.exists())
                .map(widget::svg::Handle::from_path),
            dark: system::is_dark(),
            wallpapers,
            wallpaper: system::current_wallpaper(),
            avatars,
            avatar: None,
            bottom_bar: layout::bottom_bar(),
            look_changed: false,
            installed: BTreeSet::new(),
            web_apps: Vec::new(),
            preinstall: if first_steps {
                system::preinstall_apps()
            } else {
                Vec::new()
            },
            preinstall_running: false,
            picks: vec![BTreeSet::new(); CATEGORIES.len()],
            brew: BTreeSet::new(),
            sub: None,
            bitwarden_pending: false,
            install: Install::Idle,
            cards: Vec::new(),
            leaving: false,
            computer: None,
            readiness: None,
            nvidia: Nvidia::Idle,
            computer_shown: false,
            tried: BTreeSet::new(),
            tiling: system::tiling(),
            display: None,
            display_read: false,
            language: if mode == Mode::Live {
                live_locale::current()
            } else {
                live_locale::Current::default()
            },
        };
        let title = match &mode {
            Mode::Live => tr("Welcome to Sterenn OS").to_owned(),
            Mode::FirstSteps => tr("First steps").to_owned(),
            Mode::Shortcuts => tr("Keyboard shortcuts").to_owned(),
            Mode::Belongings => tr("Bring your things").to_owned(),
            Mode::Open(file) => fill(tr("“{}” does not install here"), &short_name(file)),
        };
        // The sheet's header bar (it has one, for its close button) shows
        // its name, as in Tools and Parental controls
        if mode == Mode::Shortcuts {
            app.set_header_title(title.clone());
        }
        let mut tasks = vec![match app.core.main_window_id() {
            Some(id) => app.set_window_title(title, id),
            None => Task::none(),
        }];
        // The pictures, cut round after the window is up, and the one in
        // use, outlined as chosen (Message::Avatars)
        if !app.avatars.is_empty() {
            let paths = app
                .avatars
                .iter()
                .map(|avatar| avatar.path.clone())
                .collect();
            tasks.push(blocking(
                move || (style::round_pictures(paths), system::current_avatar()),
                |(avatars, current)| Message::Avatars(avatars, current),
            ));
        }
        // (A child's tour installs nothing and sets nothing of the
        // computer)
        if first_steps && app.child.is_none() {
            tasks.push(check_apps());
            tasks.push(blocking(system::computer, Message::Computer));
        }
        if matches!(mode, Mode::Open(_)) {
            tasks.push(check_apps());
        }
        if mode == Mode::Live {
            tasks.push(blocking(readiness::run, Message::Readiness));
        }
        if matches!(mode, Mode::FirstSteps | Mode::Live) && app.child.is_none() {
            tasks.push(blocking(display_size::state, Message::DisplayState));
        }
        (app, Task::batch(tasks))
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            // (a double click on Next goes to the next page, not two away)
            Message::PageOpen(page_i) => {
                let two_away = page_i > self.page_i && double_click::is_second();
                if page_i < self.pages.len() && !two_away {
                    self.page_i = page_i;
                }
            }
            // Under the dialog of something that did not work, the pages
            // do not turn: Back closes it, as Escape does
            Message::Turn(delta) if !self.cards.is_empty() => {
                if delta < 0 {
                    failure::step_back(&mut self.cards);
                }
            }
            // Back with a list of apps open: the page's kinds of apps first
            Message::Turn(delta) if delta < 0 && self.sub.is_some() => self.sub = None,
            Message::Turn(delta) => {
                if let Some(page_i) = self.page_i.checked_add_signed(delta)
                    && page_i < self.pages.len()
                {
                    self.page_i = page_i;
                }
            }
            // (Not under the dialog of something that did not work)
            Message::Enter if !self.cards.is_empty() => {}
            Message::Keys(key) => return sterenn_apps::page_keys::scroll(key, Message::Keys),
            Message::Enter => {
                if let Some(message) = self.next_message() {
                    return self.update(message);
                }
            }
            // (A program is starting, and the window closes once it runs)
            Message::Run(..) | Message::Open(..) if self.leaving => {}
            Message::Run(title, action) => return self.run(title, action),
            Message::Open(title, program, args) => {
                let retry = Message::Open(title, program, args.clone());
                return self.leave(title, program, args, retry);
            }
            Message::CloseToast(id) => self.toasts.remove(id),
            Message::Exit => sterenn_apps::quit(),
            Message::Later => {
                // (sterenn-first-steps-autostart opens the tour at the next
                // login when the pending file is there)
                if system::tour_read(LATER_USED).is_none() {
                    system::tour_write(LATER_USED, "");
                    system::tour_write(PENDING, "");
                }
                sterenn_apps::quit()
            }
            Message::Finish => {
                // (Later, then the tour opened from the app library and
                // finished: it is not to come back)
                system::tour_forget(PENDING);
                sterenn_apps::quit()
            }
            Message::ShowComputer => self.computer_shown = true,
            Message::Level(experienced) => {
                self.experienced = experienced;
                system::tour_write("tour-level", if experienced { EXPERIENCED } else { "" });
                self.rebuild_pages();
            }
            Message::Origin(origin) => {
                // A second click on the chosen card takes the choice back,
                // the one of a double click does not
                if double_click::is_second() {
                    return Task::none();
                }
                self.origin = (self.origin != Some(origin)).then_some(origin);
                system::tour_write("tour-origin", self.origin.map_or("", Origin::key));
                self.rebuild_pages();
            }
            Message::Dark(dark) => match system::set_dark(dark) {
                Ok(()) => {
                    self.dark = dark;
                    self.look_changed = true;
                }
                Err(error) => self.fail(
                    tr(if dark { "Dark" } else { "Light" }),
                    failure::local(&error),
                    Message::Dark(dark),
                ),
            },
            Message::Display(large) => {
                return blocking(
                    move || display_size::set(large),
                    move |result| Message::DisplayDone(large, result),
                );
            }
            Message::DisplayState(state) => {
                self.display = state;
                self.display_read = true;
            }
            Message::DisplayDone(large, result) => match result {
                Ok(()) => self.display = Some(large),
                Err(error) => self.fail(
                    tr("Display"),
                    failure::local(&error),
                    Message::Display(large),
                ),
            },
            Message::Wallpaper(i) => {
                if let Some((path, _)) = self.wallpapers.get(i) {
                    match system::set_wallpaper(path) {
                        Ok(()) => {
                            self.wallpaper = Some(path.clone());
                            self.look_changed = true;
                            if self.child.is_some() {
                                missions::done_in_tour(missions::data::Check::Wallpaper);
                            }
                        }
                        Err(error) => self.fail(
                            tr("Wallpaper"),
                            failure::local(&error),
                            Message::Wallpaper(i),
                        ),
                    }
                }
            }
            Message::Avatars(avatars, current) => {
                // The one chosen meanwhile stays chosen, or else the one in
                // use (a picture that could not be read is left out)
                let chosen = self
                    .avatar
                    .and_then(|i| self.avatars.get(i))
                    .map(|avatar| avatar.path.clone())
                    .or(current);
                self.avatar = chosen
                    .and_then(|chosen| avatars.iter().position(|avatar| avatar.path == chosen));
                self.avatars = avatars;
            }
            Message::Avatar(i) => {
                if let Some(avatar) = self.avatars.get(i) {
                    let path = avatar.path.clone();
                    // Shown as chosen at once: the accounts service takes
                    // a moment
                    let before = self.avatar.replace(i);
                    self.look_changed = true;
                    return blocking(
                        move || system::set_avatar(&path),
                        move |done| Message::AvatarDone(before, i, done),
                    );
                }
            }
            Message::AvatarDone(before, i, done) => {
                if let Err(error) = done {
                    if self.avatar == Some(i) {
                        self.avatar = before;
                    }
                    self.fail(
                        tr("Your picture"),
                        failure::local(&error),
                        Message::Avatar(i),
                    );
                } else if self.child.is_some() {
                    missions::done_in_tour(missions::data::Check::Picture);
                }
            }
            Message::Layout(bottom) => match layout::set_bottom_bar(bottom) {
                Ok(()) => {
                    self.bottom_bar = bottom;
                    self.look_changed = true;
                }
                Err(error) => self.fail(
                    tr(if bottom {
                        "Bar at the bottom"
                    } else {
                        "Panel and dock"
                    }),
                    failure::local(&error),
                    Message::Layout(bottom),
                ),
            },
            Message::Pick(n, i, on) => {
                if on {
                    self.picks[n].insert(i);
                } else {
                    self.picks[n].remove(&i);
                }
            }
            Message::Sub(sub) => self.sub = sub,
            Message::InstallAndNext => return self.install_chosen(),
            Message::InstallDone(outcome) => return self.install_done(outcome),
            Message::InstallAgain(apps, tools) => return self.install_again(apps, tools),
            Message::Tick => {
                return check_apps();
            }
            Message::Apps(apps, brew, running, web_apps) => {
                // Bitwarden just installed: its Firefox extension too
                if self.bitwarden_pending && apps.contains(BITWARDEN) {
                    self.bitwarden_pending = false;
                    // (Not asked for by a button: nothing to say when the
                    // page does not open)
                    spawn(BITWARDEN_EXTENSION[0], &BITWARDEN_EXTENSION[1..]);
                }
                self.installed = apps;
                self.brew = brew;
                self.preinstall_running = running;
                self.web_apps = web_apps;
            }
            Message::OpenApp(i) => return self.open_child_app(i),
            Message::Computer(computer) => {
                self.computer = Some(computer);
            }
            Message::Readiness(checks) => {
                self.readiness = Some(checks);
            }
            Message::ChangeLanguage => return self.change_language(),
            Message::LanguageChanged => self.language = live_locale::current(),
            Message::CopyReport => {
                if let Some(checks) = &self.readiness {
                    let report = readiness::report(checks, &readiness::os_version());
                    return Task::batch([
                        cosmic::iced::clipboard::write(report),
                        self.toast("Copied."),
                    ]);
                }
            }
            Message::SwitchNvidia => {
                self.nvidia = Nvidia::Switching;
                let args = [system::UPDATES_HELPER, "edition", "nvidia"];
                return Task::perform(
                    after_close::told(
                        tr("NVIDIA graphics card"),
                        failure::run("pkexec", args.map(str::to_owned).to_vec(), None),
                    ),
                    |outcome| cosmic::Action::App(Message::NvidiaDone(outcome)),
                );
            }
            Message::NvidiaDone(outcome) => {
                // (None: the password prompt was dismissed)
                self.nvidia = if outcome == Some(Ok(())) {
                    Nvidia::Switched
                } else {
                    Nvidia::Idle
                };
                if let Some(Err(failure)) = outcome {
                    self.fail(tr("NVIDIA graphics card"), failure, Message::SwitchNvidia);
                }
            }
            Message::Battery(on) => {
                if let Some(device) = self.computer.as_ref().and_then(|c| c.battery.clone()) {
                    return blocking(
                        move || system::set_battery_limit(&device, on),
                        move |done| Message::BatteryDone(on, done),
                    );
                }
            }
            Message::BatteryDone(on, done) => match done {
                Ok(()) => {
                    if let Some(computer) = &mut self.computer {
                        computer.battery_limit = Some(on);
                    }
                }
                Err(error) => self.fail(
                    tr("Take care of the battery"),
                    failure::local(&error),
                    Message::Battery(on),
                ),
            },
            Message::Try(thing) => {
                let title = thing.texts().0;
                match thing.program() {
                    Some(program) => {
                        self.tried.insert(thing);
                        return self.launch(title, &[program], Message::Try(thing));
                    }
                    None => {
                        let on = !self.tiling;
                        match system::set_tiling(on) {
                            Ok(()) => {
                                self.tiling = on;
                                self.tried.insert(thing);
                            }
                            Err(error) => {
                                self.fail(tr(title), failure::local(&error), Message::Try(thing));
                            }
                        }
                    }
                }
            }
            Message::Failed(failed) => {
                // (The window stays: the program it was leaving for did not
                // start)
                self.leaving = false;
                self.cards.push(Card::from(*failed));
            }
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

    /// Something that did not work: a dialog over the page, wherever the
    /// person is (a card in the page would push its rows down), one at a
    /// time
    fn dialog(&self) -> Option<Element<'_, Message>> {
        let card = self.cards.first()?.dialog(Message::Card);
        Some(sterenn_apps::space_key::in_dialog(card))
    }

    /// Escape closes the dialog of what did not work, else the window
    fn on_escape(&mut self) -> Task<Message> {
        if !self.cards.is_empty() {
            failure::step_back(&mut self.cards);
            return Task::none();
        }
        if self.sub.is_some() {
            return self.update(Message::Sub(None));
        }
        // On a tour's page, Escape is Later (docs/interface.md)
        if self.mode == Mode::FirstSteps {
            return self.update(Message::Later);
        }
        sterenn_apps::quit()
    }

    /// Closing the window ends the app (lib.rs, quit)
    fn on_close_requested(&self, id: cosmic::iced::window::Id) -> Option<Message> {
        sterenn_apps::quit_if_main(&self.core, id);
        None
    }

    fn subscription(&self) -> Subscription<Message> {
        // Alt+Left and Alt+Right turn the pages (also used by the CI boot
        // test), and the mouse's back button as Alt+Left. Enter does what
        // the suggested button does, unless a widget (a focused button, a
        // text field) took it
        let keys = event::listen_with(|event, status, _window| match event {
            Event::Mouse(cosmic::iced::mouse::Event::ButtonPressed(
                cosmic::iced::mouse::Button::Back,
            )) => Some(Message::Turn(-1)),
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: Key::Named(named),
                modifiers,
                ..
            }) if modifiers.alt() => match named {
                Named::ArrowRight => Some(Message::Turn(1)),
                Named::ArrowLeft => Some(Message::Turn(-1)),
                _ => None,
            },
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: Key::Named(Named::Enter),
                modifiers,
                repeat: false,
                ..
            }) if modifiers.is_empty() && status == event::Status::Ignored => Some(Message::Enter),
            _ => None,
        });
        let mut all = vec![keys, sterenn_apps::page_keys::keys().map(Message::Keys)];
        // While apps install, look again every few seconds
        if self.preinstall_progress().is_some() || matches!(self.install, Install::Running { .. }) {
            all.push(cosmic::iced::time::every(Duration::from_secs(3)).map(|_| Message::Tick));
        }
        Subscription::batch(all)
    }

    fn on_window_resize(&mut self, id: cosmic::iced::window::Id, width: f32, _height: f32) {
        if self.core.main_window_is(id) {
            self.width = width;
        }
    }

    fn view(&self) -> Element<'_, Message> {
        let page = match &self.mode {
            Mode::Open(file) => self.open_view(file),
            Mode::Shortcuts => self.shortcuts_view(),
            Mode::Belongings => self.belongings_view(),
            Mode::FirstSteps | Mode::Live => self.page_view(),
        };
        sterenn_apps::space_key::like_enter(page)
    }
}

#[cfg(test)]
#[path = "main_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tour_use_tests.rs"]
mod use_tests;
