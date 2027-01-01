// Tonight's sky: the real sky of this evening over the family's town, three
// things to look for, and a notebook of what each person has seen. All of
// it is computed on the computer: nothing is ever asked of the network.
//
//   sterenn-sky              the window
//   sterenn-sky --show ID    the window, turned to a sight (a notification's button)
//   sterenn-sky --notice     at sign-in (autostart): a notification on special evenings
//   sterenn-sky --check      every text has its translations
//
// Astronomy: sky_astro.rs. Stars, figures, towns: sky_data.rs. Sights:
// sky_sights.rs. When they show: sky_tonight.rs. Chart: sky_chart.rs. The
// window's look: sky_view.rs. What a person keeps: sky_store.rs.

use cosmic::app::{Core, Settings, Task};
use cosmic::iced::{Limits, Subscription, event, window};
use cosmic::widget::{self, segmented_button};
use cosmic::{Application, ApplicationExt, Element, executor};
use sky_chart::{Scene, VIEWS, View};
use sky_sights::{Kind, Sight, Tab};
use sky_tonight::{Here, Snapshot};
use std::collections::BTreeMap;
use std::time::Duration;
use sterenn_apps::calendar::{MONTHS, WEEKDAYS, weekday_of};
use sterenn_apps::failure::{self, Card, CardAction, CardMessage};
use sterenn_apps::page_keys::{self, PageKey};
use sterenn_apps::style::Tabs;
use sterenn_apps::toasts::Toasts;
use sterenn_apps::{host, i18n, style};

mod sky_astro;
mod sky_chart;
mod sky_data;
mod sky_sights;
mod sky_store;
mod sky_tonight;
mod sky_view;

use i18n::{fill, tr};

const SKY: &str = "/usr/libexec/sterenn-sky";
/// The app's own symbol, its launcher's
const ICON: &str = "sterenn-sky";
const APP_ID: &str = "io.github.sterenn_os.Sky";
/// The window's default size (docs/interface.md)
const SIZE: (f32, f32) = (760.0, 690.0);

/// The constellation of each Sterenn OS release, its star's
/// (build_files/release-names)
const EDITIONS: [(&str, &str); 15] = [
    ("Polaris", "UMi"),
    ("Arcturus", "Boo"),
    ("Sirius", "CMa"),
    ("Vega", "Lyr"),
    ("Betelgeuse", "Ori"),
    ("Altair", "Aql"),
    ("Aldebaran", "Tau"),
    ("Antares", "Sco"),
    ("Capella", "Aur"),
    ("Deneb", "Cyg"),
    ("Rigel", "Ori"),
    ("Spica", "Vir"),
    ("Pollux", "Gem"),
    ("Regulus", "Leo"),
    ("Procyon", "CMi"),
];

pub const TEXTS: &[&str] = &[
    "Tonight’s sky",
    "From {place}, {date}.",
    "{weekday}, {month} {day}",
    "{weekday}, {month} 1",
    "{month} {day}",
    "{month} 1",
    "{month} {year}",
    "{}: shooting stars at their best tonight.",
    "The Moon next to {} tonight.",
    "Show",
    "Removed from your notebook.",
    "Undo",
    "Undo (Ctrl + Z)",
];

/// The app, run as sterenn-sky (multicall.rs starts it)
pub fn main() -> Result<(), Box<dyn std::error::Error>> {
    i18n::init(&i18n::SKY);
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--check") {
        std::process::exit(if checked() { 0 } else { 1 });
    }
    if args.iter().any(|arg| arg == "--notice") {
        notice();
        return Ok(());
    }
    let shown = args
        .iter()
        .position(|arg| arg == "--show")
        .and_then(|at| args.get(at + 1))
        .cloned();
    let settings = Settings::default()
        .size(cosmic::iced::Size::new(SIZE.0, SIZE.1))
        .size_limits(Limits::NONE.min_width(700.0).min_height(480.0));
    cosmic::app::run::<App>(settings, shown)?;
    Ok(())
}

