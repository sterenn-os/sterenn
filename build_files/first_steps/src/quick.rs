// The quick menu of Control Center (`sterenn-tools --quick`, on
// Super + Alt + Space): a small window with what people do most, a search,
// and all of Control Center one click away. The same shortcut, Escape or a click
// elsewhere closes it. It opens the tools themselves (tools.rs), so they
// stay in one place. The keyboard is in the search: the arrows pick an
// entry, Enter runs it, and so does Space while nothing is typed.

use crate::common::{dim_caption, row_title, spawn, tool_icon};
use crate::i18n::tr;
use crate::{TOUR, Tool};
use cosmic::app::{Core, Settings, Task};
use cosmic::iced::core::text::{Ellipsize, EllipsizeHeightLimit};
use cosmic::iced::keyboard::{self, Key, key::Named};
use cosmic::iced::{Alignment, Event, Length, Subscription, event, window};
use cosmic::widget::{self, text};
use cosmic::{Application, ApplicationExt, Apply, Element, executor, theme};

const TOOLS: &str = "/usr/libexec/sterenn-tools";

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
    "Open Control Center",
    "Control Center",
    "Nothing found.",
    "Shift",
    "Escape",
];

/// What the menu offers
#[derive(Clone, Copy, Debug, PartialEq)]
enum Entry {
    Screenshot,
    Shortcuts,
    Lock,
    Tool(Tool),
}

/// The entries, in order: first what happens right away, then the tools
const ENTRIES: &[Entry] = &[
    Entry::Screenshot,
    Entry::Shortcuts,
    Entry::Lock,
    Entry::Tool(Tool::Update),
    Entry::Tool(Tool::Apps),
    Entry::Tool(Tool::WebApps),
    Entry::Tool(Tool::Backup),
    Entry::Tool(Tool::Help),
];

impl Entry {
    /// Its title, its caption, its symbol and its shortcut
    fn texts(
        self,
    ) -> (
        &'static str,
        &'static str,
        &'static str,
        Option<&'static str>,
    ) {
        match self {
            Entry::Screenshot => (
                "Take a screenshot",
                "The whole screen, a window or an area",
                "camera-photo-symbolic",
                Some("Super + Shift + S"),
            ),
            Entry::Shortcuts => (
                "See the keyboard shortcuts",
                "Every key on one page",
                "input-keyboard-symbolic",
                Some("Super + F1"),
            ),
            Entry::Lock => (
                "Lock the screen",
                "Your windows stay open",
                "system-lock-screen-symbolic",
                Some("Super + Escape"),
            ),
            Entry::Tool(tool) => {
                let (title, _, caption) = tool.texts();
                (title, caption, tool.icon(), None)
            }
        }
    }

    fn run(self) {
        match self {
            Entry::Screenshot => spawn("cosmic-screenshot", &[]),
            Entry::Shortcuts => spawn(TOUR, &["--shortcuts"]),
            Entry::Lock => spawn("loginctl", &["lock-session"]),
            Entry::Tool(tool) => spawn(TOOLS, &["--tool", tool.name()]),
        }
    }
}

/// Lower case, without accents, to search
fn fold(text: &str) -> String {
    crate::overview::fold(text)
}

#[derive(Clone, Debug)]
pub enum Message {
    Search(String),
    /// Up (-1) or down (1)
    Move(isize),
    /// The chosen entry (None: the one selected)
    Run(Option<usize>),
    Toolbox,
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
}

impl App {
    /// The entries the search finds (all of them without a search)
    fn shown(&self) -> Vec<Entry> {
        let words: Vec<String> = fold(&self.query)
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        ENTRIES
            .iter()
            .copied()
            .filter(|entry| {
                let (title, caption, _, _) = entry.texts();
                let haystack = fold(&format!("{} {} {title} {caption}", tr(title), tr(caption)));
                words.iter().all(|word| haystack.contains(word.as_str()))
            })
            .collect()
    }

