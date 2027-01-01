// Space presses the button that has the keyboard focus, as Enter does: the
// rule of every desktop (and of the web) for buttons, switches and tick
// boxes, which libcosmic's widgets only follow for Enter. Each window wraps
// its page and its dialog in it, Control Center its menu and its account
// button too (docs/interface.md). COSMIC's own buttons of the header bar
// (close, minimize) keep Enter only. Ctrl + Z, too, unless a field has the
// keyboard: what a toast's Undo button does (toasts.rs). It leaves out the
// presses that would fall on something else than what they were for
// (double_click.rs). In a dialog, Tab, Enter and Space are never for the
// page behind.

use crate::double_click;
use cosmic::iced::core::keyboard::{self, Key, Location, key};
use cosmic::iced::core::widget::operation::{
    Focusable, Outcome, TextInput, focusable::focus_next, focusable::focus_previous,
};
use cosmic::iced::core::widget::{Id, Operation, Tree, tree};
use cosmic::iced::core::{
    Clipboard, Element, Event, Layout, Length, Rectangle, Shell, Size, Vector, Widget, layout,
    mouse, overlay, renderer,
};
use std::cell::Cell;

/// `content`, where Space does what Enter does once no field took it
pub fn like_enter<'a, M: 'a>(content: cosmic::Element<'a, M>) -> cosmic::Element<'a, M> {
    with_undo(content, None)
}

/// The same, and Ctrl + Z sends `undo`
pub fn with_undo<'a, M: 'a>(
    content: cosmic::Element<'a, M>,
    undo: Option<M>,
) -> cosmic::Element<'a, M> {
    Element::new(LikeEnter {
        content,
        undo,
        enter: None,
        field: false,
        dialog: false,
    })
}

/// The same for a dialog, which keeps Tab, Enter and Space: the menu at the
/// side goes on taking them behind it, when it was the last thing pressed
pub fn in_dialog<'a, M: 'a>(content: cosmic::Element<'a, M>) -> cosmic::Element<'a, M> {
    in_dialog_with(content, None)
}

/// The same, where Enter sends `enter` once nothing there took it: the
/// button that Enter presses without the focus
pub fn in_dialog_with<'a, M: 'a>(
    content: cosmic::Element<'a, M>,
    enter: Option<M>,
) -> cosmic::Element<'a, M> {
    Element::new(LikeEnter {
        content,
        undo: None,
        enter,
        field: false,
        dialog: true,
    })
}

thread_local! {
    /// Whether a `text_field` had the keyboard at the last Ctrl + Z. The page
    /// cannot tell from the event: `Element::map` hides that it was taken
    static IN_FIELD: Cell<bool> = const { Cell::new(false) };

    /// Whether Enter or Space went down in a dialog: it can close there,
    /// and the key comes up in the page
    static IN_DIALOG: Cell<bool> = const { Cell::new(false) };
}

/// A text field that `with_undo` does not see, outside its page (the search
/// in the header bar, which gets each key before the page): Ctrl + Z there
/// undoes nothing on the page
pub fn text_field<'a, M: 'a>(field: cosmic::Element<'a, M>) -> cosmic::Element<'a, M> {
    Element::new(LikeEnter {
        content: field,
        undo: None,
        enter: None,
        field: true,
        dialog: false,
    })
}

struct LikeEnter<'a, M> {
    content: cosmic::Element<'a, M>,
    undo: Option<M>,
    /// What Enter does in a dialog when nothing there has the focus
    enter: Option<M>,
    /// Only a field (text_field): Space is its own
    field: bool,
    /// A dialog (in_dialog)
    dialog: bool,
}

/// Tab, and whether it goes back (Shift)
fn is_tab(event: &Event) -> Option<bool> {
    match event {
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Named(key::Named::Tab),
            modifiers,
            ..
        }) if !modifiers.control() => Some(modifiers.shift()),
        _ => None,
    }
}

/// What a key that goes down or up is to a dialog
struct Pressed {
    /// Enter or Space, which press a button
    button: bool,
    enter: bool,
    down: bool,
    /// Held down since an earlier press
    held: bool,
}

