//! Page Up, Page Down, Home and End move a page's scroll area, as in a web
//! browser (iced's scrollable answers no key). Only keys nothing else took:
//! a text field keeps its own Home and End. Tab moves the page too when the
//! control it reaches is out of view (`InView`). Back goes back, as in a
//! web browser too (`is_back`).

use cosmic::iced::advanced::widget::Operation;
use cosmic::iced::advanced::widget::operation::focusable::find_focused;
use cosmic::iced::advanced::widget::operation::{Focusable, Outcome, Scrollable};
use cosmic::iced::widget::Id;
use cosmic::iced::widget::scrollable::{AbsoluteOffset, RelativeOffset, scroll_by, snap_to};
use cosmic::iced::{Event, Rectangle, Subscription, Task, Vector, event, keyboard, mouse};
use std::time::Duration;

/// The id of a page's scroll area, in Tools and Parental controls
pub const PAGE: &str = "page";

/// Most of a window's height: what Page Up and Page Down move by
const STEP: f32 = 480.0;

/// The room kept around the control that Tab reaches: its row shows too
const AROUND: f32 = 24.0;

/// Tab moves the focus as the key goes down: the page follows just after
const FOCUS_MOVES: Duration = Duration::from_millis(40);

/// A key that moves the page
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageKey {
    Up,
    Down,
    Home,
    End,
    /// Tab: the focus moved
    Focus,
    /// The page moved to the control that has the focus
    Moved,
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
        if named == Named::Tab {
            return Some(PageKey::Focus);
        }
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

/// Moves the scroll area of the page shown. `message` is the app's message
/// for a key.
pub fn scroll<M: 'static, T: From<M> + Send + 'static>(
    key: PageKey,
    message: fn(PageKey) -> M,
) -> Task<T> {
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
        // The window draws again with a message only, not after an operation
        PageKey::Focus => Task::future(tokio::time::sleep(FOCUS_MOVES))
            .then(|()| cosmic::iced::advanced::widget::operate(InView::default()))
            .map(move |()| message(PageKey::Moved).into()),
        PageKey::Moved => Task::none(),
    }
}

/// The control Tab reached, once the focus moved to it
pub fn reached<T: Send + 'static>(message: fn(Id) -> T) -> Task<T> {
    Task::future(tokio::time::sleep(FOCUS_MOVES))
        .then(|()| cosmic::iced::advanced::widget::operate(find_focused()))
        .map(message)
}

/// Scrolls each scroll area just enough to show the focused control in it
#[derive(Default)]
struct InView {
    /// The focused control met so far, and in the part just gone through
    focused: Option<Rectangle>,
    inside: Option<Rectangle>,
    moved: bool,
}

impl Operation for InView {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        let before = self.focused.take();
        operate(self);
        self.inside = self.focused;
        self.focused = self.focused.or(before);
    }

    fn focusable(&mut self, _id: Option<&Id>, bounds: Rectangle, state: &mut dyn Focusable) {
        if state.is_focused() {
            self.focused = Some(bounds);
        }
    }

    // (called once its content was gone through)
    fn scrollable(
        &mut self,
        _id: Option<&Id>,
        bounds: Rectangle,
        content_bounds: Rectangle,
        translation: Vector,
        state: &mut dyn Scrollable,
    ) {
        let Some(control) = self.inside.take() else {
            return;
        };
        let by = into_view(control, bounds, content_bounds, translation.y);
        if by != 0.0 {
            state.scroll_by(AbsoluteOffset { x: 0.0, y: by }, bounds, content_bounds);
            self.moved = true;
        }
        // Where it now shows, for a scroll area around this one
        self.focused = Some(control + Vector::new(0.0, -(translation.y + by)));
    }

    fn finish(&self) -> Outcome<()> {
        if self.moved {
            Outcome::Some(())
        } else {
            Outcome::None
        }
    }
}

/// How far a scroll area, scrolled by `at`, moves to show `control`
fn into_view(control: Rectangle, area: Rectangle, content: Rectangle, at: f32) -> f32 {
    let top = control.y - AROUND - area.y;
    let bottom = control.y + control.height + AROUND - area.y - area.height;
    let to = if at > top || top < bottom {
        top
    } else {
        at.max(bottom)
    };
    to.clamp(0.0, (content.height - area.height).max(0.0)) - at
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

    /// A page of 1000 px in a window of 300: only what is out of view moves it
    #[test]
    fn tab_moves_the_page_to_the_control() {
        let part = |y: f32, height: f32| Rectangle {
            x: 0.0,
            y,
            width: 400.0,
            height,
        };
        let by =
            |y: f32, at: f32| into_view(part(y, 32.0), part(50.0, 300.0), part(50.0, 1000.0), at);
        assert_eq!(by(100.0, 0.0), 0.0);
        // Below: its row's last pixels show
        assert_eq!(by(400.0, 0.0), 400.0 + 32.0 + AROUND - 350.0);
        assert_eq!(by(400.0, 120.0), 0.0);
        // Above
        assert_eq!(by(200.0, 400.0), 200.0 - AROUND - 50.0 - 400.0);
        // The first and the last one: the page's ends
        assert_eq!(by(55.0, 90.0), -90.0);
        assert_eq!(by(1015.0, 0.0), 700.0);
        // Higher than the window: from its top
        let high = into_view(
            part(500.0, 400.0),
            part(50.0, 300.0),
            part(50.0, 1000.0),
            0.0,
        );
        assert_eq!(high, 500.0 - AROUND - 50.0);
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