    fn row<'a>(&self, entry: Entry, i: usize) -> Element<'a, Message> {
        let space_s = theme::spacing().space_s;
        let one_line = Ellipsize::End(EllipsizeHeightLimit::Lines(1));
        let (title, caption, icon, keys) = entry.texts();
        let mut row = widget::row::with_capacity(3)
            .spacing(space_s)
            .align_y(Alignment::Center)
            .push(tool_icon(icon, 32))
            .push(
                widget::column::with_capacity(2)
                    .spacing(2)
                    .push(row_title(tr(title)).ellipsize(one_line))
                    .push(dim_caption(tr(caption)).ellipsize(one_line))
                    .width(Length::Fill)
                    .clip(true),
            );
        if let Some(keys) = keys {
            row = row.push(key_combo(keys));
        }
        let selected = i == self.selected;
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
            .name(tr(title))
            .description(tr(caption))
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
            row = row.push(text::caption("+"));
        }
        row = row.push(crate::style::keycap(key_name(key)));
    }
    row.into()
}

fn search_id() -> widget::Id {
    widget::Id::new("quick-search")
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
        let mut app = App {
            core,
            query: String::new(),
            selected: 0,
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
            // Space in the empty search runs the entry selected, as Enter;
            // once something is typed, it is a space between two words
            Message::Search(query) => {
                if self.query.is_empty() && !query.is_empty() && query.trim().is_empty() {
                    return self.update(Message::Run(None));
                }
                self.query = query;
                self.selected = 0;
                Task::none()
            }
            Message::Focused => widget::text_input::focus(search_id()),
            Message::Typed(text) => {
                self.query.push_str(&text);
                self.selected = 0;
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
                Task::none()
            }
            Message::Run(i) => {
                let shown = self.shown();
                match shown.get(i.unwrap_or(self.selected)) {
                    Some(entry) => {
                        entry.run();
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
        // Up and down choose; a click elsewhere closes it, like a menu.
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
        let mut list = widget::column::with_capacity(shown.len() + 2).spacing(space_xxs);
        let mut group = None;
        for (i, entry) in shown.iter().enumerate() {
            let this = if matches!(entry, Entry::Tool(_)) {
                "Control Center"
            } else {
                "Right away"
            };
            if group != Some(this) {
                group = Some(this);
                list = list.push(
                    dim_caption(tr(this))
                        .apply(widget::container)
                        .padding([space_xxs, space_s, 0, space_s]),
                );
            }
            list = list.push(self.row(*entry, i));
        }
        if shown.is_empty() {
            list = list.push(
                dim_caption(tr("Nothing found."))
                    .apply(widget::container)
                    .padding(space_s),
            );
        }
        let footer = widget::row::with_capacity(2)
            .align_y(Alignment::Center)
            .push(widget::space::horizontal().width(Length::Fill))
            .push(widget::button::standard(tr("Open Control Center")).on_press(Message::Toolbox));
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

use cosmic::cosmic_theme;

/// The menu, unless it is open: then it closes
pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    if crate::toggle::close_if_open("sterenn-quick-menu", "--quick") {
        return Ok(());
    }
    let settings = Settings::default()
        .size(cosmic::iced::Size::new(540.0, 660.0))
        .resizable(None);
    cosmic::app::run::<App>(settings, ())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shortcuts the menu shows are on the shortcuts sheet, which the
    /// image build checks against the shortcuts COSMIC really has
    /// (shortcuts.rs, `sterenn-tour --check-shortcuts`)
    #[test]
    fn shortcuts_are_on_the_sheet() {
        let sheet = include_str!("shortcuts.rs");
        let mut shown = 0;
        for entry in ENTRIES {
            if let Some(keys) = entry.texts().3 {
                assert!(
                    sheet.contains(&format!("(\"{keys}\", ")),
                    "{keys} is not on the shortcuts sheet"
                );
                shown += 1;
            }
        }
        assert_eq!(shown, 3);
    }
}
