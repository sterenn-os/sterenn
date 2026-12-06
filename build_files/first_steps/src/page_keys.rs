//! Page Up, Page Down, Home and End move a page's scroll area, as in a web
//! browser (iced's scrollable answers no key). Only keys nothing else took:
//! a text field keeps its own Home and End.

use cosmic::iced::widget::Id;
use cosmic::iced::widget::scrollable::{AbsoluteOffset, RelativeOffset, scroll_by, snap_to};
use cosmic::iced::{Event, Subscription, Task, event, keyboard};

/// The id of a page's scroll area, in Tools and Parental controls
pub const PAGE: &str = "page";

/// Most of a window's height: what Page Up and Page Down move by
const STEP: f32 = 480.0;

/// A key that moves the page
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageKey {
    Up,
    Down,
    Home,
    End,
}

/// The keys, for an app's subscription
pub fn keys() -> Subscription<PageKey> {
    event::listen_with(|event, status, _| {
        use keyboard::key::Named;
        let Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(named),
            modifiers,
            ..
        }) = event
        else {
            return None;
        };
        if status != event::Status::Ignored || !modifiers.is_empty() {
            return None;
        }
        match named {
            Named::PageUp => Some(PageKey::Up),
            Named::PageDown => Some(PageKey::Down),
            Named::Home => Some(PageKey::Home),
            Named::End => Some(PageKey::End),
            _ => None,
        }
    })
}

/// Moves the scroll area of the page shown
pub fn scroll<T>(key: PageKey) -> Task<T> {
    let id = Id::new(PAGE);
    let step = |y| scroll_by(id.clone(), AbsoluteOffset { x: 0.0, y });
    let to = |y| {
        snap_to(
            id.clone(),
            RelativeOffset {
                x: None,
                y: Some(y),
            },
        )
    };
    match key {
        PageKey::Up => step(-STEP),
        PageKey::Down => step(STEP),
        PageKey::Home => to(0.0),
        PageKey::End => to(1.0),
    }
}
