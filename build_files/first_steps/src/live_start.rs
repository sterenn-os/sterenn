// The live session's language screen: the language and the keyboard,
// chosen before the desktop starts (sterenn-tour --live-start, the only
// window of a compositor of its own, iso_files/live/sterenn-live-start.sh),
// or later from the welcome tour (--live-start --window). Its texts follow
// the language picked, from the tour's catalog (i18n::tr_in).

use super::*;
use crate::i18n::{self, tr_in};
use cosmic::iced::ContentFit;
use live_locale::{Layout, Speech};

/// Beyond this many languages, the list scrolls under a search field
const LIST_ROOM: usize = 10;
/// A row of the list, and the rows shown before it scrolls
const ROW: f32 = 38.0;
const ROWS_SHOWN: f32 = 7.0;
const CARD_WIDTH: f32 = 720.0;
/// The window opened from the tour: the card and its margins
pub(super) const WINDOW_SIZE: (f32, f32) = (760.0, 760.0);
/// How long the screen waits for the country found from the network
const COUNTRY_WAIT: Duration = Duration::from_secs(5);

pub(super) const TEXTS: &[&str] = &[
    "Choose your language",
    "Language and keyboard",
    "Keyboard",
    "Type here to try your keyboard",
    "Search for a language",
    "Search for a keyboard",
    "Continue",
    "Cancel",
    "Screen reader",
    "Restart the trial session in this language?",
    "Open windows close. Apps you added stay.",
    "Restart",
];

#[derive(Clone, Debug)]
pub(super) enum Message {
    /// The window is there
    Opened(cosmic::iced::window::Id),
    Language(usize),
    /// Up (-1) or Down (1) in the list, when nothing else takes the arrows
    Arrow(isize),
    /// Page Up, Tab... move the card on a screen too short for it
    Keys(sterenn_apps::page_keys::PageKey),
    /// The keyboard layouts' list, opened or closed
    Layouts(bool),
    Layout(Layout),
    Test(String),
    Query(String),
    KeyboardQuery(String),
    /// Every half second at first: the country, once the network found it
    Tick,
    /// Continue, or Enter when nothing else takes it
    Continue,
    Cancel,
    /// The new language is kept and the session restarts in it
    Restart,
    CloseAsk,
    Accessibility(bool),
    Display(bool),
    DisplayState(Option<bool>),
    DisplayDone(bool, Result<(), String>),
    /// A keyboard layout typed with from now on, or why not
    Typed(Layout, Result<(), String>),
    Reader(bool),
    /// What Continue changed: the screen closes. The error of a restart
    Done(Result<(), String>),
    Card(CardMessage),
}

pub(super) struct LanguageScreen {
    core: Core,
    /// Opened from the tour, in a window of the desktop
    window: bool,
    speeches: Vec<Speech>,
    chosen: usize,
    layout: Layout,
    /// What the session had when the window opened: kept on Cancel
    before: (&'static str, Option<Layout>),
    country: Option<String>,
    /// A language or a layout was picked: the country no longer decides
    touched: bool,
    opened: std::time::Instant,
    test: String,
    query: String,
    keyboard_query: String,
    /// The keyboard layouts' list is open
    layouts: bool,
    accessibility: bool,
    display: Option<bool>,
    reader: bool,
    /// The screen reader started for this screen, before the desktop's
    orca: Option<std::process::Child>,
    asking: bool,
    busy: bool,
    cards: Vec<Card<Message>>,
    wallpaper: Option<widget::image::Handle>,
    pub(super) logo: Option<widget::svg::Handle>,
}

/// The ScreenReaderEnabled flag of the accessibility bus, which COSMIC's
/// session follows: it starts the screen reader with the desktop
fn reader_flag(on: Option<bool>) -> Result<bool, String> {
    let (verb, value) = match on {
        Some(on) => ("set-property", vec!["b".to_owned(), on.to_string()]),
        None => ("get-property", Vec::new()),
    };
    let output = std::process::Command::new("busctl")
        .args(["--user", verb, "org.a11y.Bus", "/org/a11y/bus"])
        .args(["org.a11y.Status", "ScreenReaderEnabled"])
        .args(value)
        .output()
        .map_err(|error| format!("busctl: {error}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
    }
    let said = String::from_utf8_lossy(&output.stdout);
    Ok(on.unwrap_or_else(|| said.trim() == "b true"))
}

/// A long list under its search field, a few rows shown at a time
fn searchable<'a>(
    search: widget::TextInput<'a, Message>,
    list: Element<'a, Message>,
) -> Element<'a, Message> {
    widget::column::with_capacity(2)
        .spacing(theme::spacing().space_s)
        .push(search.width(Length::Fill))
        .push(widget::scrollable(list).height(Length::Fixed(ROWS_SHOWN * ROW + 6.0)))
        .into()
}

