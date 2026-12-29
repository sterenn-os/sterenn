//! For the tests of each window, once a week (test-measures.yml): looks
//! closer at each screen that fits_check.rs lays out.
//!
//! - In a window with little room, nothing is cut or out of reach.
//! - Drawn in the theme and in its high contrast, each text can be read
//!   (WCAG 2.2, 1.4.3) and keeps its distance from the picture beside it.

use cosmic::Theme;
use cosmic::iced::advanced::clipboard::Null;
use cosmic::iced::advanced::renderer::{Headless, Style};
use cosmic::iced::advanced::widget::operation::Focusable;
use cosmic::iced::advanced::widget::{Id, Operation};
use cosmic::iced::mouse::{self, Cursor, Interaction};
use cosmic::iced::runtime::user_interface::{State, UserInterface};
use cosmic::iced::{Event, Point, Rectangle, Size};
use std::collections::HashMap;

/// The room that a laptop of 1366 × 768 leaves to a window at 150 %, with the
/// panel and the dock. 125 % there and 200 % on 1920 × 1080 leave more
pub const SMALL: (f32, f32) = (910.0, 408.0);

/// The contrast of a text with what is behind it, at least
const READ: f32 = 4.5;

/// How many pixels are free between a text and the picture beside it, at
/// least, and how far from it one is looked for
const FREE: usize = 5;
const BESIDE: usize = 14;

/// How high COSMIC's header bar is
const HEADER: f32 = 48.0;

/// Drawn at twice its size: the thin strokes of a letter have their colour
const SCALE: f32 = 2.0;

pub struct Written {
    pub at: Rectangle,
    /// The part of the window around it: a key's name in its cap
    pub room: Option<Rectangle>,
    /// The scroll area around it
    pub within: Option<Rectangle>,
    pub words: String,
}

impl Written {
    /// The key's cap that it is the name of
    fn cap(&self) -> Option<Rectangle> {
        self.room.filter(|room| {
            (room.center_x() - self.at.center_x()).abs() < 1.0
                && (0.5..FREE as f32 * 2.0).contains(&(self.at.x - room.x))
        })
    }

    /// Whether all of it shows, under the header bar: that is COSMIC's, and
    /// dimmed here, where no window has the keyboard
    fn shows(&self, window: Size) -> bool {
        let page = Rectangle {
            x: 0.0,
            y: HEADER,
            width: window.width,
            height: window.height - HEADER,
        };
        let area = self.within.unwrap_or(page);
        self.at.width >= 1.0
            && self.at.is_within(&page)
            && self.at.is_within(&area)
            && self.words.chars().any(char::is_alphanumeric)
    }
}

/// Set for the weekly tests: how many controls to press (press_check.rs)
pub fn looks() -> bool {
    std::env::var_os("STERENN_PRESSES").is_some()
}

type Pixel = [u8; 3];