/// Every text of the app is in the catalog, translated, and its data is
/// whole
fn checked() -> bool {
    let mut texts: Vec<&str> = [
        TEXTS,
        &WEEKDAYS,
        &MONTHS,
        sky_view::TEXTS,
        sky_chart::TEXTS,
        failure::TEXTS,
        sterenn_apps::units::TEXTS,
    ]
    .concat();
    for text in sky_sights::texts() {
        if !texts.contains(&text) {
            texts.push(text);
        }
    }
    i18n::check(&i18n::SKY, &texts) && checked_data()
}

/// The data the app was built with is whole: every figure's star found
fn checked_data() -> bool {
    let sky = sky_data::sky();
    let empty: Vec<&str> = sky
        .figures
        .iter()
        .filter(|figure| figure.chains.iter().any(|chain| chain.len() < 2))
        .map(|figure| figure.name)
        .collect();
    for name in &empty {
        eprintln!("A figure with a missing star: {name}");
    }
    empty.is_empty() && sky.stars.len() > 1000 && !sky_data::towns().towns.is_empty()
}

/// The clock's offset from UTC now, in seconds ("+0100")
fn utc_offset() -> i64 {
    let output = host::program("date")
        .arg("+%z")
        .stdin(std::process::Stdio::null())
        .output();
    let text = output
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
        .unwrap_or_default();
    let sign = if text.starts_with('-') { -1 } else { 1 };
    let digits = text.trim_start_matches(['+', '-']);
    match (
        digits.get(..2).map(str::parse::<i64>),
        digits.get(2..4).map(str::parse::<i64>),
    ) {
        (Some(Ok(hours)), Some(Ok(minutes))) => sign * (hours * 3600 + minutes * 60),
        _ => 0,
    }
}

fn now() -> i64 {
    #[cfg(test)]
    if let Some(now) = use_tests::clock() {
        return now;
    }
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |now| now.as_secs() as i64)
}

/// The place of the sky: the town chosen, else the time zone's, with its
/// name in the session's language
fn place(settings: &sky_store::Settings) -> (Here, String) {
    let towns = sky_data::towns();
    let offset = utc_offset();
    if let Some(town) = &settings.town {
        let name = towns
            .at(town.lat, town.lon)
            .map_or_else(|| town.name.clone(), |found| found.name().to_owned());
        return (
            Here {
                lat: town.lat,
                lon: town.lon,
                offset,
            },
            name,
        );
    }
    let town = towns.of_time_zone();
    (
        Here {
            lat: town.lat,
            lon: town.lon,
            offset,
        },
        town.name().to_owned(),
    )
}

/// The constellation of the release that runs
fn edition() -> Option<&'static str> {
    let name = sterenn_apps::edition::release_name()?;
    EDITIONS
        .iter()
        .find(|(star, _)| *star == name)
        .map(|(_, constellation)| *constellation)
}

/// The evening to show: tonight's, or the one going on (until dawn)
fn evening_day(here: &Here, now: i64) -> i64 {
    let day = here.evening_of(now);
    let hours = here.hours(day);
    if hours.last().is_some_and(|last| now > last + 3600) {
        day + 1
    } else {
        day
    }
}

/// "2026-12-14": how the notebook keeps an evening
fn date_key(day: i64) -> String {
    let (year, month, day) = sky_tonight::civil(day);
    format!("{year:04}-{month:02}-{day:02}")
}

/// "December 14" (the first of a month has its own: "1er décembre")
fn day_name(month: u32, day: u32) -> String {
    let month = MONTHS[(month as usize).clamp(1, 12) - 1];
    let text = if day == 1 {
        tr("{month} 1")
    } else {
        tr("{month} {day}")
    };
    text.replace("{month}", tr(month))
        .replace("{day}", &day.to_string())
}

/// The notification of a special evening: its words, from the event
fn event_words(sight: &Sight, evening: &[Snapshot]) -> String {
    match sight.kind {
        Kind::MoonNearPlanet => {
            let planet = evening.iter().find_map(sky_tonight::near_planet);
            fill(
                tr("The Moon next to {} tonight."),
                planet.map_or("", sky_chart::planet_name),
            )
        }
        _ => fill(
            tr("{}: shooting stars at their best tonight."),
            tr(sight.name),
        ),
    }
}

