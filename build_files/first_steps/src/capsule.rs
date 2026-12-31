// Capsule of the day: a picture of space each day a person signs in, with a
// title and two sentences for children of about ten, kept in an album that
// grows day after day. Any of them can become the wallpaper. The pictures
// are in the system: nothing is ever asked of the network.
//
//   sterenn-capsule                    the window
//   sterenn-capsule --notice           at sign-in (autostart): today's capsule, told once
//   sterenn-capsule --check            every text has its translations, within its length
//   sterenn-capsule --check-pictures   every picture is in the system (the image test)
//
// The capsules: capsule_data.rs. The window's look: capsule_view.rs. What a
// person keeps: capsule_store.rs.

use cosmic::app::{Core, Settings, Task};
use cosmic::iced::{Event, Limits, Subscription, event, window};
use cosmic::widget;
use cosmic::{Application, ApplicationExt, Element, executor};
use std::path::PathBuf;
use sterenn_apps::calendar::{MONTHS, WEEKDAYS, day_number, weekday_of};
use sterenn_apps::failure::{self, Card, CardAction, CardMessage};
use sterenn_apps::page_keys::{self, PageKey};
use sterenn_apps::toasts::Toasts;
use sterenn_apps::{host, i18n, own_apps, style, system};

mod capsule_data;
mod capsule_store;
mod capsule_view;

use capsule_data::Capsule;
use i18n::tr;

const CAPSULE: &str = "/usr/libexec/sterenn-capsule";
/// The app's own symbol, its launcher's
const ICON: &str = "sterenn-capsule";
const APP_ID: &str = "io.github.sterenn_os.Capsule";
/// The window's default size (docs/interface.md)
const SIZE: (f32, f32) = (760.0, 740.0);
/// The album's capsules on one page: three rows of four
pub const PER_PAGE: usize = 12;

pub const TEXTS: &[&str] = &[
    "Capsule of the day",
    "{weekday}, {month} {day}",
    "{weekday}, {month} 1",
    "Picture: {}",
    "notification|Look",
    "A new picture of space is waiting in your album.",
    "Set as wallpaper",
    "Wallpaper changed.",
    "Undo (Ctrl + Z)",
];

/// The app, run as sterenn-capsule (multicall.rs starts it)
pub fn main() -> Result<(), Box<dyn std::error::Error>> {
    i18n::init(&i18n::CAPSULE);
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--check") {
        std::process::exit(if checked() { 0 } else { 1 });
    }
    if args.iter().any(|arg| arg == "--check-pictures") {
        std::process::exit(if pictures_checked() { 0 } else { 1 });
    }
    if args.iter().any(|arg| arg == "--notice") {
        notice();
        return Ok(());
    }
    let settings = Settings::default()
        .size(cosmic::iced::Size::new(SIZE.0, SIZE.1))
        .size_limits(Limits::NONE.min_width(700.0).min_height(480.0));
    cosmic::app::run::<App>(settings, ())?;
    Ok(())
}

/// Every text in the catalog, and each capsule's title and text within
/// their length in every language
fn checked() -> bool {
    let all = capsule_data::all();
    let mut texts: Vec<&str> = [
        TEXTS,
        &WEEKDAYS,
        &MONTHS,
        capsule_view::TEXTS,
        failure::TEXTS,
        sterenn_apps::units::TEXTS,
    ]
    .concat();
    texts.extend(all.iter().flat_map(|capsule| [capsule.title, capsule.text]));
    let mut ok = i18n::check(&i18n::CAPSULE, &texts) && !all.is_empty();
    for (lang, po) in i18n::CAPSULE.languages {
        for (english, translated) in i18n::parse_po(po) {
            let most = if all.iter().any(|capsule| capsule.title == english) {
                capsule_data::TITLE_MOST
            } else if all.iter().any(|capsule| capsule.text == english) {
                capsule_data::TEXT_MOST
            } else {
                continue;
            };
            if translated.chars().count() > most {
                eprintln!("{lang}: longer than {most} characters: {translated}");
                ok = false;
            }
        }
    }
    for capsule in all.iter().filter(|capsule| capsule.credit.is_empty()) {
        eprintln!("{}: no credit", capsule.slug);
        ok = false;
    }
    ok
}