fn luminance(pixel: Pixel) -> f32 {
    let part = |value: u8| {
        let value = f32::from(value) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * part(pixel[0]) + 0.7152 * part(pixel[1]) + 0.0722 * part(pixel[2])
}

fn contrast(one: Pixel, other: Pixel) -> f32 {
    let (one, other) = (luminance(one), luminance(other));
    (one.max(other) + 0.05) / (one.min(other) + 0.05)
}

/// How far a colour is from another, for a quick look
fn away(one: Pixel, other: Pixel) -> u32 {
    one.iter()
        .zip(other)
        .map(|(one, other)| u32::from(one.abs_diff(other)))
        .sum()
}

/// From how far something drawn differs from what is behind it
const DRAWN: u32 = 60;

struct Picture {
    pixels: Vec<u8>,
    width: usize,
}

impl Picture {
    fn at(&self, x: usize, y: usize) -> Pixel {
        let start = 4 * (y * self.width + x);
        [
            self.pixels[start],
            self.pixels[start + 1],
            self.pixels[start + 2],
        ]
    }

    /// The colour that most of the edges of a part have
    fn behind(&self, part: Rectangle<usize>) -> Pixel {
        let bottom = part.y + part.height - 1;
        let mut count: HashMap<Pixel, usize> = HashMap::new();
        for x in part.x..part.x + part.width {
            for y in [part.y, bottom] {
                *count.entry(self.at(x, y)).or_default() += 1;
            }
        }
        let most = count.into_iter().max_by_key(|(_, times)| *times);
        most.map(|(pixel, _)| pixel).unwrap_or_default()
    }

    /// The colour of the words of a part: the farthest from what is behind
    fn ink(&self, part: Rectangle<usize>, behind: Pixel) -> Pixel {
        (part.y..part.y + part.height)
            .flat_map(|y| (part.x..part.x + part.width).map(move |x| (x, y)))
            .map(|(x, y)| self.at(x, y))
            .max_by_key(|pixel| away(*pixel, behind))
            .unwrap_or(behind)
    }

    /// Whether something is drawn in this column, on these lines
    fn drawn(&self, x: usize, lines: std::ops::Range<usize>, behind: Pixel) -> bool {
        lines
            .into_iter()
            .any(|y| away(self.at(x, y), behind) > DRAWN)
    }
}

/// What is hard to read, or too close, on the screen that `ui` shows
pub fn drawn<M>(
    ui: &mut UserInterface<'_, M, Theme, cosmic::Renderer>,
    renderer: &mut cosmic::Renderer,
    size: Size,
    dark: bool,
    texts: &[Written],
) -> Vec<String> {
    let mut wrong = Vec::new();
    let themes = if dark {
        [
            ("dark", Theme::dark()),
            ("dark, high contrast", Theme::dark_hc()),
        ]
    } else {
        [
            ("light", Theme::light()),
            ("light, high contrast", Theme::light_hc()),
        ]
    };
    for (nth, (name, theme)) in themes.into_iter().enumerate() {
        let color = theme.cosmic().on_bg_color().into();
        let style = Style {
            icon_color: color,
            text_color: color,
            scale_factor: SCALE.into(),
        };
        ui.draw(renderer, &theme, &style, Cursor::Unavailable);
        let real = Size::new((size.width * SCALE) as u32, (size.height * SCALE) as u32);
        let picture = Picture {
            pixels: renderer.screenshot(real, SCALE, theme.cosmic().bg_color().into()),
            width: real.width as usize,
        };
        for text in texts {
            if !text.shows(size) {
                continue;
            }
            let place = text.at.center();
            let part = Rectangle {
                x: (text.at.x * SCALE) as usize,
                y: (text.at.y * SCALE) as usize,
                width: (text.at.width * SCALE) as usize,
                height: (text.at.height * SCALE) as usize,
            };
            let behind = picture.behind(part);
            let read = contrast(picture.ink(part, behind), behind);
            if read < READ {
                let said = format!("“{}” has a contrast of {read:.2} ({name})", text.words);
                wrong.push((place, said));
            }
            // (the places are the same in the other theme)
            if nth > 0 || text.cap().is_some() {
                continue;
            }
            // (a word of a sentence with keys in it is beside the others)
            let after_another = texts.iter().any(|it| {
                let place = it.cap().unwrap_or(it.at);
                let between = text.at.x - (place.x + place.width);
                it.at.x < text.at.x
                    && between < 2.0 * FREE as f32
                    && (place.center_y() - text.at.center_y()).abs() < place.height / 2.0
            });
            if !after_another
                && let Some(free) = beside(&picture, part, behind)
                && free < FREE
            {
                let said = format!("“{}” touches a picture: {free} px", text.words);
                wrong.push((place, said));
            }
        }
    }
    // (once all is drawn: the pointer moves over them)
    let greyed = greyed(ui, renderer);
    wrong.retain(|(place, _)| !greyed.iter().any(|it| it.contains(*place)));
    wrong.into_iter().map(|(_, said)| said).collect()
}

/// Where the greyed controls are: what they say needs no contrast. The
/// accessibility tree tells them, but those of a dialog, which it leaves out:
/// the pointer does then, as it takes no click there
fn greyed<M>(
    ui: &mut UserInterface<'_, M, Theme, cosmic::Renderer>,
    renderer: &mut cosmic::Renderer,
) -> Vec<Rectangle> {
    let mut places = Places::default();
    ui.operate(renderer, &mut places);
    let read = ui.a11y_nodes(Cursor::Unavailable);
    let known: Vec<_> = read
        .root()
        .iter()
        .chain(read.children())
        .map(|node| (node.id().clone(), node.node().is_disabled()))
        .collect();
    let mut controls = places.0;
    controls.retain(|(id, at)| {
        let known = known.iter().find(|(node, _)| *node == id.clone().into());
        known.map_or_else(
            || !takes_a_click(ui, renderer, at.center()),
            |(_, disabled)| *disabled,
        )
    });
    controls.into_iter().map(|(_, at)| at).collect()
}

/// Whether the pointer says that a click does something there
fn takes_a_click<M>(
    ui: &mut UserInterface<'_, M, Theme, cosmic::Renderer>,
    renderer: &mut cosmic::Renderer,
    position: Point,
) -> bool {
    let moved = Event::Mouse(mouse::Event::CursorMoved { position });
    let cursor = Cursor::Available(position);
    let (state, _) = ui.update(&[moved], cursor, renderer, &mut Null, &mut Vec::new());
    matches!(
        state,
        State::Updated {
            mouse_interaction: Interaction::Pointer | Interaction::Text,
            ..
        }
    )
}

/// Each control, and where it is
#[derive(Default)]
struct Places(Vec<(Id, Rectangle)>);

impl Operation for Places {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn focusable(&mut self, id: Option<&Id>, bounds: Rectangle, _state: &mut dyn Focusable) {
        self.0.extend(id.map(|id| (id.clone(), bounds)));
    }
}

/// How many pixels are free between the words and what is drawn on their
/// left, if something is
fn beside(picture: &Picture, part: Rectangle<usize>, behind: Pixel) -> Option<usize> {
    let scale = SCALE as usize;
    let lines = part.y + 2 * scale..part.y + part.height - 2 * scale;
    let drawn = |x: &usize| picture.drawn(*x, lines.clone(), behind);
    let first = (part.x..part.x + part.width).find(drawn)?;
    let from = first.checked_sub(BESIDE * scale)?;
    // (the tail of a J starts before its place, by 3 px in a title)
    let tail = (from..first).rev().find(|x| !drawn(x))?;
    let start = if first - tail <= (part.height / 8).min(3 * scale) {
        tail
    } else {
        first
    };
    let last = (from..start).rev().find(drawn)?;
    Some((start - last) / scale)
}
