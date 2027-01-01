// A double click does what a click does. The second click of people used to
// double-click fell on what the first one had brought under the pointer (a
// keyboard chosen in a list, then the language behind it, the next row of a
// list once the first one is gone), or closed the menu it had opened. Each
// window's page, dialog and menu look here before a press (space_key.rs). A
// program is started once too (process.rs). A click meant for what the page
// has just replaced by itself is left out the same way.

use cosmic::iced::core::widget::operation::{Focusable, Scrollable, TextInput};
use cosmic::iced::core::widget::{Id, Operation};
use cosmic::iced::core::{Event, Point, Rectangle, Vector, keyboard, mouse, touch};
use std::cell::{Cell, RefCell};
use std::time::Instant;
use sterenn_core::process::{self, DOUBLE_CLICK as TIME, click_time};

/// The two presses of a double click are closer than this
const DISTANCE: f32 = 6.0;

/// A press of the mouse
#[derive(Clone, Debug)]
struct Press {
    at: Instant,
    place: Point,
    /// What it fell on, as each part of the window says in turn
    on: On,
    /// The button is still down
    down: bool,
    /// The pointer or the page went away since, or a key was pressed
    moved: bool,
    /// Nothing takes it: the second press of a double click, or one that was
    /// for what the page has just replaced
    left_out: bool,
    /// The press that a double click started with, if it was that close:
    /// when, and what it fell on (nothing, if it was left out)
    first: Option<(Instant, On)>,
}

/// What a press falls on
#[derive(Clone, Debug, Default)]
struct On {
    control: Option<Control>,
    /// A menu or a list was open over the page
    menu: bool,
}

/// A control, as it looks to the person: its place and its words
#[derive(Clone, Debug)]
struct Control {
    at: Rectangle,
    words: String,
    /// A field: a double click there picks a word
    field: bool,
    /// In what scrolls: the page's content, not the buttons around it
    scrolls: bool,
    /// How many like it there are: one less, and the next row of the list
    /// took its place
    alike: usize,
}

impl Control {
    /// The same one, that may have moved a little: a picture has no words,
    /// its button is known by its place
    fn is(&self, later: &Control) -> bool {
        let place = self.at.position().distance(later.at.position());
        self.words == later.words
            && later.alike >= self.alike
            && (!self.words.is_empty() || place < DISTANCE && same_size(self.at, later.at))
    }
}

fn same_size(one: Rectangle, two: Rectangle) -> bool {
    (one.width - two.width).abs() < 1.0 && (one.height - two.height).abs() < 1.0
}

