// The quick menu of Control Center (`sterenn-tools --quick`, on
// Super + Alt + Space): a small window with what people do most, a search,
// and all of Control Center one click away. The same shortcut, Escape or a click
// elsewhere closes it. It opens the tools themselves (tools.rs), so they
// stay in one place. The keyboard is in the search: the arrows pick an
// entry, Enter runs it, and so does Space while nothing is typed.
//
// Typed words find the menu's own actions, then what Control Center's
// search finds (its tools, the settings inside them, the pages of COSMIC
// Settings: overview_search.rs), and last, always, the same words in the
// guide. A child's menu has its own rows (Ask for more time, Make it yours).

use crate::common::{dim_caption, fill, row_title, spawn, tool_icon};
use crate::i18n::tr;
use crate::overview::Found;
use crate::tools_start::{NAME_OPTION, apps_option};
use crate::{PARENTAL, TOUR, Tool};
use cosmic::app::{Core, Settings, Task};
use cosmic::cosmic_theme;
use cosmic::iced::core::text::{Ellipsize, EllipsizeHeightLimit};
use cosmic::iced::keyboard::{self, Key, key::Named};
use cosmic::iced::{Alignment, Event, Length, Subscription, event, window};
use cosmic::widget;
use cosmic::{Application, ApplicationExt, Apply, Element, executor, theme};

const TOOLS: &str = "/usr/libexec/sterenn-tools";
/// Locks this session and shows a login screen for another account
const SWITCH_USER: &str = "/usr/libexec/sterenn-switch-user";

pub const TEXTS: &[&str] = &[
    "Quick menu",
    "What do you want to do?",
    "Right away",
    "Take a screenshot",
    "The whole screen, a window or an area",
    "See the keyboard shortcuts",
    "Every key on one page",
    "Lock the screen",
    "Your windows stay open",
    "Switch user",
    "This session stays open",
    "Power off or restart…",
    "The computer asks you to confirm first",
    "Log out…",
    "Closes your apps and your session",
    "Sleep",
    "Ask for more time…",
    "A parent confirms with their code or password",
    "Control Center",
    "Nothing found.",
    "Shift",
    "Escape",
    "Enter",
    "{} {} to choose, {} to open",
];

/// What the menu offers
#[derive(Clone, Copy, Debug, PartialEq)]
enum Entry {
    Screenshot,
    Lock,
    SwitchUser,
    Power,
    LogOut,
    Sleep,
    Shortcuts,
    /// A child's "Ask for more time", while their session has an end
    MoreTime,
    /// A tool of Control Center, or what its search found
    Found(Found),
    /// The words typed, in the guide
    Guide,
}

/// The actions, in order, each with words that also find it (besides its
/// title, in the window's language and in English)
const ACTIONS: &[(Entry, &str)] = &[
    (
        Entry::Screenshot,
        "screenshot, screen capture, print screen, picture of the screen",
    ),
    (Entry::Lock, "lock, padlock, away"),
    (
        Entry::SwitchUser,
        "switch user, other account, another person, change account",
    ),
    (
        Entry::Power,
        "power off, shut down, turn off, restart, reboot",
    ),
    (Entry::LogOut, "log out, sign out, close the session"),
    (Entry::Sleep, "sleep, suspend, standby, pause"),
    (Entry::Shortcuts, "shortcuts, keys, keyboard"),
    (Entry::MoreTime, "more time, screen time, extra time, ask"),
];

/// The actions' words, for the translation check (tools.rs)
pub fn words() -> Vec<&'static str> {
    ACTIONS.iter().map(|(_, words)| *words).collect()
}

/// At most this many rows found, then the guide's: the window does not
/// scroll
const FOUND: usize = 7;

/// The rows before anything is typed: first what happens right away, then
/// Control Center's tools. A child gets Make it yours in place of Update
/// and Parental controls, and Ask for more time when the day has an end.
fn first_rows(child: bool, more_time: bool) -> Vec<Entry> {
    let tool = |tool| Entry::Found(Found::Tool(tool));
    if child {
        let mut rows = vec![Entry::Screenshot, Entry::Lock];
        if more_time {
            rows.push(Entry::MoreTime);
        }
        rows.extend([
            Entry::SwitchUser,
            Entry::Power,
            tool(Tool::Apps),
            tool(Tool::Look),
            tool(Tool::Help),
        ]);
        rows
    } else {
        vec![
            Entry::Screenshot,
            Entry::Lock,
            Entry::SwitchUser,
            Entry::Power,
            tool(Tool::Apps),
            tool(Tool::Update),
            tool(Tool::Parental),
            tool(Tool::Help),
        ]
    }
}