/// Each capsule's picture and its small copy, at their sizes
fn pictures_checked() -> bool {
    let mut ok = true;
    for capsule in capsule_data::all() {
        for (path, size) in [
            (capsule.picture(), (1920, 1080)),
            (capsule.thumb(), (270, 180)),
        ] {
            let found = std::fs::read(&path)
                .ok()
                .and_then(|bytes| capsule_data::jpeg_size(&bytes));
            if found != Some(size) {
                eprintln!("{}: {found:?}, not {size:?}", path.display());
                ok = false;
            }
        }
    }
    ok
}

/// "Monday, December 14" (the first of a month has its own: "1er décembre")
pub fn date_words(date: &str) -> Option<String> {
    let number = day_number(date)?;
    let mut parts = date
        .split('-')
        .skip(1)
        .filter_map(|part| part.parse::<usize>().ok());
    let (month, day) = (parts.next()?, parts.next()?);
    let weekday = WEEKDAYS[weekday_of(number) as usize - 1];
    let text = if day == 1 {
        tr("{weekday}, {month} 1")
    } else {
        tr("{weekday}, {month} {day}")
    };
    Some(
        text.replace("{weekday}", tr(weekday))
            .replace("{month}", tr(MONTHS.get(month.checked_sub(1)?)?))
            .replace("{day}", &day.to_string()),
    )
}