/// The card in the middle of the screen, scrolled on a screen too short
/// for it (1280 x 720)
fn centered<'a>(card: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    let card = widget::container(card).center_x(Length::Fill);
    widget::container(widget::scrollable(card).height(Length::Shrink))
        .center(Length::Fill)
        .into()
}

/// A symbol on an accent disc in front of a row, as in the tour
fn disc<'a>(symbol: &'static str) -> Element<'a, Message> {
    widget::container(style::icon_disc(symbol, 32))
        .center_x(40)
        .into()
}

impl LanguageScreen {
    fn code(&self) -> &'static str {
        self.speeches[self.chosen].code
    }

    fn t(&self, text: &'static str) -> &'static str {
        tr_in(self.code(), text)
    }

    /// Picks a language: its layout, where the person is, typed with at once
    fn pick(&mut self, chosen: usize) -> Task<Message> {
        self.chosen = chosen;
        self.layout = live_locale::layout_for(self.code(), self.country.as_deref());
        self.type_now()
    }

    fn type_now(&mut self) -> Task<Message> {
        let layout = self.layout;
        let typed = cosmic::iced::Task::future(async move {
            let done = tokio::task::spawn_blocking(move || live_locale::type_with(layout))
                .await
                .unwrap_or_else(|error| Err(error.to_string()));
            cosmic::Action::App(Message::Typed(layout, done))
        });
        typed.chain(self.retitle())
    }

    fn retitle(&mut self) -> Task<Message> {
        match self.core.main_window_id() {
            Some(id) => self.set_window_title(self.t("Language and keyboard").to_owned(), id),
            None => Task::none(),
        }
    }

    /// The languages the list shows: all of them, or those the search finds
    fn shown(&self) -> Vec<usize> {
        let query = i18n::fold(self.query.trim());
        (0..self.speeches.len())
            .filter(|&i| query.is_empty() || i18n::fold(self.speeches[i].name).contains(&query))
            .collect()
    }

    /// Keeps what was chosen, then ends: the desktop starts (or goes on)
    fn finish(&mut self, restart: bool) -> Task<Message> {
        self.busy = true;
        let (code, layout, country) = (self.code(), self.layout, self.country.clone());
        let new_language = !self.window || code != self.before.0;
        cosmic::iced::Task::future(async move {
            let done = tokio::task::spawn_blocking(move || {
                // (said on the error output: the desktop starts all the same)
                let _ = live_locale::type_with(layout);
                // (for the installer: the session itself does not need it)
                let _ = live_locale::keep_layout(layout);
                if new_language {
                    let available = live_locale::available_locales();
                    let locale = live_locale::locale(code, country.as_deref(), layout, &available);
                    let kept = live_locale::keep_language(&locale);
                    // (a session that would start again as it was: said first)
                    if restart {
                        kept?;
                    }
                }
                if restart {
                    live_locale::restart_session()?;
                }
                Ok(())
            })
            .await
            .unwrap_or(Ok(()));
            cosmic::Action::App(Message::Done(done))
        })
    }

    /// Says what did not work, in the language shown
    fn failed(&mut self, title: &'static str, error: &str, retry: Message) {
        let card = i18n::speaking(self.code(), || {
            Card::new(tr(title), failure::local(error), retry)
        });
        self.cards.push(card);
    }

    fn leave(&mut self) -> ! {
        if let Some(mut orca) = self.orca.take() {
            let _ = orca.kill();
        }
        sterenn_apps::quit()
    }

    fn language_list(&self) -> Element<'_, Message> {
        let rows = self.shown().into_iter().map(|i| {
            let speech = self.speeches[i];
            (speech.name, i == self.chosen, Message::Language(i))
        });
        let list = self.pick_list(rows.collect());
        if self.speeches.len() <= LIST_ROOM {
            return list;
        }
        let search = widget::search_input(self.t("Search for a language"), &self.query)
            .on_input(Message::Query)
            .on_clear(Message::Query(String::new()));
        searchable(search, list)
    }

    /// The keyboards: the language's own first, then every other one
    fn keyboard_list(&self) -> Element<'_, Message> {
        let code = self.code();
        let all = live_locale::all_layouts(code);
        let query = i18n::fold(self.keyboard_query.trim());
        let rows = all
            .iter()
            .map(|layout| (tr_in(code, layout.name), *layout))
            .filter(|(name, _)| query.is_empty() || i18n::fold(name).contains(&query))
            .map(|(name, layout)| (name, layout.same(self.layout), Message::Layout(layout)));
        let list = self.pick_list(rows.collect());
        if all.len() <= LIST_ROOM {
            return list;
        }
        let search = widget::search_input(self.t("Search for a keyboard"), &self.keyboard_query)
            .on_input(Message::KeyboardQuery)
            .on_clear(Message::KeyboardQuery(String::new()));
        searchable(search, list)
    }

    /// Rows to pick one of, the one picked lit as a picked tile
    fn pick_list<'a>(&self, rows: Vec<(&'a str, bool, Message)>) -> Element<'a, Message> {
        let space_m = theme::spacing().space_m;
        let last = rows.len().saturating_sub(1);
        let mut list = widget::list_column().list_item_padding(0);
        for (n, (label, chosen, pick)) in rows.into_iter().enumerate() {
            let content = widget::row::with_capacity(1)
                .align_y(Alignment::Center)
                .height(Length::Fill)
                .padding([0, space_m])
                .push(text::body(label).width(Length::Fill));
            let corner = |at: bool| if at { 8.0 } else { 0.0 };
            let corners = [
                corner(n == 0),
                corner(n == 0),
                corner(n == last),
                corner(n == last),
            ];
            let name = if chosen {
                i18n::fill(self.t("{}, current choice"), label)
            } else {
                label.to_owned()
            };
            list = list.add(
                widget::button::custom(content)
                    .class(if chosen {
                        style::tile_style(true)
                    } else {
                        style::card_row(corners)
                    })
                    .width(Length::Fill)
                    .height(ROW)
                    .name(name)
                    .on_press(pick),
            );
        }
        list.into()
    }

    fn card(&self) -> Element<'_, Message> {
        let cosmic_theme::Spacing {
            space_xxs,
            space_s,
            space_l,
            ..
        } = theme::spacing();
        let keyboard = settings::item_row(vec![
            disc("input-keyboard-symbolic"),
            text::heading(self.t("Keyboard")).width(Length::Fill).into(),
            widget::button::standard(self.t(self.layout.name))
                .trailing_icon(style::symbol_handle("pan-down-symbolic", 0))
                .on_press(Message::Layouts(true))
                .into(),
        ])
        .spacing(space_s);
        let test = style::text_field(self.t("Type here to try your keyboard"), &self.test)
            .on_input(Message::Test)
            .width(Length::Fill);
        let keyboard = settings::section()
            .add(keyboard)
            .add(settings::item_row(vec![
                widget::container(test)
                    .padding([4, 0])
                    .width(Length::Fill)
                    .into(),
            ]));
        let (left, right) = if self.window {
            (
                widget::button::standard(self.t("Cancel")).on_press(Message::Cancel),
                self.t("Continue"),
            )
        } else {
            (
                widget::button::standard(self.t("Accessibility"))
                    .leading_icon(
                        widget::icon::from_name("preferences-desktop-accessibility-symbolic")
                            .size(16),
                    )
                    .on_press(Message::Accessibility(true)),
                self.t("Continue"),
            )
        };
        let buttons = widget::row::with_capacity(3)
            .align_y(Alignment::Center)
            .push(left)
            .push(widget::space::horizontal())
            .push(
                widget::button::suggested(right)
                    .on_press_maybe((!self.busy).then_some(Message::Continue)),
            );
        let logo: Element<'_, Message> = match &self.logo {
            Some(logo) => widget::svg(logo.clone()).width(44).height(44).into(),
            None => widget::space::vertical().height(Length::Shrink).into(),
        };
        widget::column::with_capacity(6)
            .spacing(space_s + 4)
            .align_x(Alignment::Center)
            .push(logo)
            .push(
                text::title2(self.t("Choose your language"))
                    .center()
                    .width(Length::Fill),
            )
            .push(self.language_list())
            .push(keyboard)
            .push(widget::space::vertical().height(space_xxs))
            .push(buttons)
            .width(Length::Fixed(CARD_WIDTH))
            .padding(space_l)
            .into()
    }
}

