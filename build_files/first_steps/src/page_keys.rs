//! Page Up, Page Down, Home and End move a page's scroll area, as in a web
//! browser (iced's scrollable answers no key). Only keys nothing else took:
//! a text field keeps its own Home and End. Back goes back, as in a web
//! browser too (`is_back`).

use cosmic::iced::widget::Id;
use cosmic::iced::widget::scrollable::{AbsoluteOffset, RelativeOffset, scroll_by, snap_to};
use cosmic::iced::{Event, Subscription, Task, event, keyboard, mouse};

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

/// Back as in a web browser, for an app's own event subscription: Alt + Left
/// (not when a text field has it), or the mouse's back button
pub fn is_back(event: &Event, status: event::Status) -> bool {
    match event {
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(keyboard::key::Named::ArrowLeft),
            modifiers,
            ..
        }) => modifiers.alt() && status == event::Status::Ignored,
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Back)) => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cosmic::iced::keyboard::key::{Named, NativeCode, Physical};
    use cosmic::iced::keyboard::{Key, Location, Modifiers};

    fn pressed(key: Named, modifiers: Modifiers) -> Event {
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Named(key),
            modified_key: Key::Named(key),
            physical_key: Physical::Unidentified(NativeCode::Unidentified),
            location: Location::Standard,
            modifiers,
            text: None,
            repeat: false,
        })
    }

    #[test]
    fn back_as_in_a_web_browser() {
        let free = event::Status::Ignored;
        assert!(is_back(&pressed(Named::ArrowLeft, Modifiers::ALT), free));
        // A text field moves its cursor with it
        let taken = event::Status::Captured;
        assert!(!is_back(&pressed(Named::ArrowLeft, Modifiers::ALT), taken));
        assert!(!is_back(
            &pressed(Named::ArrowLeft, Modifiers::empty()),
            free
        ));
        assert!(!is_back(&pressed(Named::ArrowRight, Modifiers::ALT), free));
        let mouse = |button| Event::Mouse(mouse::Event::ButtonPressed(button));
        assert!(is_back(&mouse(mouse::Button::Back), taken));
        assert!(!is_back(&mouse(mouse::Button::Forward), free));
    }
}