/// At sign-in: one notification when tonight has an event (a meteor
/// shower at its peak, the Moon next to a planet), unless the person
/// turned it off or put the app away, a parent did not allow the app, or
/// this evening was told already
fn notice() {
    // (put away in Control Center: nothing at all)
    if sterenn_apps::own_apps::is_away(sterenn_apps::own_apps::SKY) {
        return;
    }
    let settings = sky_store::settings();
    if !settings.special {
        return;
    }
    let user = host::env("USER").unwrap_or_default();
    let rules = sterenn_apps::parental_rules::Rules::load(&user);
    if rules.is_some_and(|rules| !rules.allows_app(APP_ID)) {
        return;
    }
    let (here, _) = place(&settings);
    let day = evening_day(&here, now());
    let date = date_key(day);
    if sky_store::told() == date {
        return;
    }
    let evening = here.evening(day);
    let Some(event) = sky_tonight::event(&evening) else {
        return;
    };
    sky_store::save_told(&date);
    let action = format!("show={}", tr("Show"));
    let output = host::program("notify-send")
        .args([
            "--app-name",
            tr("Tonight’s sky"),
            "--icon",
            ICON,
            "--action",
            &action,
            "--wait",
            tr("Tonight’s sky"),
            &event_words(event, &evening),
        ])
        .stdin(std::process::Stdio::null())
        .output();
    let shown = output.is_ok_and(|output| String::from_utf8_lossy(&output.stdout).trim() == "show");
    if shown {
        // As a unit of its own, so that the window stays once this ends
        let started = host::program("systemd-run")
            .args([
                "--user",
                "--quiet",
                "--collect",
                "--",
                SKY,
                "--show",
                event.id,
            ])
            .stdin(std::process::Stdio::null())
            .status();
        if !started.is_ok_and(|status| status.success()) {
            let _ = host::program(SKY)
                .args(["--show", event.id])
                .stdin(std::process::Stdio::null())
                .spawn();
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Home,
    Notebook,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialog {
    Sight(&'static str),
    Settings,
}

#[derive(Clone, Debug)]
pub enum Message {
    View(segmented_button::Entity),
    Hour(i64),
    Show(&'static str),
    Saw(&'static str),
    Remove(&'static str),
    /// Undo: the sight and the evening it was seen
    Undo(widget::ToastId, &'static str, String),
    CloseToast(widget::ToastId),
    Card(CardMessage),
    Page(Page),
    Tab(segmented_button::Entity),
    Open(&'static str),
    Settings,
    /// The "?": this window's part of the guide
    Help,
    Search(String),
    Town(usize),
    Special(bool),
    Close,
    Back,
    Tick,
    Keys(PageKey),
}

pub struct App {
    core: Core,
    pub(crate) here: Here,
    pub(crate) town: String,
    pub(crate) edition: Option<&'static str>,
    /// Tonight: its day number, its moments, the chart's hours and the one
    /// shown
    pub(crate) day: i64,
    pub(crate) evening: Vec<Snapshot>,
    pub(crate) hours: Vec<i64>,
    pub(crate) hour: usize,
    pub(crate) views: segmented_button::SingleSelectModel,
    pub(crate) view: View,
    pub(crate) scene: Scene,
    pub(crate) rows: Vec<&'static Sight>,
    pub(crate) shown: Option<&'static Sight>,
    pub(crate) notebook: BTreeMap<String, String>,
    pub(crate) reachable: Vec<&'static Sight>,
    pub(crate) page: Page,
    pub(crate) tabs: segmented_button::SingleSelectModel,
    pub(crate) tab: Tab,
    pub(crate) dialog: Option<Dialog>,
    /// When the sight of the dialog is next in the evening sky (days)
    pub(crate) next: Option<i64>,
    pub(crate) settings: sky_store::Settings,
    pub(crate) search: String,
    cards: Vec<Card<Message>>,
    toasts: Toasts<Message>,
}

impl App {
    /// Tonight, from the place and the clock
    fn tonight(&mut self) {
        self.evening_of(now());
    }

    fn evening_of(&mut self, now: i64) {
        self.day = evening_day(&self.here, now);
        self.evening = self.here.evening(self.day);
        self.hours = self.here.hours(self.day);
        // By day, the first hour after dusk. At night, the hour it is
        self.hour = self
            .hours
            .iter()
            .rposition(|hour| *hour <= now)
            .unwrap_or_default();
        let tonight = date_key(self.day);
        let before = |id: &str| self.notebook.get(id).is_some_and(|date| *date != tonight);
        self.rows = sky_tonight::proposal(&self.evening, &before, self.edition);
        self.reachable = sky_tonight::reachable(&self.here, self.day);
        self.redraw();
    }

    pub(crate) fn tonight_key(&self) -> String {
        date_key(self.day)
    }

    pub(crate) fn noted_tonight(&self, id: &str) -> bool {
        self.notebook
            .get(id)
            .is_some_and(|date| *date == self.tonight_key())
    }

    /// The sky at the hour shown
    pub(crate) fn snapshot(&self) -> Snapshot {
        let unix = self.hours.get(self.hour).copied().unwrap_or_else(now);
        Snapshot::new(unix, self.here.lat, self.here.lon)
    }

    fn redraw(&mut self) {
        self.scene = sky_chart::scene(&self.snapshot(), self.view, self.shown);
    }

    fn set_view(&mut self, view: View) {
        self.view = view;
        let entity = self
            .views
            .iter()
            .find(|entity| self.views.data::<View>(*entity) == Some(&view));
        if let Some(entity) = entity {
            self.views.choose(entity);
        }
    }

    /// Turns the chart to a sight: the hour it is highest in the evening
    /// (else later in the night, else the hour shown), the side it is on,
    /// and marks it
    fn show(&mut self, id: &str) {
        let Some(sight) = sky_sights::by_id(id) else {
            return;
        };
        self.shown = Some(sight);
        let end = self.evening.last().map_or(0, |last| last.moment.unix);
        let seen: Vec<(usize, f64, bool)> = self
            .hours
            .iter()
            .enumerate()
            .filter_map(|(at, unix)| {
                let snapshot = Snapshot::new(*unix, self.here.lat, self.here.lon);
                let place = sky_tonight::seen_at(sight.kind, &snapshot)?;
                Some((at, place.alt, *unix <= end))
            })
            .collect();
        let highest = |evening: bool| {
            seen.iter()
                .filter(|(_, _, in_evening)| *in_evening || !evening)
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(at, ..)| *at)
        };
        if let Some(at) = highest(true).or_else(|| highest(false)) {
            self.hour = at;
        }
        if let Some(place) = sky_chart::place_of_sight(sight, &self.snapshot()) {
            self.set_view(View::of(place));
        }
        self.page = Page::Home;
        self.dialog = None;
        self.redraw();
    }

    fn saw(&mut self, id: &'static str) {
        self.notebook.insert(id.to_owned(), self.tonight_key());
        self.save_notebook(tr("I saw it"), Message::Saw(id));
    }

    /// Not kept: the notebook shows what the disk holds, and the card says
    /// why (`title`, the button pressed, `retry`, its message)
    fn save_notebook(&mut self, title: &str, retry: Message) {
        if let Err(error) = sky_store::save_notebook(&self.notebook) {
            self.notebook = sky_store::notebook();
            self.cards
                .push(Card::new(title, failure::local(&error.to_string()), retry));
        }
    }

    fn save_settings(&mut self, retry: Message) {
        if let Err(error) = sky_store::save_settings(&self.settings) {
            self.settings = sky_store::settings();
            self.cards.push(Card::new(
                tr("Settings"),
                failure::local(&error.to_string()),
                retry,
            ));
        }
    }

    fn back(&mut self) {
        if !self.cards.is_empty() {
            failure::step_back(&mut self.cards);
        } else if self.dialog.is_some() {
            self.dialog = None;
        } else if self.page == Page::Notebook {
            self.page = Page::Home;
        }
    }

    /// "From Luxembourg, Monday, December 14."
    pub(crate) fn caption(&self) -> String {
        let (_, month, day) = sky_tonight::civil(self.day);
        let weekday = WEEKDAYS[weekday_of(self.day) as usize - 1];
        let date = if day == 1 {
            tr("{weekday}, {month} 1")
        } else {
            tr("{weekday}, {month} {day}")
        };
        let date = date
            .replace("{weekday}", tr(weekday))
            .replace("{month}", tr(MONTHS[month as usize - 1]))
            .replace("{day}", &day.to_string());
        tr("From {place}, {date}.")
            .replace("{place}", &self.town)
            .replace("{date}", &date)
    }

    /// "December 9", the evening a sight was noted
    pub(crate) fn noted_on(&self, date: &str) -> String {
        let mut parts = date
            .split('-')
            .skip(1)
            .filter_map(|part| part.parse::<u32>().ok());
        match (parts.next(), parts.next()) {
            (Some(month), Some(day)) => day_name(month, day),
            _ => date.to_owned(),
        }
    }

    /// When a sight is back, in so many days: "Back in the evening sky
    /// around March." ("March 2028" in another year)
    pub(crate) fn back_in(&self, ahead: i64) -> String {
        let (year, month, _) = sky_tonight::civil(self.day);
        let (then_year, then_month, _) = sky_tonight::civil(self.day + ahead);
        let name = tr(MONTHS[then_month as usize - 1]);
        if ahead <= 10 {
            tr("Back in the evening sky in a few days.").to_owned()
        } else if (then_year, then_month) == (year, month) {
            tr("Back in the evening sky later this month.").to_owned()
        } else if then_year == year {
            fill(tr("Back in the evening sky around {}."), name)
        } else {
            let when = tr("{month} {year}")
                .replace("{month}", name)
                .replace("{year}", &then_year.to_string());
            fill(tr("Back in the evening sky around {}."), &when)
        }
    }

    fn choose_town(&mut self, at: usize) {
        let towns = sky_data::towns();
        let Some(town) = towns.search(&self.search).get(at).copied() else {
            return;
        };
        self.settings.town = Some(sky_store::Chosen {
            name: town.english().to_owned(),
            country: town.country.to_owned(),
            lat: town.lat,
            lon: town.lon,
        });
        self.save_settings(Message::Town(at));
        let (here, name) = place(&self.settings);
        self.here = here;
        self.town = name;
        self.search.clear();
        self.tonight();
    }
}

impl Application for App {
    type Executor = executor::Default;
    type Flags = Option<String>;
    type Message = Message;
    const APP_ID: &'static str = APP_ID;

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(core: Core, shown: Option<String>) -> (Self, Task<Message>) {
        let settings = sky_store::settings();
        let (here, town) = place(&settings);
        let mut views = segmented_button::Model::builder();
        for view in VIEWS {
            views = views.insert(move |tab| tab.text(view.name()).data(view));
        }
        let mut tabs = segmented_button::Model::builder();
        for tab in sky_sights::TABS {
            tabs = tabs.insert(move |entry| {
                let entry = entry.text(sky_view::tab_name(tab)).data(tab);
                if tab == Tab::MoonAndPlanets {
                    entry.activate()
                } else {
                    entry
                }
            });
        }
        let mut app = App {
            core,
            here,
            town,
            edition: edition(),
            day: 0,
            evening: Vec::new(),
            hours: Vec::new(),
            hour: 0,
            views: views.build(),
            view: View::South,
            scene: Scene::default(),
            rows: Vec::new(),
            shown: None,
            notebook: sky_store::notebook(),
            reachable: Vec::new(),
            page: Page::Home,
            tabs: tabs.build().marked(),
            tab: Tab::MoonAndPlanets,
            dialog: None,
            next: None,
            settings,
            search: String::new(),
            cards: Vec::new(),
            toasts: Toasts::new(Message::CloseToast),
        };
        app.set_view(View::South);
        app.tonight();
        if let Some(id) = shown {
            app.show(&id);
        }
        let title = match app.core.main_window_id() {
            Some(id) => app.set_window_title(tr("Tonight’s sky").to_owned(), id),
            None => Task::none(),
        };
        (app, title)
    }

    /// Escape: closes a dialog, then goes back to tonight's page
    fn on_escape(&mut self) -> Task<Message> {
        self.update(Message::Back)
    }

    fn on_close_requested(&self, id: window::Id) -> Option<Message> {
        sterenn_apps::quit_if_main(&self.core, id);
        None
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::View(entity) => {
                if let Some(view) = self.views.data::<View>(entity).copied() {
                    self.set_view(view);
                    self.redraw();
                }
            }
            Message::Hour(step) => {
                let last = self.hours.len().saturating_sub(1) as i64;
                self.hour = (self.hour as i64 + step).clamp(0, last) as usize;
                self.redraw();
            }
            Message::Show(id) => self.show(id),
            Message::Saw(id) => {
                self.saw(id);
                self.dialog = None;
            }
            // The dialog closes. The toast at the foot can put it back
            Message::Remove(id) => {
                let Some(date) = self.notebook.remove(id) else {
                    return Task::none();
                };
                self.dialog = None;
                self.save_notebook(tr("Remove"), Message::Remove(id));
                if self.cards.is_empty() {
                    let toast = self.toasts.with_undo(
                        widget::toaster::Toast::new(tr("Removed from your notebook.")),
                        move |toast| Message::Undo(toast, id, date.clone()),
                    );
                    return self.toasts.push(toast).map(cosmic::Action::App);
                }
            }
            Message::Undo(toast, id, date) => {
                self.toasts.remove(toast);
                self.notebook.insert(id.to_owned(), date.clone());
                self.save_notebook(tr("Undo"), Message::Undo(toast, id, date));
            }
            Message::CloseToast(toast) => self.toasts.remove(toast),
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
            Message::Page(page) => {
                self.page = page;
                return cosmic::iced::widget::scrollable::snap_to(
                    cosmic::iced::widget::Id::new(page_keys::PAGE),
                    cosmic::iced::widget::scrollable::RelativeOffset {
                        x: Some(0.0),
                        y: Some(0.0),
                    },
                );
            }
            Message::Tab(entity) => {
                if let Some(tab) = self.tabs.data::<Tab>(entity).copied() {
                    self.tabs.choose(entity);
                    self.tab = tab;
                }
            }
            Message::Open(id) => {
                self.dialog = Some(Dialog::Sight(id));
                let seen =
                    sky_sights::by_id(id).and_then(|sight| sky_tonight::seen(sight, &self.evening));
                self.next = match (seen, sky_sights::by_id(id)) {
                    (None, Some(sight)) => sky_tonight::next_evening(sight, &self.here, self.day),
                    _ => None,
                };
            }
            Message::Settings => {
                self.search.clear();
                self.dialog = Some(Dialog::Settings);
                return cosmic::iced::widget::operation::focus(cosmic::widget::Id::new(
                    sky_view::TOWN,
                ));
            }
            Message::Help => sterenn_apps::open_guide("docs/apps/#tonights-sky"),
            Message::Search(words) => self.search = words,
            Message::Town(at) => self.choose_town(at),
            Message::Special(on) => {
                self.settings.special = on;
                self.save_settings(Message::Special(on));
            }
            Message::Close => self.dialog = None,
            Message::Back => self.back(),
            Message::Tick => {
                if evening_day(&self.here, now()) != self.day {
                    self.tonight();
                }
            }
            Message::Keys(key) => return page_keys::scroll(key, Message::Keys),
        }
        Task::none()
    }

    fn subscription(&self) -> Subscription<Message> {
        let back = event::listen_with(|event, status, _| {
            page_keys::is_back(&event, status).then_some(Message::Back)
        });
        Subscription::batch([
            back,
            page_keys::keys().map(Message::Keys),
            // A new evening at noon, for a window left open
            cosmic::iced::time::every(Duration::from_secs(60)).map(|_| Message::Tick),
        ])
    }

    fn view(&self) -> Element<'_, Message> {
        let page = match self.page {
            Page::Home => sky_view::home(self),
            Page::Notebook => sky_view::notebook(self),
        };
        self.toasts.over(page)
    }

    fn dialog(&self) -> Option<Element<'_, Message>> {
        if let Some(card) = self.cards.first() {
            return Some(sterenn_apps::space_key::in_dialog(
                card.dialog(Message::Card),
            ));
        }
        let dialog = match self.dialog? {
            Dialog::Sight(id) => sky_view::sight_dialog(self, sky_sights::by_id(id)?),
            Dialog::Settings => Some(sky_view::settings_dialog(self)),
        };
        dialog.map(sterenn_apps::space_key::in_dialog)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As the build of the image checks (`--check`)
    #[test]
    fn every_text_is_translated() {
        assert!(checked());
    }

    #[test]
    fn editions_are_drawn() {
        for (_, constellation) in EDITIONS {
            assert!(
                sky_data::sky().figure(constellation).is_some(),
                "{constellation}"
            );
        }
        assert_eq!(date_key(20_801), "2026-12-14");
        // 2026-12-14 was a Monday
        assert_eq!(WEEKDAYS[weekday_of(20_801) as usize - 1], "weekday|Monday");
    }
}

#[cfg(test)]
mod fits_check;

#[cfg(test)]
mod fits_tests {
    use super::*;

    /// The row of every sight on the evenings of a year, seen from the north
    /// and from the south: each wording once, with room for one more line, as
    /// the wider button of the sight that is shown can push its caption
    fn a_year(app: &mut App, wrong: &mut Vec<String>) {
        let from = app.day;
        let mut met = std::collections::HashSet::new();
        app.edition = Some("UMi");
        for (lat, lon, offset) in [(49.6, 6.1, 3600), (-33.9, 151.2, 36_000)] {
            app.here = Here { lat, lon, offset };
            for day in from..from + 366 {
                app.evening = app.here.evening(day);
                let new = |sight: &&Sight| {
                    sky_tonight::seen(sight, &app.evening).is_some_and(|seen| {
                        let words = sky_view::where_and_when(app, &seen);
                        met.insert((sight.id, words.replace(char::is_numeric, "0")))
                    })
                };
                let new: Vec<_> = sky_sights::SIGHTS.iter().filter(new).collect();
                for rows in new.chunks(3) {
                    app.rows = rows.to_vec();
                    fits_check::look_first(wrong, app, (SIZE.0, SIZE.1 - 20.0), "Another evening");
                }
            }
        }
    }

    /// At the default size, in every language: each view of tonight's sky,
    /// a sight, each part of a full notebook, and Settings. Always the same
    /// evening and the same town, for the same answer whatever the computer's
    /// date and time zone: a long name, and as many lines of constellations as
    /// the notebook ever has (25 to 27 between 41 degrees north and 22 south)
    #[test]
    fn everything_fits() {
        fits_check::each_language("fits_tests::everything_fits", || {
            i18n::init(&i18n::SKY);
            let (mut app, _) = App::init(Core::default(), None);
            let town = sky_data::towns().search("Las Palmas de Gran Canaria")[0];
            app.here = Here {
                lat: town.lat,
                lon: town.lon,
                offset: 0,
            };
            app.town = town.name().to_owned();
            app.evening_of(1_798_135_200); // 2026-12-24, 18:00 UTC
            let mut wrong = Vec::new();
            let views: Vec<_> = app.views.iter().collect();
            for view in views {
                let _ = app.update(Message::View(view));
                let what = format!("Tonight ({:?})", app.view);
                fits_check::look_first(&mut wrong, &app, SIZE, &what);
            }
            for sight in sky_sights::SIGHTS {
                app.notebook
                    .insert(sight.id.to_owned(), "2026-12-01".to_owned());
            }
            let _ = app.update(Message::Open(sky_sights::SIGHTS[0].id));
            fits_check::look_first(&mut wrong, &app, SIZE, "A sight");
            app.dialog = None;
            let _ = app.update(Message::Page(Page::Notebook));
            let tabs: Vec<_> = app.tabs.iter().collect();
            for tab in tabs {
                let _ = app.update(Message::Tab(tab));
                fits_check::look(&mut wrong, &app, SIZE, &format!("Notebook ({:?})", app.tab));
            }
            let _ = app.update(Message::Settings);
            fits_check::look_first(&mut wrong, &app, SIZE, "Settings");
            app.dialog = None;
            app.notebook.clear();
            let _ = app.update(Message::Page(Page::Home));
            a_year(&mut app, &mut wrong);
            wrong
        });
    }
}

#[cfg(test)]
mod press_check;
#[cfg(test)]
mod use_check;
#[cfg(test)]
#[path = "sky_use_tests.rs"]
mod use_tests;