impl Application for LanguageScreen {
    type Executor = executor::Default;
    /// Opened from the tour, in a window
    type Flags = bool;
    type Message = Message;
    const APP_ID: &'static str = LiveTour::APP_ID;

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(mut core: Core, window: bool) -> (Self, Task<Message>) {
        core.window.show_headerbar = false;
        core.window.show_close = false;
        core.window.show_maximize = false;
        core.window.show_minimize = false;
        if !window {
            // (the wallpaper goes to the edge of the screen)
            core.window.border_padding = Some(0);
        }
        let speeches = live_locale::speeches();
        let current = live_locale::current();
        let country = live_locale::country();
        // Before the desktop: the country's language when it is known,
        // English otherwise. From the tour: what the session has.
        let code = if window {
            current.code
        } else {
            country.as_deref().map_or("en", live_locale::language_of)
        };
        let chosen = speeches
            .iter()
            .position(|speech| speech.code == code)
            .unwrap_or_default();
        let layout = match current.layout {
            Some(layout) if window => layout,
            _ => live_locale::layout_for(code, country.as_deref()),
        };
        let mut screen = LanguageScreen {
            core,
            window,
            speeches,
            chosen,
            layout,
            before: (current.code, current.layout),
            country,
            touched: false,
            opened: std::time::Instant::now(),
            test: String::new(),
            query: String::new(),
            keyboard_query: String::new(),
            layouts: false,
            accessibility: false,
            display: None,
            reader: false,
            orca: None,
            asking: false,
            busy: false,
            cards: Vec::new(),
            wallpaper: (!window)
                .then(system::current_wallpaper)
                .flatten()
                .filter(|path| path.is_file())
                .map(widget::image::Handle::from_path),
            logo: Path::new(LOGO)
                .exists()
                .then(|| widget::svg::Handle::from_path(LOGO)),
        };
        let mut tasks = vec![
            screen.retitle(),
            cosmic::iced::Task::future(async {
                let state = tokio::task::spawn_blocking(display_size::state)
                    .await
                    .ok()
                    .flatten();
                cosmic::Action::App(Message::DisplayState(state))
            }),
        ];
        if !window {
            tasks.push(screen.type_now());
        }
        (screen, Task::batch(tasks))
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            // The only window of its compositor: the whole screen (asked for
            // before the window is there, the toolkit forgets it)
            Message::Opened(id) => {
                return cosmic::iced::window::set_mode(id, cosmic::iced::window::Mode::Fullscreen);
            }
            Message::Language(chosen) => {
                self.touched = true;
                return self.pick(chosen);
            }
            Message::Keys(key) => return sterenn_apps::page_keys::scroll(key, Message::Keys),
            // (not under a dialog)
            Message::Arrow(_)
                if self.accessibility || self.asking || self.layouts || !self.cards.is_empty() => {}
            Message::Arrow(step) => {
                let shown = self.shown();
                let at = shown.iter().position(|&i| i == self.chosen);
                let next = match at {
                    Some(at) => at.checked_add_signed(step).filter(|n| *n < shown.len()),
                    None => (!shown.is_empty()).then_some(0),
                };
                if let Some(next) = next {
                    self.touched = true;
                    return self.pick(shown[next]);
                }
            }
            Message::Layouts(open) => {
                self.layouts = open;
                self.keyboard_query.clear();
            }
            Message::Layout(layout) => {
                self.layouts = false;
                self.touched = true;
                self.layout = layout;
                return self.type_now();
            }
            Message::Test(test) => self.test = test,
            Message::Query(query) => self.query = query,
            Message::KeyboardQuery(query) => self.keyboard_query = query,
            Message::Tick => {
                if let Some(country) = live_locale::country() {
                    self.country = Some(country.clone());
                    if !self.touched {
                        let code = live_locale::language_of(&country);
                        if let Some(chosen) = self.speeches.iter().position(|s| s.code == code) {
                            return self.pick(chosen);
                        }
                    }
                }
            }
            Message::Continue if self.busy || !self.cards.is_empty() => {}
            Message::Continue if self.layouts => self.layouts = false,
            Message::Continue if self.asking => return self.update(Message::Restart),
            Message::Continue => {
                // From the tour, a new language needs the session restarted:
                // asked first
                if self.window && self.code() != self.before.0 {
                    self.asking = true;
                } else {
                    return self.finish(false);
                }
            }
            Message::Restart => {
                self.asking = false;
                return self.finish(true);
            }
            Message::CloseAsk => self.asking = false,
            Message::Cancel => {
                // The keyboard tried, put back
                if let (Some(before), true) = (self.before.1, self.window) {
                    let _ = live_locale::type_with(before);
                }
                self.leave();
            }
            Message::Done(Ok(())) => self.leave(),
            Message::Done(Err(error)) => {
                self.busy = false;
                let retry = Message::Restart;
                self.failed("Restart", &error, retry);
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
            Message::Accessibility(open) => {
                self.accessibility = open;
                if open {
                    self.reader = reader_flag(None).unwrap_or(false);
                }
            }
            Message::Display(large) => {
                return cosmic::iced::Task::future(async move {
                    let done = tokio::task::spawn_blocking(move || display_size::set(large))
                        .await
                        .unwrap_or_else(|error| Err(error.to_string()));
                    cosmic::Action::App(Message::DisplayDone(large, done))
                });
            }
            Message::DisplayState(state) => self.display = state,
            Message::DisplayDone(large, Ok(())) => self.display = Some(large),
            Message::DisplayDone(large, Err(error)) => {
                let retry = Message::Display(large);
                self.failed("Display", &error, retry);
            }
            Message::Typed(_, Ok(())) => {}
            Message::Typed(layout, Err(error)) => {
                let retry = Message::Layout(layout);
                self.failed("Keyboard", &error, retry);
            }
            Message::Reader(on) => {
                let mut done = reader_flag(Some(on)).map(drop);
                // Before the desktop, COSMIC's session is not there yet to
                // start it: this screen does, until it closes
                if !self.window {
                    if on && self.orca.is_none() {
                        let orca = std::process::Command::new("orca").arg("--replace").spawn();
                        done = orca
                            .map(|orca| self.orca = Some(orca))
                            .map_err(|error| format!("orca: {error}"));
                    } else if !on && let Some(mut orca) = self.orca.take() {
                        let _ = orca.kill();
                        let _ = orca.wait();
                        done = Ok(());
                    }
                }
                match done {
                    Ok(()) => self.reader = on,
                    Err(error) => {
                        let retry = Message::Reader(on);
                        self.failed("Screen reader", &error, retry);
                    }
                }
            }
        }
        Task::none()
    }