/// At sign-in: today's capsule, the first time today, and one notification
/// for it, unless the person turned it off or put the app away, a parent
/// did not allow the app, or the first steps tour opens
fn notice() {
    if own_apps::is_away(own_apps::CAPSULE) {
        return;
    }
    let user = host::env("USER").unwrap_or_default();
    let rules = sterenn_apps::parental_rules::Rules::load(&user);
    if rules.is_some_and(|rules| !rules.allows_app(APP_ID)) {
        return;
    }
    let all = capsule_data::all();
    let mut days = capsule_store::days();
    let Some(n) = capsule_store::receive(&mut days, &capsule_store::today(), all.len()) else {
        return;
    };
    if let Err(error) = capsule_store::save_days(&days) {
        eprintln!("Capsule of the day: {error}");
        return;
    }
    if !capsule_store::tell() || system::tour_opens() {
        return;
    }
    let action = format!("look={}", tr("notification|Look"));
    let output = host::program("notify-send")
        .args([
            "--app-name",
            tr("Capsule of the day"),
            "--icon",
            ICON,
            "--action",
            &action,
            "--wait",
            tr(all[n].title),
            tr("A new picture of space is waiting in your album."),
        ])
        .stdin(std::process::Stdio::null())
        .output();
    let look = output.is_ok_and(|output| String::from_utf8_lossy(&output.stdout).trim() == "look");
    if look {
        // As a unit of its own, so that the window stays once this ends
        let started = host::program("systemd-run")
            .args(["--user", "--quiet", "--collect", "--", CAPSULE])
            .stdin(std::process::Stdio::null())
            .status();
        if !started.is_ok_and(|status| status.success()) {
            let _ = host::program(CAPSULE)
                .stdin(std::process::Stdio::null())
                .spawn();
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Capsule,
    Album,
}

#[derive(Clone, Debug)]
pub enum Message {
    /// A capsule of the album, on the first page
    Open(usize),
    Page(Page),
    /// The album's earlier (1) or more recent (-1) capsules
    Turn(i64),
    /// The capsule of today, from the album's way up
    Today,
    Wallpaper,
    /// Undo: the wallpaper before
    Undo(widget::ToastId, PathBuf),
    CloseToast(widget::ToastId),
    Settings,
    /// The "?": this window's part of the guide
    Help,
    Tell(bool),
    Close,
    Back,
    /// The window came back in front: the wallpaper may have changed
    Focused,
    Keys(PageKey),
    Card(CardMessage),
}

pub struct App {
    core: Core,
    /// The days the capsules arrived: as many as there are capsules received
    pub(crate) days: Vec<String>,
    /// The capsule shown on the first page
    pub(crate) shown: usize,
    pub(crate) page: Page,
    /// The album's page, 0 for the most recent capsules
    pub(crate) turned: usize,
    pub(crate) wallpaper: Option<PathBuf>,
    pub(crate) settings: bool,
    pub(crate) tell: bool,
    cards: Vec<Card<Message>>,
    toasts: Toasts<Message>,
}

impl App {
    pub(crate) fn capsule(&self) -> &'static Capsule {
        let all = capsule_data::all();
        &all[self.shown.min(all.len() - 1)]
    }

    /// How many capsules arrived (at least the one shown)
    pub(crate) fn received(&self) -> usize {
        self.days.len().max(1)
    }

    pub(crate) fn pages(&self) -> usize {
        self.received().div_ceil(PER_PAGE)
    }

    pub(crate) fn is_wallpaper(&self) -> bool {
        self.wallpaper.as_deref() == Some(self.capsule().picture().as_path())
    }

    /// The capsule shown is not today's (opened from the album)
    pub(crate) fn older(&self) -> bool {
        self.shown + 1 < self.received()
    }

    /// Escape, Alt + Left: the settings close. The album goes back to
    /// today's capsule, an older capsule to the album
    fn back(&mut self) -> Task<Message> {
        if !self.cards.is_empty() {
            failure::step_back(&mut self.cards);
        } else if self.settings {
            self.settings = false;
        } else if self.page == Page::Album {
            return self.update(Message::Today);
        } else if self.older() {
            return self.update(Message::Page(Page::Album));
        }
        Task::none()
    }

    fn top() -> Task<Message> {
        cosmic::iced::widget::scrollable::snap_to(
            cosmic::iced::widget::Id::new(page_keys::PAGE),
            cosmic::iced::widget::scrollable::RelativeOffset {
                x: Some(0.0),
                y: Some(0.0),
            },
        )
    }
}

impl Application for App {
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
        // Opened before the sign-in's notice: today's capsule comes now
        let mut days = capsule_store::days();
        let total = capsule_data::all().len();
        if capsule_store::receive(&mut days, &capsule_store::today(), total).is_some()
            && let Err(error) = capsule_store::save_days(&days)
        {
            eprintln!("Capsule of the day: {error}");
        }
        days.truncate(total);
        let mut app = App {
            core,
            shown: days.len().saturating_sub(1),
            days,
            page: Page::Capsule,
            turned: 0,
            wallpaper: system::current_wallpaper(),
            settings: false,
            tell: capsule_store::tell(),
            cards: Vec::new(),
            toasts: Toasts::new(Message::CloseToast),
        };
        let title = match app.core.main_window_id() {
            Some(id) => app.set_window_title(tr("Capsule of the day").to_owned(), id),
            None => Task::none(),
        };
        (app, title)
    }

    /// Escape: closes a dialog, then goes back to the capsule
    fn on_escape(&mut self) -> Task<Message> {
        self.update(Message::Back)
    }

    fn on_close_requested(&self, id: window::Id) -> Option<Message> {
        sterenn_apps::quit_if_main(&self.core, id);
        None
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Open(n) => {
                self.shown = n.min(self.received() - 1);
                self.page = Page::Capsule;
                return App::top();
            }
            Message::Page(page) => {
                self.page = page;
                if page == Page::Album {
                    // The page that holds the capsule shown
                    self.turned = (self.received() - 1 - self.shown) / PER_PAGE;
                }
                return App::top();
            }
            Message::Turn(step) => {
                let last = self.pages().saturating_sub(1) as i64;
                self.turned = (self.turned as i64 + step).clamp(0, last) as usize;
            }
            Message::Today => {
                self.shown = self.received() - 1;
                self.page = Page::Capsule;
                return App::top();
            }
            Message::Wallpaper => {
                let picture = self.capsule().picture();
                match system::set_wallpaper(&picture) {
                    Ok(()) => {
                        let before = self.wallpaper.replace(picture);
                        let mut toast = widget::toaster::Toast::new(tr("Wallpaper changed."));
                        if let Some(before) = before {
                            toast = self
                                .toasts
                                .with_undo(toast, move |id| Message::Undo(id, before.clone()));
                        }
                        return self.toasts.push(toast).map(cosmic::Action::App);
                    }
                    Err(error) => self.cards.push(Card::new(
                        tr("Set as wallpaper"),
                        failure::local(&error),
                        Message::Wallpaper,
                    )),
                }
            }
            Message::Undo(toast, before) => {
                self.toasts.remove(toast);
                match system::set_wallpaper(&before) {
                    Ok(()) => self.wallpaper = Some(before),
                    Err(error) => self.cards.push(Card::new(
                        tr("Set as wallpaper"),
                        failure::local(&error),
                        Message::Undo(toast, before),
                    )),
                }
            }
            Message::CloseToast(toast) => self.toasts.remove(toast),
            Message::Settings => self.settings = true,
            Message::Help => sterenn_apps::open_guide("docs/apps/#capsule"),
            // (not saved: the switch goes back, and the card says why)
            Message::Tell(on) => match capsule_store::save_tell(on) {
                Ok(()) => self.tell = on,
                Err(error) => self.cards.push(Card::new(
                    tr("Tell me when a new capsule is there"),
                    failure::local(&error.to_string()),
                    Message::Tell(on),
                )),
            },
            Message::Close => self.settings = false,
            Message::Back => return self.back(),
            Message::Focused => self.wallpaper = system::current_wallpaper(),
            Message::Keys(key) => return page_keys::scroll(key, Message::Keys),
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
        // Back as in a web browser. The window back in front
        let back = event::listen_with(|event, status, _| match event {
            _ if page_keys::is_back(&event, status) => Some(Message::Back),
            Event::Window(window::Event::Focused) => Some(Message::Focused),
            _ => None,
        });
        Subscription::batch([back, page_keys::keys().map(Message::Keys)])
    }

    fn view(&self) -> Element<'_, Message> {
        let page = match self.page {
            Page::Capsule => capsule_view::capsule(self),
            Page::Album => capsule_view::album(self),
        };
        self.toasts.over(page)
    }

    fn dialog(&self) -> Option<Element<'_, Message>> {
        let dialog = match self.cards.first() {
            Some(card) => Some(card.dialog(Message::Card)),
            None => self.settings.then(|| capsule_view::settings_dialog(self)),
        };
        dialog.map(sterenn_apps::space_key::in_dialog)
    }
}

