// Pictures drawn on whole pixels. Centered in a page of odd width, a
// picture lands half a pixel off: the renderer then rounds its two edges
// apart (a 43 px picture drawn 42 or 44 px wide, so a circle turns oval)
// and puts its button's ring a pixel away from it.

use cosmic::iced::core::widget::{Operation, Tree, tree};
use cosmic::iced::core::{
    Clipboard, Element, Event, Layout, Length, Rectangle, Shell, Size, Vector, Widget, layout,
    mouse, overlay, renderer,
};

/// `content` drawn up to half a pixel away from its place, so that its
/// corner falls on a pixel of the screen
pub fn whole_pixels<'a, M: 'a>(
    content: impl Into<cosmic::Element<'a, M>>,
) -> cosmic::Element<'a, M> {
    Element::new(WholePixels {
        content: content.into(),
    })
}

struct WholePixels<'a, M> {
    content: cosmic::Element<'a, M>,
}

/// From a corner to the nearest pixel of the screen, at `scale` screen
/// pixels for each pixel of the layout
fn to_pixel(bounds: Rectangle, scale: f64) -> Vector {
    let scale = if scale > 0.0 { scale as f32 } else { 1.0 };
    let snap = |v: f32| (v * scale).round() / scale - v;
    Vector::new(snap(bounds.x), snap(bounds.y))
}

impl<M> Widget<M, cosmic::Theme, cosmic::Renderer> for WholePixels<'_, M> {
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
        use cosmic::iced::core::Renderer as _;
        let shift = to_pixel(layout.bounds(), style.scale_factor);
        renderer.with_translation(shift, |renderer| {
            self.content
                .as_widget()
                .draw(tree, renderer, theme, style, layout, cursor, viewport);
        });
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

    // Screen readers read the content (a picture's name)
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
    use super::to_pixel;
    use cosmic::iced::core::Rectangle;

    #[test]
    fn corners_land_on_pixels() {
        let at = |x, y, scale| {
            let bounds = Rectangle::new((x, y).into(), (43.0, 43.0).into());
            let shift = to_pixel(bounds, scale);
            ((x + shift.x) * scale as f32, (y + shift.y) * scale as f32)
        };
        assert_eq!(at(636.5, 630.0, 1.0), (637.0, 630.0));
        assert_eq!(at(660.25, 422.75, 1.0), (660.0, 423.0));
        assert_eq!(at(636.5, 630.0, 2.0), (1273.0, 1260.0));
        assert_eq!(at(100.0, 50.0, 1.5), (150.0, 75.0));
        let (x, _) = at(101.0, 50.0, 1.5);
        assert_eq!(x, x.round());
    }
}
