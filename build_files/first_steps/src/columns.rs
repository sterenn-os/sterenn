// Tiles side by side two by two when the width leaves each one enough room,
// else one under the other: a window put on half of a small screen keeps
// whole titles and captions instead of cut ones.

use cosmic::iced::core::widget::{Operation, Tree};
use cosmic::iced::core::{
    Clipboard, Element, Event, Layout, Length, Point, Rectangle, Shell, Size, Vector, Widget,
    layout, mouse, overlay, renderer,
};

/// `cells` two by two when each is at least `min_cell` wide, else in one
/// column; `spacing` between them both ways
pub fn two_or_one<'a, M: 'a>(
    cells: Vec<cosmic::Element<'a, M>>,
    min_cell: f32,
    spacing: f32,
) -> cosmic::Element<'a, M> {
    Element::new(TwoOrOne {
        cells,
        min_cell,
        spacing,
    })
}

struct TwoOrOne<'a, M> {
    cells: Vec<cosmic::Element<'a, M>>,
    min_cell: f32,
    spacing: f32,
}

impl<M> Widget<M, cosmic::Theme, cosmic::Renderer> for TwoOrOne<'_, M> {
    fn children(&self) -> Vec<Tree> {
        self.cells.iter().map(Tree::new).collect()
    }

    fn diff(&mut self, tree: &mut Tree) {
        tree.diff_children(self.cells.as_mut_slice());
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &cosmic::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let width = limits.width(Length::Fill).max().width;
        let columns = if width >= 2.0 * self.min_cell + self.spacing {
            2
        } else {
            1
        };
        let cell = (width - self.spacing * (columns - 1) as f32) / columns as f32;
        let cell_limits = layout::Limits::new(Size::new(cell, 0.0), Size::new(cell, f32::INFINITY));
        let mut nodes = Vec::with_capacity(self.cells.len());
        let mut top = 0.0;
        let mut cells = self.cells.iter_mut().zip(&mut tree.children).peekable();
        while cells.peek().is_some() {
            let mut line: Vec<layout::Node> = cells
                .by_ref()
                .take(columns)
                .map(|(cell, state)| cell.as_widget_mut().layout(state, renderer, &cell_limits))
                .collect();
            let height = line
                .iter()
                .map(|node| node.size().height)
                .fold(0.0, f32::max);
            for (i, node) in line.iter_mut().enumerate() {
                node.move_to_mut(Point::new(i as f32 * (cell + self.spacing), top));
            }
            nodes.extend(line);
            top += height + self.spacing;
        }
        let height = (top - self.spacing).max(0.0);
        layout::Node::with_children(Size::new(width, height), nodes)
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
        for ((cell, state), place) in self.cells.iter().zip(&tree.children).zip(layout.children()) {
            if place.bounds().intersects(viewport) {
                cell.as_widget()
                    .draw(state, renderer, theme, style, place, cursor, viewport);
            }
        }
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
        for ((cell, state), place) in self
            .cells
            .iter_mut()
            .zip(&mut tree.children)
            .zip(layout.children())
        {
            cell.as_widget_mut().update(
                state, event, place, cursor, renderer, clipboard, shell, viewport,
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
        self.cells
            .iter()
            .zip(&tree.children)
            .zip(layout.children())
            .map(|((cell, state), place)| {
                cell.as_widget()
                    .mouse_interaction(state, place, cursor, viewport, renderer)
            })
            .max()
            .unwrap_or_default()
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &cosmic::Renderer,
        operation: &mut dyn Operation,
    ) {
        operation.container(None, layout.bounds());
        operation.traverse(&mut |operation| {
            for ((cell, state), place) in self
                .cells
                .iter_mut()
                .zip(&mut tree.children)
                .zip(layout.children())
            {
                cell.as_widget_mut()
                    .operate(state, place, renderer, operation);
            }
        });
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &cosmic::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, cosmic::Theme, cosmic::Renderer>> {
        overlay::from_children(
            &mut self.cells,
            tree,
            layout,
            renderer,
            viewport,
            translation,
        )
    }

    fn a11y_nodes(
        &self,
        layout: Layout<'_>,
        state: &Tree,
        cursor: mouse::Cursor,
    ) -> iced_accessibility::A11yTree {
        iced_accessibility::A11yTree::join(
            self.cells
                .iter()
                .zip(layout.children())
                .zip(&state.children)
                .map(|((cell, place), state)| cell.as_widget().a11y_nodes(place, state, cursor)),
        )
    }
}