    fn dialog(&self) -> Option<Element<'_, Message>> {
        if let Some(card) = self.cards.first() {
            let dialog = i18n::speaking(self.code(), || card.dialog(Message::Card));
            return Some(space_key::in_dialog(dialog));
        }
        if self.asking {
            let dialog = widget::dialog()
                .title(self.t("Restart the trial session in this language?"))
                .body(self.t("Open windows close. Apps you added stay."))
                .primary_action(
                    widget::button::suggested(self.t("Restart")).on_press(Message::Restart),
                )
                .secondary_action(
                    widget::button::standard(self.t("Cancel")).on_press(Message::CloseAsk),
                );
            return Some(space_key::in_dialog_with(
                dialog.into(),
                Some(Message::Continue),
            ));
        }
        if self.layouts {
            let dialog = widget::dialog()
                .title(self.t("Keyboard"))
                .control(self.keyboard_list())
                .secondary_action(
                    widget::button::standard(self.t("Cancel")).on_press(Message::Layouts(false)),
                );
            return Some(space_key::in_dialog_with(
                dialog.into(),
                Some(Message::Continue),
            ));
        }
        if !self.accessibility {
            return None;
        }
        let space_s = theme::spacing().space_s;
        let mut rows = settings::section();
        if let Some(large) = self.display {
            rows = rows.add(
                settings::item_row(vec![
                    disc("video-display-symbolic"),
                    text::heading(self.t("Display")).width(Length::Fill).into(),
                    style::choice([self.t("Normal"), self.t("Large")], large, Message::Display),
                ])
                .spacing(space_s),
            );
        }
        let reader = settings::item_row(vec![
            disc("audio-speakers-symbolic"),
            text::heading(self.t("Screen reader"))
                .width(Length::Fill)
                .into(),
            widget::toggler(self.reader)
                .on_toggle(Message::Reader)
                .into(),
        ])
        .spacing(space_s);
        rows = rows.add(style::switch_row(
            reader,
            self.t("Screen reader"),
            Some(Message::Reader(!self.reader)),
        ));
        let dialog = widget::dialog()
            .title(self.t("Accessibility"))
            .control(rows)
            .primary_action(
                widget::button::suggested(self.t("Close")).on_press(Message::Accessibility(false)),
            );
        Some(space_key::in_dialog_with(
            dialog.into(),
            Some(Message::Accessibility(false)),
        ))
    }

    fn on_escape(&mut self) -> Task<Message> {
        if !self.cards.is_empty() {
            failure::step_back(&mut self.cards);
        } else if self.asking {
            self.asking = false;
        } else if self.layouts {
            self.layouts = false;
        } else if self.accessibility {
            self.accessibility = false;
        } else if self.window {
            return self.update(Message::Cancel);
        }
        Task::none()
    }

    fn on_close_requested(&self, id: cosmic::iced::window::Id) -> Option<Message> {
        self.core.main_window_is(id).then_some(Message::Cancel)
    }

    fn subscription(&self) -> Subscription<Message> {
        let keys = event::listen_with(|event, status, _window| match event {
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: Key::Named(named),
                modifiers,
                repeat,
                ..
            }) if modifiers.is_empty() && status == event::Status::Ignored => match named {
                Named::ArrowUp => Some(Message::Arrow(-1)),
                Named::ArrowDown => Some(Message::Arrow(1)),
                Named::Enter if !repeat => Some(Message::Continue),
                _ => None,
            },
            _ => None,
        });
        // Before the desktop, the country can come a moment after the
        // screen: it then picks the language, unless the person did
        let waiting = !self.window
            && !self.touched
            && self.country.is_none()
            && self.opened.elapsed() < COUNTRY_WAIT;
        let mut all = vec![keys, sterenn_apps::page_keys::keys().map(Message::Keys)];
        if !self.window {
            all.push(cosmic::iced::window::open_events().map(Message::Opened));
        }
        if waiting {
            all.push(cosmic::iced::time::every(Duration::from_millis(500)).map(|_| Message::Tick));
        }
        Subscription::batch(all)
    }

    fn view(&self) -> Element<'_, Message> {
        let card = self.card();
        let page: Element<'_, Message> = if self.window {
            centered(card)
        } else {
            // Over the wallpaper, a card of the theme's colors
            let card = widget::container(card).class(theme::Container::custom(|theme| {
                let cosmic = theme.cosmic();
                let mut background = cosmic.bg_color();
                background.alpha = 0.92;
                let mut border = cosmic.accent.base;
                border.alpha = 0.55;
                cosmic::iced::widget::container::Style {
                    background: Some(cosmic::iced::Color::from(background).into()),
                    border: cosmic::iced::Border {
                        radius: cosmic.corner_radii.radius_m.into(),
                        width: 1.0,
                        color: border.into(),
                    },
                    ..Default::default()
                }
            }));
            let centered = centered(card);
            match &self.wallpaper {
                Some(wallpaper) => cosmic::iced::widget::stack![
                    widget::image(wallpaper.clone())
                        .content_fit(ContentFit::Cover)
                        .width(Length::Fill)
                        .height(Length::Fill),
                    centered
                ]
                .into(),
                None => centered,
            }
        };
        space_key::like_enter(page)
    }
}
