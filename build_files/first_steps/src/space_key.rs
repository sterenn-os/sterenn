// Space presses the button that has the keyboard focus, as Enter does: the
// rule of every desktop (and of the web) for buttons, switches and tick
// boxes, which libcosmic's widgets only follow for Enter. Each window wraps
// its page and its dialog in it, Control Center its menu and its account
// button too (docs/interface.md). COSMIC's own buttons of the header bar
// (close, minimize) keep Enter only. Ctrl + Z, too, unless a field has the
// keyboard: what a toast's Undo button does (toasts.rs).

use cosmic::iced::core::keyboard::{self, Key, Location, key};
use cosmic::iced::core::widget::operation::{Focusable, TextInput};
use cosmic::iced::core::widget::{Id, Operation, Tree, tree};
use cosmic::iced::core::{
    Clipboard, Element, Event, Layout, Length, Rectangle, Shell, Size, Vector, Widget, layout,
    mouse, overlay, renderer,
};

/// `content`, where Space does what Enter does once no field took it
pub fn like_enter<'a, M: 'a>(content: cosmic::Element<'a, M>) -> cosmic::Element<'a, M> {
    with_undo(content, None)
}

/// The same, and Ctrl + Z sends `undo`
pub fn with_undo<'a, M: 'a>(
    content: cosmic::Element<'a, M>,
    undo: Option<M>,
) -> cosmic::Element<'a, M> {
    Element::new(LikeEnter { content, undo })
}

struct LikeEnter<'a, M> {
    content: cosmic::Element<'a, M>,
    undo: Option<M>,
}

/// Ctrl + Z, wherever the layout has its Z, not held down
pub fn is_undo(event: &Event) -> bool {
    matches!(
        event,
        Event::Keyboard(keyboard::Event::KeyPressed {
            key,
            physical_key,
            modifiers,
            repeat: false,
            ..
        }) if *modifiers == keyboard::Modifiers::CTRL && key.to_latin(*physical_key) == Some('z')
    )
}

/// Whether a text field has the keyboard
#[derive(Default)]
struct Typing {
    focused: Option<Rectangle>,
    field: Option<Rectangle>,
}

impl Typing {
    fn is_on(&self) -> bool {
        self.focused.is_some() && self.focused == self.field
    }
}

impl Operation for Typing {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn focusable(&mut self, _id: Option<&Id>, bounds: Rectangle, state: &mut dyn Focusable) {
        if state.is_focused() {
            self.focused = Some(bounds);
        }
    }

    // (each field says that it is one just after its focus)
    fn text_input(&mut self, _id: Option<&Id>, bounds: Rectangle, _state: &mut dyn TextInput) {
        if self.focused == Some(bounds) {
            self.field = Some(bounds);
        }
    }
}

/// The space bar (a character for winit, not a named key)
pub fn is_space(key: &Key) -> bool {
    key.as_ref() == Key::Character(" ")
}

/// Enter, for a Space pressed alone (not held down: a switch would flip
/// back and forth, not with a modifier: those are shortcuts), and released
/// (tabs and the menu at the side take Enter as it goes up)
fn as_enter(event: &Event) -> Option<Event> {
    let enter = Key::Named(key::Named::Enter);
    let physical_key = key::Physical::Code(key::Code::Enter);
    match event {
        Event::Keyboard(keyboard::Event::KeyPressed {
            key,
            modifiers,
            repeat: false,
            ..
        }) if is_space(key) && modifiers.is_empty() => {
            Some(Event::Keyboard(keyboard::Event::KeyPressed {
                key: enter.clone(),
                modified_key: enter,
                physical_key,
                location: Location::Standard,
                modifiers: *modifiers,
                text: None,
                repeat: false,
            }))
        }
        Event::Keyboard(keyboard::Event::KeyReleased { key, modifiers, .. })
            if is_space(key) && modifiers.is_empty() =>
        {
            Some(Event::Keyboard(keyboard::Event::KeyReleased {
                key: enter.clone(),
                modified_key: enter,
                physical_key,
                location: Location::Standard,
                modifiers: *modifiers,
            }))
        }
        _ => None,
    }
}