/// Whether this child's session has an end: a daily time or bedtime
fn has_an_end() -> bool {
    std::env::var("USER")
        .ok()
        .and_then(|user| sterenn_apps::parental_rules::Rules::load(&user))
        .is_some_and(|rules| rules.limit_enabled || rules.bedtime_enabled)
}

impl Entry {
    /// An action's title, caption, symbol and shortcut, in English (None:
    /// a row found, the guide's)
    fn own(
        self,
    ) -> Option<(
        &'static str,
        &'static str,
        &'static str,
        Option<&'static str>,
    )> {
        Some(match self {
            Entry::Screenshot => (
                "Take a screenshot",
                "The whole screen, a window or an area",
                "camera-photo-symbolic",
                Some("Super + Shift + S"),
            ),
            Entry::Lock => (
                "Lock the screen",
                "Your windows stay open",
                "system-lock-screen-symbolic",
                Some("Super + Escape"),
            ),
            Entry::SwitchUser => (
                "Switch user",
                "This session stays open",
                "system-users-symbolic",
                Some("Super + Ctrl + Escape"),
            ),
            Entry::Power => (
                "Power off or restart…",
                "The computer asks you to confirm first",
                "system-shutdown-symbolic",
                None,
            ),
            Entry::LogOut => (
                "Log out…",
                "Closes your apps and your session",
                "system-log-out-symbolic",
                None,
            ),
            Entry::Sleep => (
                "Sleep",
                "Your windows stay open",
                "system-suspend-symbolic",
                None,
            ),
            Entry::Shortcuts => (
                "See the keyboard shortcuts",
                "Every key on one page",
                "input-keyboard-symbolic",
                Some("Super + F1"),
            ),
            Entry::MoreTime => (
                "Ask for more time…",
                "A parent confirms with their code or password",
                "preferences-system-time-symbolic",
                None,
            ),
            Entry::Found(_) | Entry::Guide => return None,
        })
    }

    /// Its title, its caption, its symbol (a tool's own: true) and its
    /// shortcut, in the window's language
    fn texts(self, query: &str) -> (String, String, &'static str, bool, Option<&'static str>) {
        if let Some((title, caption, icon, keys)) = self.own() {
            return (tr_owned(title), tr_owned(caption), icon, true, keys);
        }
        match self {
            // (a tool says what it holds, as on its row in Control Center)
            Entry::Found(Found::Tool(tool)) => {
                let (title, _, caption) = tool.texts();
                (tr_owned(title), tr_owned(caption), tool.icon(), true, None)
            }
            Entry::Found(found) => {
                let (icon, ours, title, caption) = found.texts();
                (title.to_owned(), caption, icon, ours, None)
            }
            _ => (
                fill(tr("Search “{}” in the guide"), query.trim()),
                tr_owned("Opens the Sterenn OS guide"),
                "system-search-symbolic",
                false,
                None,
            ),
        }
    }

    fn run(self, query: &str) {
        match self {
            Entry::Screenshot => spawn("cosmic-screenshot", &[]),
            Entry::Lock => spawn("loginctl", &["lock-session"]),
            Entry::SwitchUser => spawn(SWITCH_USER, &[]),
            // COSMIC's own dialogs, as from the panel: they ask first
            Entry::Power => spawn("cosmic-osd", &["shutdown"]),
            Entry::LogOut => spawn("cosmic-osd", &["log-out"]),
            Entry::Sleep => spawn("systemctl", &["suspend"]),
            Entry::Shortcuts => spawn(TOUR, &["--shortcuts"]),
            Entry::MoreTime => spawn(PARENTAL, &["--more-time"]),
            // (an app of its own, not a page)
            Entry::Found(Found::Tool(Tool::Parental) | Found::Setting(_, Tool::Parental)) => {
                spawn(PARENTAL, &[]);
            }
            Entry::Found(Found::Tool(tool) | Found::Setting(_, tool)) => {
                spawn(TOOLS, &["--tool", tool.name()]);
            }
            Entry::Found(Found::Name) => spawn(TOOLS, &["--found", NAME_OPTION]),
            Entry::Found(Found::Apps(n)) => spawn(TOOLS, &["--found", &apps_option(n)]),
            Entry::Found(Found::Cosmic(_, page)) => spawn("cosmic-settings", &[page]),
            Entry::Guide => spawn(sterenn_apps::GUIDE, &[&crate::overview::guide_page(query)]),
        }
    }
}

