// A switch row is a button around COSMIC's switch, which flips on the
// mouse button's release and keeps that release to itself: the row's
// button, pressed a moment before, would stay pressed and swallow the next
// release in the window, so the next button clicked did nothing. Once the
// release is taken inside the row, the row's button gets it again, away
// from the pointer: it lets go without flipping a second time.

use cosmic::iced::core::widget::{Operation, Tree, tree};
use cosmic::iced::core::{
    Clipboard, Element, Event, Layout, Length, Rectangle, Shell, Size, Vector, Widget, layout,
    mouse, overlay, renderer, touch,
};

/// `row` (a switch row's button), let go on every release
pub fn let_go<'a, M: 'a>(row: cosmic::Element<'a, M>) -> cosmic::Element<'a, M> {
    Element::new(LetGo { row })
}

struct LetGo<'a, M> {
    row: cosmic::Element<'a, M>,
}

fn is_release(event: &Event) -> bool {
    matches!(
        event,
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerLifted { .. })
    )
}

impl<M> Widget<M, cosmic::Theme, cosmic::Renderer> for LetGo<'_, M> {
    fn tag(&self) -> tree::Tag {
        self.row.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.row.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.row.as_widget().children()
    }

    fn diff(&mut self, tree: &mut Tree) {
        self.row.as_widget_mut().diff(tree);
    }

    fn size(&self) -> Size<Length> {
        self.row.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.row.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &cosmic::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.row.as_widget_mut().layout(tree, renderer, limits)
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
        self.row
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
        self.row
            .as_widget_mut()
            .operate(tree, layout, renderer, operation);
    }

    // The second pass has its own shell: the first one is already taken,
    // and the button would stop before letting go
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
        self.row.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
        if !is_release(event) || !shell.is_event_captured() {
            return;
        }
        let mut messages = Vec::new();
        let mut again = Shell::new(&mut messages);
        self.row.as_widget_mut().update(
            tree,
            event,
            layout,
            mouse::Cursor::Unavailable,
            renderer,
            clipboard,
            &mut again,
            viewport,
        );
        shell.merge(again, |message| message);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &cosmic::Renderer,
    ) -> mouse::Interaction {
        self.row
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
        self.row
            .as_widget_mut()
            .overlay(tree, layout, renderer, viewport, translation)
    }

    fn a11y_nodes(
        &self,
        layout: Layout<'_>,
        state: &Tree,
        cursor: mouse::Cursor,
    ) -> iced_accessibility::A11yTree {
        self.row.as_widget().a11y_nodes(layout, state, cursor)
    }

    fn id(&self) -> Option<cosmic::widget::Id> {
        self.row.as_widget().id()
    }

    fn set_id(&mut self, id: cosmic::widget::Id) {
        self.row.as_widget_mut().set_id(id);
    }

    fn drag_destinations(
        &self,
        state: &Tree,
        layout: Layout<'_>,
        renderer: &cosmic::Renderer,
        dnd_rectangles: &mut cosmic::iced::core::clipboard::DndDestinationRectangles,
    ) {
        self.row
            .as_widget()
            .drag_destinations(state, layout, renderer, dnd_rectangles);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cosmic::iced::core::Point;

    #[test]
    fn only_releases_are_let_go() {
        assert!(is_release(&Event::Mouse(mouse::Event::ButtonReleased(
            mouse::Button::Left
        ))));
        assert!(!is_release(&Event::Mouse(mouse::Event::ButtonReleased(
            mouse::Button::Right
        ))));
        assert!(!is_release(&Event::Mouse(mouse::Event::ButtonPressed(
            mouse::Button::Left
        ))));
        assert!(is_release(&Event::Touch(touch::Event::FingerLifted {
            id: touch::Finger(0),
            position: Point::ORIGIN,
        })));
    }
}
