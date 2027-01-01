//! What a person does in a window under test (use_check.rs), with the mouse
//! and the keyboard

use super::{Clicking, Person, Shown};
use cosmic::iced::keyboard::{
    self, Key, Location, Modifiers,
    key::{self, Named},
};
use cosmic::iced::mouse::Interaction;
use cosmic::iced::{Event, Point, Size, mouse, touch, window};
use std::time::{Duration, Instant};
use sterenn_apps::host::{self, Host};
use sterenn_apps::{double_click, process};

/// Where the keys are does not matter to our windows
const UNKNOWN: key::Physical = key::Physical::Unidentified(key::NativeCode::Unidentified);

impl<A: cosmic::Application> Person<A>
where
    A::Message: Send + 'static,
{
    /// Clicks on `words`, wherever it shows, further down the page too
    pub fn clicks(&mut self, words: &str) {
        let shown = self.sees(words);
        let shown = self.brings(shown, |person| person.find(words));
        self.clicks_at(shown.at.center());
    }

    /// Clicks on the `words` of the row that says `row`
    pub fn clicks_in(&mut self, row: &str, words: &str) {
        let beside = move |person: &mut Self| {
            let at = person.find(row)?.at.center().y;
            let away = |shown: &Shown| (shown.at.center().y - at).abs();
            let mut all = person.look().controls;
            all.retain(|control| control.words == words);
            all.into_iter()
                .min_by(|one, other| away(one).total_cmp(&away(other)))
        };
        self.sees(row);
        self.sees(words);
        let shown = beside(self).expect("a control in the row");
        let shown = self.brings(shown, beside);
        self.clicks_at(shown.at.center());
    }

    /// Clicks the first button of the message at the bottom of the window (its
    /// Undo). What a message says is not among the window's texts
    pub fn clicks_in_message(&mut self) {
        let controls = self.all_controls();
        let (across, height) = ((self.size.width / 12.0) as u16, self.size.height);
        let place = (1..9_u16)
            .flat_map(|up| (1..across).map(move |along| (along, up)))
            .map(|(along, up)| Point::new(f32::from(along) * 12.0, height - f32::from(up) * 10.0))
            .filter(|place| !controls.iter().any(|control| control.at.contains(*place)))
            .find(|place| self.moves_to(*place) == Interaction::Pointer)
            .expect("a message with a button");
        self.clicks_at(place);
    }

    /// Scrolls until `shown` shows
    pub(super) fn brings(
        &mut self,
        mut shown: Shown,
        find: impl Fn(&mut Self) -> Option<Shown>,
    ) -> Shown {
        for _ in 0..50 {
            let over = shown.hidden_by();
            if over == 0.0 {
                break;
            }
            self.moves_to(shown.within.unwrap_or_default().center());
            self.happens(Event::Mouse(mouse::Event::WheelScrolled {
                delta: mouse::ScrollDelta::Pixels {
                    x: 0.0,
                    y: -over - over.signum() * 24.0,
                },
            }));
            self.settles();
            let Some(moved) = find(self) else {
                break;
            };
            shown = moved;
        }
        shown
    }

    /// The window takes another size: it is tiled, or its edge is moved
    pub fn resizes(&mut self, size: Size) {
        self.size = Size::new(
            self.size.width.min(size.width),
            self.size.height.min(size.height),
        );
        self.happens(Event::Window(window::Event::Resized(self.size)));
        self.settles();
    }

    /// The person goes to another window, or comes back to this one
    pub fn is_in_front(&mut self, here: bool) {
        self.happens(Event::Window(if here {
            window::Event::Focused
        } else {
            window::Event::Unfocused
        }));
        self.settles();
    }

    /// The cross of the window, or the dock's "Quit"
    pub fn closes(&mut self) {
        self.happens(Event::Window(window::Event::Closed));
        self.settles();
    }

    /// Closes the window, which leaves something that still runs: what
    /// sterenn-notify is given to wait for (after_close.rs)
    pub fn leaves_running(mut self, host: &Host) -> String {
        let says =
            r#"echo "$STERENN_LEFT_RUNNING" >"$ROOT/left.new"; mv "$ROOT/left.new" "$ROOT/left""#;
        super::gives(host, "sterenn-notify", says);
        self.closes();
        assert!(self.left());
        let left = host.path("/left");
        host::wait_for("the end is waited for", || left.exists());
        let said = std::fs::read_to_string(&left).expect("what is left");
        std::fs::remove_file(left).expect("its file");
        said
    }

    /// The pixels of some controls of `all_controls`, as they are drawn
    pub fn drawn(&mut self, which: impl Fn(&Shown) -> bool) -> Vec<[u8; 4]> {
        let mut all = self.all_controls();
        all.retain(|control| which(control));
        let line = self.size.width as usize;
        let place = |at: usize| Point::new((at % line) as f32, (at / line) as f32);
        let pixels = self.pixels();
        let pixels = pixels.as_chunks().0.iter().enumerate();
        let theirs = pixels.filter(|(at, _)| all.iter().any(|it| it.at.contains(place(*at))));
        theirs.map(|(_, pixel)| *pixel).collect()
    }

    pub fn pointer(&self) -> Point {
        self.pointer
    }

    pub fn moves_to(&mut self, place: Point) -> Interaction {
        self.pointer = place;
        self.happens(Event::Mouse(mouse::Event::CursorMoved { position: place }))
    }

    /// (long after the click before)
    pub fn clicks_at(&mut self, place: Point) {
        double_click::is_over();
        if self.clicking != Clicking::Once {
            process::set_click_time(Some(Instant::now()));
        }
        self.moves_to(place);
        self.settles();
        let left = mouse::Button::Left;
        self.happens(Event::Mouse(mouse::Event::ButtonPressed(left)));
        self.settles();
        self.happens(Event::Mouse(mouse::Event::ButtonReleased(left)));
        if self.clicking == Clicking::TwiceSoon {
            self.settles();
        }
        if self.clicking != Clicking::Once {
            self.happens(Event::Mouse(mouse::Event::ButtonPressed(left)));
            self.happens(Event::Mouse(mouse::Event::ButtonReleased(left)));
        }
        self.settles();
    }

    /// Clicks at each place, `gap` thousandths of a second apart, the window
    /// answering in between
    pub fn clicks_fast(&mut self, places: &[Point], gap: u64) {
        let start = Instant::now();
        for (nth, place) in (0..).zip(places) {
            process::set_click_time(Some(start + Duration::from_millis(gap * nth)));
            self.moves_to(*place);
            self.settles();
            let left = mouse::Button::Left;
            self.happens(Event::Mouse(mouse::Event::ButtonPressed(left)));
            self.settles();
            self.happens(Event::Mouse(mouse::Event::ButtonReleased(left)));
            self.settles();
        }
        double_click::is_over();
    }

    /// A finger taps there, and leaves
    pub fn taps(&mut self, position: Point) {
        let id = touch::Finger(1);
        double_click::is_over();
        self.pointer = position;
        self.happens(Event::Touch(touch::Event::FingerPressed { id, position }));
        self.happens(Event::Touch(touch::Event::FingerLifted { id, position }));
        self.settles();
    }

    /// A finger flicks the page up `times` times from the same place, `gap`
    /// thousandths of a second apart
    pub fn flicks(&mut self, from: Point, times: u64, gap: u64) {
        let (start, id) = (Instant::now(), touch::Finger(1));
        for nth in 0..times {
            process::set_click_time(Some(start + Duration::from_millis(gap * nth)));
            let mut position = from;
            self.pointer = position;
            self.happens(Event::Touch(touch::Event::FingerPressed { id, position }));
            for _ in 0..7 {
                position.y -= 12.0;
                self.pointer = position;
                self.happens(Event::Touch(touch::Event::FingerMoved { id, position }));
            }
            self.happens(Event::Touch(touch::Event::FingerLifted { id, position }));
            self.settles();
        }
        double_click::is_over();
    }

    /// Clicks in the first field of the window (its search)
    pub fn clicks_field(&mut self) {
        let field = self.look().controls.into_iter().find(|it| it.field);
        self.clicks_at(field.expect("a field").at.center());
    }

    /// Clicks in the field whose label is `label` (over it, or before it),
    /// then types `words`
    pub fn fills(&mut self, label: &str, words: &str) {
        let label = self.sees(label).at;
        let away = |field: &Shown| {
            let (x, y) = (field.at.x - label.x, field.at.y + field.at.height - label.y);
            if x < -1.0 || y < 0.0 {
                f32::MAX
            } else {
                x + 10.0 * y
            }
        };
        let field = self
            .look()
            .controls
            .into_iter()
            .filter(|control| control.field)
            .min_by(|one, other| away(one).total_cmp(&away(other)))
            .expect("a field");
        self.clicks_at(field.at.center());
        self.types(words);
    }

    /// Types `words`, one key after the other
    pub fn types(&mut self, words: &str) {
        for letter in words.chars() {
            let text = letter.to_string();
            let key = Key::Character(text.as_str().into());
            self.key(key, Modifiers::empty(), Some(&text));
        }
    }

    /// A shortcut, such as Ctrl + Z
    pub fn presses_letter(&mut self, modifiers: Modifiers, letter: &str) {
        self.key(Key::Character(letter.into()), modifiers, None);
    }

    /// Enter held down until the keyboard repeats it
    pub fn holds_enter(&mut self) {
        let enter = Key::Named(Named::Enter);
        self.key_down(&enter, Modifiers::empty(), Some("\r"), false);
        for _ in 0..5 {
            self.key_down(&enter, Modifiers::empty(), Some("\r"), true);
        }
        self.key_up(enter, Modifiers::empty());
    }

    pub fn presses(&mut self, key: Named) {
        self.presses_with(Modifiers::empty(), key);
    }

    pub fn presses_with(&mut self, modifiers: Modifiers, key: Named) {
        let text = match key {
            Named::Enter => Some("\r"),
            Named::Tab => Some("\t"),
            Named::Escape => Some("\u{1b}"),
            Named::Backspace => Some("\u{8}"),
            _ => None,
        };
        self.key(Key::Named(key), modifiers, text);
    }

    fn key(&mut self, key: Key, modifiers: Modifiers, text: Option<&str>) {
        self.key_down(&key, modifiers, text, false);
        self.key_up(key, modifiers);
    }

    fn key_down(&mut self, key: &Key, modifiers: Modifiers, text: Option<&str>, repeat: bool) {
        self.happens(Event::Keyboard(keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key.clone(),
            physical_key: UNKNOWN,
            location: Location::Standard,
            modifiers,
            text: text.map(Into::into),
            repeat,
        }));
        self.settles();
    }

    fn key_up(&mut self, key: Key, modifiers: Modifiers) {
        self.happens(Event::Keyboard(keyboard::Event::KeyReleased {
            key: key.clone(),
            modified_key: key,
            physical_key: UNKNOWN,
            location: Location::Standard,
            modifiers,
        }));
        self.settles();
    }
}