thread_local! {
    static PRESS: RefCell<Option<Press>> = const { RefCell::new(None) };
    /// When the page's content last came in place of something else
    static CAME: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// The page's content comes now, in place of something that any press ends:
/// a click on it this soon is left out
pub fn content_came() {
    CAME.set(Some(click_time()));
}

/// Whether a click or a key, now, was for what the content has just replaced
pub fn was_for_before() -> bool {
    CAME.get().is_some_and(is_soon)
}

/// For the tests: the last click was long ago
pub fn is_over() {
    process::is_long_ago();
    PRESS.set(None);
    CAME.set(None);
}

/// Whether a part of the window leaves `event` out: the second press of a
/// double click, once the first one put something else under the pointer or
/// opened a menu, and a press on content that has just come. `look` goes
/// through that part, which lies `over` the page or not. Each part is asked
/// in turn for one press, what is over the page first
pub fn leaves_out(
    event: &Event,
    cursor: mouse::Cursor,
    over: bool,
    look: impl FnOnce(&mut dyn Operation),
) -> bool {
    match event {
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
        | Event::Touch(touch::Event::FingerPressed { .. }) => {
            let Some(place) = cursor.position() else {
                return false;
            };
            let mut under = Under::new(place);
            look(&mut under);
            // (a tooltip has nothing to press)
            let menu = over && !under.controls.is_empty();
            let control = under.control();
            presses(place, On { control, menu })
        }
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
        | Event::Touch(touch::Event::FingerLifted { .. } | touch::Event::FingerLost { .. }) => {
            PRESS.with_borrow_mut(|press| {
                press.as_mut().is_some_and(|press| {
                    press.down = false;
                    press.left_out
                })
            })
        }
        Event::Mouse(mouse::Event::CursorMoved { position })
        | Event::Touch(touch::Event::FingerMoved { position, .. }) => {
            PRESS.with_borrow_mut(|press| {
                if let Some(press) = press.as_mut().filter(|press| press.down) {
                    press.moved |= press.place.distance(*position) >= DISTANCE;
                }
            });
            false
        }
        // The page went on under the pointer, or a key came in between: the
        // next click is another one
        Event::Mouse(mouse::Event::WheelScrolled { .. })
        | Event::Keyboard(keyboard::Event::KeyPressed { .. }) => {
            PRESS.with_borrow_mut(|press| {
                if let Some(press) = press.as_mut() {
                    press.moved = true;
                }
            });
            false
        }
        _ => false,
    }
}

/// Whether a click comes this soon after `at`
fn is_soon(at: Instant) -> bool {
    click_time().saturating_duration_since(at) < TIME
}

/// Whether the click just made is the second one of a double click, for a
/// control that does one thing at a time though it stays: the next page
pub fn is_second() -> bool {
    PRESS.with_borrow_mut(|press| {
        let press = press.as_mut();
        let press = press.filter(|press| !press.moved && is_soon(press.at));
        press.is_some_and(|press| {
            press.left_out |= press.first.is_some();
            press.left_out
        })
    })
}

/// A press at `place`, on what the part of the window that asks has there
fn presses(place: Point, on: On) -> bool {
    PRESS.with_borrow_mut(|last| {
        let mut press = match last.take() {
            Some(press) if press.down && press.place == place && is_soon(press.at) => press,
            before => Press {
                at: click_time(),
                place,
                on: On::default(),
                down: true,
                moved: false,
                left_out: false,
                first: before
                    .filter(|press| !press.moved && press.place.distance(place) < DISTANCE)
                    // (of three, the last two do nothing. After one that was
                    // for what the page replaced, the second does nothing
                    // either)
                    .and_then(|press| match press.left_out {
                        true => press.first.or(Some((press.at, On::default()))),
                        false => Some((press.at, press.on)),
                    })
                    .filter(|(at, _)| is_soon(*at)),
            },
        };
        if let Some((_, first)) = &press.first {
            let other = on.control.as_ref().is_some_and(|control| {
                let first = first.control.as_ref();
                !control.field && !first.is_some_and(|first| first.is(control))
            });
            press.left_out |= other || (on.menu && !first.menu);
        }
        let content = on.control.as_ref().is_some_and(|control| control.scrolls);
        press.left_out |= content && was_for_before();
        press.on.menu |= on.menu;
        press.on.control = on.control.or(press.on.control);
        let left_out = press.left_out;
        *last = Some(press);
        left_out
    })
}

/// Finds the control under the pointer
struct Under {
    place: Point,
    controls: Vec<Control>,
    texts: Vec<(Rectangle, String)>,
    /// How many of each there were before the part just gone through
    before: (usize, usize),
}

impl Under {
    fn new(place: Point) -> Self {
        Under {
            place,
            controls: Vec::new(),
            texts: Vec::new(),
            before: (0, 0),
        }
    }

    fn control(self) -> Option<Control> {
        let area = |control: &Control| control.at.width * control.at.height;
        let words = |at: Rectangle| -> String {
            let texts = self.texts.iter();
            let inside = texts.filter(|(text, _)| at.contains(text.center()));
            inside.flat_map(|(_, words)| [words, "\n"]).collect()
        };
        let mut found = self
            .controls
            .iter()
            .filter(|control| control.at.contains(self.place))
            .min_by(|one, other| area(one).total_cmp(&area(other)))?
            .clone();
        found.words = words(found.at);
        let like = |it: &&Control| same_size(it.at, found.at) && words(it.at) == found.words;
        found.alike = self.controls.iter().filter(like).count();
        Some(found)
    }
}

impl Operation for Under {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        let before = (self.controls.len(), self.texts.len());
        operate(self);
        self.before = before;
    }

    fn text(&mut self, _id: Option<&Id>, bounds: Rectangle, words: &str) {
        self.texts.push((bounds, words.to_owned()));
    }

    fn focusable(&mut self, _id: Option<&Id>, bounds: Rectangle, _state: &mut dyn Focusable) {
        self.controls.push(Control {
            at: bounds,
            words: String::new(),
            field: false,
            scrolls: false,
            alike: 0,
        });
    }

    // (each field says that it is one just after its focus)
    fn text_input(&mut self, _id: Option<&Id>, _bounds: Rectangle, _state: &mut dyn TextInput) {
        if let Some(control) = self.controls.last_mut() {
            control.field = true;
        }
    }

    // What the area holds came just before, at its place in the whole of it
    fn scrollable(
        &mut self,
        _id: Option<&Id>,
        bounds: Rectangle,
        _content: Rectangle,
        moved: Vector,
        _state: &mut dyn Scrollable,
    ) {
        let (controls, texts) = self.before;
        if !bounds.contains(self.place) {
            self.controls.truncate(controls);
            self.texts.truncate(texts);
            return;
        }
        for control in &mut self.controls[controls..] {
            control.at = control.at - moved;
            control.scrolls = true;
        }
        for (at, _) in &mut self.texts[texts..] {
            *at = *at - moved;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn control(words: &str, y: f32, field: bool) -> Option<Control> {
        Some(Control {
            at: Rectangle::new((10.0, y).into(), (100.0, 32.0).into()),
            words: words.to_owned(),
            field,
            scrolls: false,
            alike: 1,
        })
    }

    /// A press on what each part of the window finds, then its release
    fn clicks(x: f32, parts: &[On]) -> bool {
        // (each part is asked, even once one of them left it out)
        let left_out: Vec<bool> = parts
            .iter()
            .map(|part| presses(Point::new(x, 20.0), part.clone()))
            .collect();
        PRESS.with_borrow_mut(|press| press.as_mut().expect("a press").down = false);
        left_out.contains(&true)
    }

    fn click(x: f32, control: &Option<Control>) -> bool {
        let on = On {
            control: control.clone(),
            menu: false,
        };
        // The menu at the side is asked too, and has nothing there
        clicks(x, &[On::default(), on, On::default()])
    }

    #[test]
    fn the_second_click_does_not_go_through() {
        is_over();
        let (german, italian) = (
            control("German", 4.0, false),
            control("Italian", 8.0, false),
        );
        assert!(!click(20.0, &german));
        assert!(click(21.0, &italian));
        // A third one neither
        assert!(click(20.0, &italian));
        // Elsewhere, or later, it is another click
        assert!(!click(60.0, &italian));
        process::set_click_time(Some(Instant::now() + TIME));
        assert!(!click(60.0, &german));
        // The first one on nothing: it closed what was over the page
        is_over();
        assert!(!click(20.0, &None));
        assert!(click(20.0, &german));
    }

    #[test]
    fn a_click_for_what_the_page_replaced() {
        is_over();
        let start = Instant::now();
        let after = |part: f32| process::set_click_time(Some(start + TIME.mul_f32(part)));
        let mut card = control("Windows", 4.0, false);
        card.as_mut().expect("a control").scrolls = true;
        after(0.0);
        assert!(!was_for_before());
        content_came();
        assert!(was_for_before());
        assert!(click(20.0, &card));
        // The buttons around the page were there before
        assert!(!click(60.0, &control("Next", 4.0, false)));
        // A double click that starts just in time, then another click
        after(0.8);
        assert!(click(20.0, &card));
        after(1.2);
        assert!(!was_for_before());
        assert!(click(20.0, &card));
        after(2.0);
        assert!(!click(20.0, &card));
    }

    #[test]
    fn a_button_pressed_fast_takes_each_click() {
        is_over();
        let more = control("", 4.0, false);
        for _ in 0..5 {
            assert!(!click(20.0, &more));
        }
        // A field picks a word
        assert!(!click(20.0, &control("moon", 9.0, true)));
        assert!(!click(20.0, &control("moon", 9.0, true)));
    }

    #[test]
    fn the_next_row_is_another_one() {
        is_over();
        let cross = |alike| {
            let mut cross = control("", 4.0, false).expect("a control");
            cross.alike = alike;
            Some(cross)
        };
        assert!(!click(20.0, &cross(3)));
        assert!(click(20.0, &cross(2)));
        // The list scrolled in between: a person who looks for the next one
        is_over();
        assert!(!click(20.0, &cross(3)));
        let delta = mouse::ScrollDelta::Lines { x: 0.0, y: -1.0 };
        let wheel = Event::Mouse(mouse::Event::WheelScrolled { delta });
        leaves_out(&wheel, mouse::Cursor::Unavailable, false, |_| {});
        assert!(!click(20.0, &cross(2)));
    }

    #[test]
    fn a_menu_stays_open() {
        is_over();
        let button = On {
            control: control("", 4.0, false),
            menu: false,
        };
        let menu = On {
            control: None,
            menu: true,
        };
        assert!(!clicks(20.0, std::slice::from_ref(&button)));
        assert!(clicks(20.0, &[menu.clone(), button.clone()]));
        // Later, a click on its button closes it
        process::set_click_time(Some(Instant::now() + TIME));
        assert!(!clicks(20.0, &[menu, button]));
    }
}