#[cfg(test)]
mod fits_check;

#[cfg(test)]
mod tests {
    use super::*;

    /// As the build of the image checks (`--check`)
    #[test]
    fn every_text_is_translated() {
        assert!(checked());
    }

    /// At the default size, in every language: today's capsule, the album
    /// with every capsule received, each older capsule on a day whose name is
    /// long, and Settings
    #[test]
    fn everything_fits() {
        fits_check::each_language("tests::everything_fits", || {
            i18n::init(&i18n::CAPSULE);
            let all = capsule_data::all().len();
            let (mut app, _) = App::init(Core::default(), ());
            app.days = (1..=all)
                .map(|day| format!("2026-01-{:02}", day % 28 + 1))
                .collect();
            app.shown = all - 1;
            let mut wrong = Vec::new();
            fits_check::look_first(&mut wrong, &app, SIZE, "Today's capsule");
            let _ = app.update(Message::Page(Page::Album));
            fits_check::look(&mut wrong, &app, SIZE, "Album");
            app.page = Page::Capsule;
            for at in 0..all - 1 {
                app.shown = at;
                app.days[at] = "2026-09-30".to_owned();
                let mut lines = Vec::new();
                fits_check::look(&mut lines, &app, SIZE, "An older capsule");
                let slug = capsule_data::all()[at].slug;
                wrong.extend(lines.iter().map(|line| format!("{slug}: {line}")));
            }
            app.settings = true;
            fits_check::look_first(&mut wrong, &app, SIZE, "Settings");
            wrong
        });
    }

    #[test]
    fn dates() {
        assert_eq!(day_number("1970-01-01"), Some(0));
        assert_eq!(day_number("2026-12-14"), Some(20_801));
        assert_eq!(day_number("2028-02-29"), Some(21_243));
        assert_eq!(day_number("not a date"), None);
        // 2026-12-14 was a Monday, 2027-01-01 a Friday
        assert_eq!(
            date_words("2026-12-14").as_deref(),
            Some("Monday, December 14")
        );
        assert_eq!(
            date_words("2027-01-01").as_deref(),
            Some("Friday, January 1")
        );
    }
}

#[cfg(test)]
mod press_check;
#[cfg(test)]
mod use_check;
#[cfg(test)]
#[path = "capsule_use_tests.rs"]
mod use_tests;