fn tr_owned(text: &'static str) -> String {
    tr(text).to_owned()
}

/// The words typed, folded
fn typed(query: &str) -> Vec<String> {
    crate::i18n::fold(query)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Whether every word typed starts a word of the action: its title or its
/// own words, in the window's language or in English
fn finds(
    words: &[String],
    title: &'static str,
    own: &'static str,
    translate: &dyn Fn(&'static str) -> &'static str,
) -> bool {
    let among = crate::i18n::fold(&format!(
        "{title} {own} {} {}",
        translate(title),
        translate(own)
    ));
    let among: Vec<&str> = among
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    !words.is_empty()
        && words
            .iter()
            .all(|word| among.iter().any(|known| known.starts_with(word.as_str())))
}

/// Whether the words typed name the action: words of its title, or one of
/// its own names in full ("print screen", not "print" alone)
fn names(
    words: &[String],
    title: &'static str,
    own: &'static str,
    translate: &dyn Fn(&'static str) -> &'static str,
) -> bool {
    finds(words, title, "", translate)
        || [own, translate(own)]
            .iter()
            .flat_map(|own| own.split(','))
            .any(|name| typed(name) == words)
}

/// The rows for the words typed: the actions they name, then what Control
/// Center's search finds (`places`), then the other actions they find
fn answers(
    query: &str,
    places: Vec<Found>,
    translate: &dyn Fn(&'static str) -> &'static str,
) -> Vec<Entry> {
    let words = typed(query);
    let mut named = Vec::new();
    let mut others = Vec::new();
    for (entry, own) in ACTIONS {
        let Some((title, ..)) = entry.own() else {
            continue;
        };
        if names(&words, title, own, translate) {
            named.push(*entry);
        } else if finds(&words, title, own, translate) {
            others.push(*entry);
        }
    }
    named.extend(places.into_iter().map(Entry::Found));
    named.extend(others);
    named
}

#[derive(Clone, Debug)]
pub enum Message {
    Search(String),
    /// Up (-1) or down (1)
    Move(isize),
    /// The chosen entry (None: the one selected)
    Run(Option<usize>),
    Toolbox,
    /// Tab was pressed, then the control it reached
    Tab,
    Reached(widget::Id),
    /// The window took the keyboard: into the search
    Focused,
    /// Typed while the search did not have the keyboard
    Typed(String),
    Close,
}

pub struct App {
    core: Core,
    query: String,
    /// The selected entry among those shown
    selected: usize,
    /// Tab went to the button under them: no entry is marked
    on_button: bool,
    /// The rows before anything is typed
    first: Vec<Entry>,
}

impl App {
    /// The rows shown: without a search, the first ones. With one, its
    /// answers, then the guide
    fn shown(&self) -> Vec<Entry> {
        if self.query.trim().is_empty() {
            return self.first.clone();
        }
        let mut shown = answers(&self.query, crate::overview::search(&self.query), &tr);
        shown.retain(|entry| *entry != Entry::MoreTime || self.first.contains(entry));
        shown.truncate(FOUND);
        shown.push(Entry::Guide);
        shown
    }

    fn row<'a>(&self, entry: Entry, i: usize) -> Element<'a, Message> {
        let space_s = theme::spacing().space_s;
        let one_line = Ellipsize::End(EllipsizeHeightLimit::Lines(1));
        let (title, caption, icon, ours, keys) = entry.texts(&self.query);
        let icon = if ours {
            tool_icon(icon, 32)
        } else {
            crate::overview::plain_icon(icon)
        };
        let mut row = widget::row::with_capacity(3)
            .spacing(space_s)
            .align_y(Alignment::Center)
            .push(icon)
            .push(
                widget::column::with_capacity(2)
                    .spacing(2)
                    .push(row_title(title.clone()).ellipsize(one_line))
                    .push(dim_caption(caption.clone()).ellipsize(one_line))
                    .width(Length::Fill)
                    .clip(true),
            );
        if let Some(keys) = keys {
            row = row.push(key_combo(keys));
        }
        let selected = i == self.selected && !self.on_button;
        row.padding([0, space_s])
            .height(Length::Fill)
            .apply(widget::button::custom)
            .class(if selected {
                crate::style::tile_style(true)
            } else {
                theme::Button::MenuItem
            })
            .padding(0)
            .width(Length::Fill)
            .height(Length::Fixed(46.0))
            .id(row_id(i))
            .name(title)
            .description(caption)
            .on_press(Message::Run(Some(i)))
            .into()
    }
}

/// A key's name on screen ("Shift" is "Maj" in French)
fn key_name(name: &'static str) -> &'static str {
    match name {
        "Shift" | "Escape" => tr(name),
        _ => name,
    }
}

/// "Super + Shift + S" as keys
fn key_combo<'a>(keys: &'static str) -> Element<'a, Message> {
    let mut row = widget::row::with_capacity(5)
        .spacing(3)
        .align_y(Alignment::Center);
    for (i, key) in keys.split(" + ").enumerate() {
        if i > 0 {
            row = row.push(crate::style::between_keys("+"));
        }
        row = row.push(crate::style::keycap(key_name(key)));
    }
    row.into()
}

fn search_id() -> widget::Id {
    widget::Id::new("quick-search")
}

/// The row of an entry
fn row_id(i: usize) -> widget::Id {
    widget::Id::new(format!("entry-{i}"))
}

impl Application for App {
    type Executor = executor::Default;
    type Flags = ();
    type Message = Message;
    const APP_ID: &'static str = "io.github.sterenn_os.QuickMenu";

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(mut core: Core, _: ()) -> (Self, Task<Message>) {
        core.window.show_headerbar = false;
        let child = crate::tools_account::child();
        let mut app = App {
            core,
            query: String::new(),
            selected: 0,
            on_button: false,
            first: first_rows(child, child && has_an_end()),
        };
        let title = match app.core.main_window_id() {
            Some(id) => app.set_window_title(tr("Quick menu").to_owned(), id),
            None => Task::none(),
        };
        // (the search takes the keyboard once the window has it: Focused)
        (app, title)
    }

    fn on_escape(&mut self) -> Task<Message> {
        sterenn_apps::quit()
    }

    /// Closing the window ends the app (lib.rs, quit)
    fn on_close_requested(&self, id: window::Id) -> Option<Message> {
        sterenn_apps::quit_if_main(&self.core, id);
        None
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            // Space in the empty search runs the entry selected, as Enter.
            // Once something is typed, it is a space between two words
            Message::Search(query) => {
                if self.query.is_empty() && !query.is_empty() && query.trim().is_empty() {
                    return self.update(Message::Run(None));
                }
                self.query = query;
                self.selected = 0;
                self.on_button = false;
                Task::none()
            }
            Message::Focused => widget::text_input::focus(search_id()),
            Message::Tab => {
                sterenn_apps::page_keys::reached(|id| cosmic::Action::App(Message::Reached(id)))
            }
            // One mark in the menu: the entry Tab is on is the one selected
            Message::Reached(id) => {
                match (0..self.shown().len()).find(|i| row_id(*i) == id) {
                    Some(row) => {
                        self.selected = row;
                        self.on_button = false;
                    }
                    None => self.on_button = id != search_id(),
                }
                Task::none()
            }
            Message::Typed(text) => {
                self.query.push_str(&text);
                self.selected = 0;
                self.on_button = false;
                Task::batch([
                    widget::text_input::focus(search_id()),
                    widget::text_input::move_cursor_to_end(search_id()),
                ])
            }
            Message::Move(step) => {
                let count = self.shown().len();
                if count > 0 {
                    self.selected = self.selected.saturating_add_signed(step).min(count - 1);
                }
                self.on_button = false;
                // (from an entry Tab was on)
                widget::text_input::focus(search_id())
            }
            Message::Run(i) => {
                let shown = self.shown();
                match shown.get(i.unwrap_or(self.selected)) {
                    Some(entry) => {
                        entry.run(&self.query);
                        sterenn_apps::quit()
                    }
                    None => Task::none(),
                }
            }
            Message::Toolbox => {
                spawn(TOOLS, &[]);
                sterenn_apps::quit()
            }
            Message::Close => sterenn_apps::quit(),
        }
    }

    fn subscription(&self) -> Subscription<Message> {
        // Up and down choose. A click elsewhere closes it, like a menu.
        // Without the search (a click took it away), Enter and Space still
        // run the entry selected, unless a button has the keyboard (Tab),
        // and what is typed goes on into the search
        event::listen_with(|event, status, _window| match event {
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: Key::Named(Named::ArrowDown),
                ..
            }) => Some(Message::Move(1)),
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: Key::Named(Named::ArrowUp),
                ..
            }) => Some(Message::Move(-1)),
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: Key::Named(Named::Tab),
                ..
            }) => Some(Message::Tab),
            Event::Keyboard(keyboard::Event::KeyPressed {
                key,
                modifiers,
                repeat: false,
                ..
            }) if (key == Key::Named(Named::Enter) || sterenn_apps::space_key::is_space(&key))
                && modifiers.is_empty()
                && status == event::Status::Ignored =>
            {
                Some(Message::Run(None))
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                text: Some(text),
                modifiers,
                ..
            }) if status == event::Status::Ignored
                && !modifiers.control()
                && !modifiers.alt()
                && !modifiers.logo()
                && !text.trim().is_empty()
                && !text.chars().any(char::is_control) =>
            {
                Some(Message::Typed(text.to_string()))
            }
            Event::Window(window::Event::Focused) => Some(Message::Focused),
            Event::Window(window::Event::Unfocused) => Some(Message::Close),
            _ => None,
        })
    }

    fn view(&self) -> Element<'_, Message> {
        let cosmic_theme::Spacing {
            space_xxs,
            space_xs,
            space_s,
            space_m,
            ..
        } = theme::spacing();
        let search = widget::search_input(tr("What do you want to do?"), self.query.as_str())
            .id(search_id())
            .on_input(Message::Search)
            .on_clear(Message::Search(String::new()))
            .on_submit(|_| Message::Run(None));
        let shown = self.shown();
        let searching = !self.query.trim().is_empty();
        let mut list = widget::column::with_capacity(shown.len() + 3).spacing(space_xxs);
        // (nothing found: said, above the guide's row)
        if searching && shown == [Entry::Guide] {
            list = list.push(
                dim_caption(tr("Nothing found."))
                    .apply(widget::container)
                    .padding([space_xxs, space_s]),
            );
        }
        let mut group = None;
        for (i, entry) in shown.iter().enumerate() {
            // (the first rows in two groups, found ones as they come)
            let this = if matches!(entry, Entry::Found(_)) {
                "Control Center"
            } else {
                "Right away"
            };
            if !searching && group != Some(this) {
                group = Some(this);
                list = list.push(
                    dim_caption(tr(this))
                        .apply(widget::container)
                        .padding([space_xxs, space_s, 0, space_s]),
                );
            }
            list = list.push(self.row(*entry, i));
        }
        let hint =
            crate::overview::keys_hint(tr("{} {} to choose, {} to open"), &["↑", "↓", tr("Enter")]);
        let footer = widget::row::with_capacity(3)
            .align_y(Alignment::Center)
            .push(hint)
            .push(widget::space::horizontal().width(Length::Fill))
            .push(widget::button::standard(tr("Control Center")).on_press(Message::Toolbox));
        widget::column::with_capacity(4)
            .spacing(space_xs)
            .push(search)
            .push(list.apply(widget::scrollable).height(Length::Fill))
            .push(widget::divider::horizontal::light())
            .push(footer)
            .padding([space_m, space_m, space_s, space_m])
            .apply(Element::from)
            .apply(sterenn_apps::space_key::like_enter)
    }
}

/// The menu's size (docs/interface.md)
const SIZE: (f32, f32) = (540.0, 660.0);

/// The menu, unless it is open: then it closes
pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    if crate::toggle::close_if_open("sterenn-quick-menu", "--quick") {
        return Ok(());
    }
    let settings = Settings::default()
        .size(cosmic::iced::Size::new(SIZE.0, SIZE.1))
        .resizable(None);
    cosmic::app::run::<App>(settings, ())?;
    Ok(())
}

#[cfg(test)]
#[path = "quick_tests.rs"]
mod tests;

#[cfg(test)]
mod fits_tests {
    use super::*;
    use crate::fits_check;

    /// At its size, in every language
    #[test]
    fn everything_fits() {
        fits_check::each_language("quick::fits_tests::everything_fits", || {
            crate::i18n::init(&crate::i18n::TOOLS);
            let (app, _) = App::init(Core::default(), ());
            fits_check::unfit(&app, SIZE.0, SIZE.1)
        });
    }
}