fn pressed(event: &Event) -> Option<Pressed> {
    let (key, down, held) = match event {
        Event::Keyboard(keyboard::Event::KeyPressed { key, repeat, .. }) => (key, true, *repeat),
        Event::Keyboard(keyboard::Event::KeyReleased { key, .. }) => (key, false, false),
        _ => return None,
    };
    let enter = *key == Key::Named(key::Named::Enter);
    Some(Pressed {
        button: enter || is_space(key),
        enter,
        down,
        held,
    })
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
        let left_out = double_click::leaves_out(event, cursor, false, |look| {
            self.content
                .as_widget_mut()
                .operate(tree, layout, renderer, look);
        });
        if left_out {
            return;
        }
        let key = pressed(event);
        // (the rest of a press that closed the dialog: held down, then up)
        let rest = |key: &Pressed| key.button && (key.held || !key.down);
        if !self.dialog && IN_DIALOG.get() && key.as_ref().is_some_and(rest) {
            return;
        }
        self.content.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
        if let Some(key) = &key
            && key.down
            && !key.held
        {
            IN_DIALOG.set(self.dialog && key.button);
        }
        if self.field {
            if is_undo(event) {
                let mut typing = Typing::default();
                self.operate(tree, layout, renderer, &mut typing);
                IN_FIELD.set(typing.is_on());
            }
            return;
        }
        if shell.is_event_captured() {
            return;
        }
        if is_undo(event) {
            // A field takes no Ctrl + Z itself, yet it is not for a setting
            let mut typing = Typing::default();
            self.operate(tree, layout, renderer, &mut typing);
            if !typing.is_on()
                && self.undo.is_some()
                && !IN_FIELD.take()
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
        if self.dialog {
            if let Some(back) = is_tab(event) {
                let mut moves: Option<Box<dyn Operation>> = Some(if back {
                    Box::new(focus_previous())
                } else {
                    Box::new(focus_next())
                });
                while let Some(mut step) = moves.take() {
                    self.operate(tree, layout, renderer, step.as_mut());
                    if let Outcome::Chain(next) = step.finish() {
                        moves = Some(next);
                    }
                }
                shell.request_redraw();
                shell.capture_event();
            } else if let Some(key) = key.filter(|key| key.button) {
                if key.enter
                    && key.down
                    && !key.held
                    && let Some(enter) = self.enter.take()
                {
                    shell.publish(enter);
                }
                shell.capture_event();
            }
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
            .map(|content| overlay::Element::new(Box::new(Over { content })))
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

/// What the page shows over itself (a menu, a list): a double click there
/// is one click too
struct Over<'a, M> {
    content: overlay::Element<'a, M, cosmic::Theme, cosmic::Renderer>,
}

impl<M> overlay::Overlay<M, cosmic::Theme, cosmic::Renderer> for Over<'_, M> {
    fn layout(&mut self, renderer: &cosmic::Renderer, bounds: Size) -> layout::Node {
        self.content.as_overlay_mut().layout(renderer, bounds)
    }

    fn draw(
        &self,
        renderer: &mut cosmic::Renderer,
        theme: &cosmic::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
    ) {
        self.content
            .as_overlay()
            .draw(renderer, theme, style, layout, cursor);
    }

    fn operate(
        &mut self,
        layout: Layout<'_>,
        renderer: &cosmic::Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .as_overlay_mut()
            .operate(layout, renderer, operation);
    }

    fn update(
        &mut self,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &cosmic::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
    ) {
        let left_out = double_click::leaves_out(event, cursor, true, |look| {
            self.content
                .as_overlay_mut()
                .operate(layout, renderer, look);
        });
        if left_out {
            return;
        }
        self.content
            .as_overlay_mut()
            .update(event, layout, cursor, renderer, clipboard, shell);
    }

    fn mouse_interaction(
        &self,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &cosmic::Renderer,
    ) -> mouse::Interaction {
        self.content
            .as_overlay()
            .mouse_interaction(layout, cursor, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        layout: Layout<'b>,
        renderer: &cosmic::Renderer,
    ) -> Option<overlay::Element<'b, M, cosmic::Theme, cosmic::Renderer>> {
        self.content.as_overlay_mut().overlay(layout, renderer)
    }

    fn index(&self) -> f32 {
        self.content.as_overlay().index()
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

    /// Ctrl + Z in a window: a search in the header bar, over a page whose
    /// toast has an Undo. Gives whether a setting was undone
    fn undone(search: cosmic::Element<'_, &'static str>, typing: bool) -> bool {
        use cosmic::iced::advanced::renderer::Headless;
        use cosmic::iced::core::widget::operation::focusable;
        use cosmic::iced::runtime::user_interface::{Cache, UserInterface};
        use cosmic::widget;

        let mut renderer = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("a runtime")
            .block_on(cosmic::Renderer::new(
                cosmic::font::default(),
                cosmic::iced::Pixels(14.0),
                Some("tiny-skia"),
            ))
            .expect("a renderer with no screen");
        // (as libcosmic does with a window's page)
        let page = with_undo(widget::text::body("A page").into(), Some("undo")).map(|undo| undo);
        let window = widget::column::with_capacity(2).push(search).push(page);
        let mut ui = UserInterface::build(
            window,
            Size::new(400.0, 300.0),
            Cache::default(),
            &mut renderer,
        );
        if typing {
            ui.operate(&renderer, &mut focusable::focus::<()>(Id::new("search")));
        }
        let mut messages = Vec::new();
        let _ = ui.update(
            &[pressed(Key::Character("z".into()), Modifiers::CTRL, false)],
            mouse::Cursor::Unavailable,
            &mut renderer,
            &mut cosmic::iced::core::clipboard::Null,
            &mut messages,
        );
        messages.contains(&"undo")
    }

    #[test]
    fn ctrl_z_in_the_search_undoes_no_setting() {
        let search = || {
            cosmic::widget::search_input("Search", "wifi")
                .id(cosmic::widget::Id::new("search"))
                .on_input(|_| "typed")
                .into()
        };
        // (the page alone does not see the search)
        assert!(undone(search(), true));
        assert!(!undone(text_field(search()), true));
        assert!(undone(text_field(search()), false));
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