impl<M> Widget<M, cosmic::Theme, cosmic::Renderer> for LikeEnter<'_, M> {
    fn tag(&self) -> tree::Tag {
        self.content.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.content.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.content.as_widget().children()
    }

    fn diff(&mut self, tree: &mut Tree) {
        self.content.as_widget_mut().diff(tree);
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &cosmic::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content.as_widget_mut().layout(tree, renderer, limits)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut cosmic::Renderer,
        theme: &cosmic::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content
            .as_widget()
            .draw(tree, renderer, theme, style, layout, cursor, viewport);
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &cosmic::Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(tree, layout, renderer, operation);
    }

    // A field being typed in takes Space first (a space in the text), else
    // the focused button or tab gets it as Enter
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &cosmic::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        self.content.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
        if shell.is_event_captured() {
            return;
        }
        if is_undo(event) {
            // A field takes no Ctrl + Z itself, yet it is not for a setting
            let mut typing = Typing::default();
            self.operate(tree, layout, renderer, &mut typing);
            if !typing.is_on()
                && let Some(undo) = self.undo.take()
            {
                shell.publish(undo);
                shell.capture_event();
            }
            return;
        }
        if let Some(enter) = as_enter(event) {
            self.content.as_widget_mut().update(
                tree, &enter, layout, cursor, renderer, clipboard, shell, viewport,
            );
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &cosmic::Renderer,
    ) -> mouse::Interaction {
        self.content
            .as_widget()
            .mouse_interaction(tree, layout, cursor, viewport, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &cosmic::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, cosmic::Theme, cosmic::Renderer>> {
        self.content
            .as_widget_mut()
            .overlay(tree, layout, renderer, viewport, translation)
    }

    fn a11y_nodes(
        &self,
        layout: Layout<'_>,
        state: &Tree,
        cursor: mouse::Cursor,
    ) -> iced_accessibility::A11yTree {
        self.content.as_widget().a11y_nodes(layout, state, cursor)
    }

    fn id(&self) -> Option<cosmic::widget::Id> {
        self.content.as_widget().id()
    }

    fn set_id(&mut self, id: cosmic::widget::Id) {
        self.content.as_widget_mut().set_id(id);
    }

    fn drag_destinations(
        &self,
        state: &Tree,
        layout: Layout<'_>,
        renderer: &cosmic::Renderer,
        dnd_rectangles: &mut cosmic::iced::core::clipboard::DndDestinationRectangles,
    ) {
        self.content
            .as_widget()
            .drag_destinations(state, layout, renderer, dnd_rectangles);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cosmic::iced::core::keyboard::Modifiers;

    fn pressed(key: Key, modifiers: Modifiers, repeat: bool) -> Event {
        Event::Keyboard(keyboard::Event::KeyPressed {
            modified_key: key.clone(),
            key,
            physical_key: key::Physical::Code(key::Code::Space),
            location: Location::Standard,
            modifiers,
            text: Some(" ".into()),
            repeat,
        })
    }

    fn is_enter(event: Option<Event>) -> bool {
        matches!(
            event,
            Some(Event::Keyboard(keyboard::Event::KeyPressed {
                key: Key::Named(key::Named::Enter),
                text: None,
                ..
            }))
        )
    }

    #[test]
    fn ctrl_z_takes_back() {
        let key = |letter: &str| Key::Character(letter.into());
        assert!(is_undo(&pressed(key("z"), Modifiers::CTRL, false)));
        assert!(!is_undo(&pressed(key("z"), Modifiers::CTRL, true)));
        assert!(!is_undo(&pressed(key("z"), Modifiers::empty(), false)));
        assert!(!is_undo(&pressed(
            key("z"),
            Modifiers::CTRL | Modifiers::SHIFT,
            false
        )));
        assert!(!is_undo(&pressed(key("y"), Modifiers::CTRL, false)));
    }

    #[test]
    fn space_alone_is_enter() {
        let space = Key::Character(" ".into());
        assert!(is_enter(as_enter(&pressed(
            space.clone(),
            Modifiers::empty(),
            false
        ))));
        // Held down, or a shortcut: left alone
        assert!(as_enter(&pressed(space.clone(), Modifiers::empty(), true)).is_none());
        assert!(as_enter(&pressed(space.clone(), Modifiers::CTRL, false)).is_none());
        assert!(as_enter(&pressed(space, Modifiers::LOGO, false)).is_none());
        // Other keys too
        let letter = Key::Character("a".into());
        assert!(as_enter(&pressed(letter, Modifiers::empty(), false)).is_none());
        // Its release, for the tabs
        let released = Event::Keyboard(keyboard::Event::KeyReleased {
            key: Key::Character(" ".into()),
            modified_key: Key::Character(" ".into()),
            physical_key: key::Physical::Code(key::Code::Space),
            location: Location::Standard,
            modifiers: Modifiers::empty(),
        });
        assert!(matches!(
            as_enter(&released),
            Some(Event::Keyboard(keyboard::Event::KeyReleased {
                key: Key::Named(key::Named::Enter),
                ..
            }))
        ));
    }
}
