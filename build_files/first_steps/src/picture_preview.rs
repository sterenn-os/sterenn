// A picture to pick shown bigger while the pointer rests on it or the
// keyboard is on it, wherever pictures are picked (style::picture_rows): a
// disc just above the grid, over the page, so that the grid stays in view
// and nothing moves. It is only seen: the pointer, the clicks and the
// screen readers go to the page under it.

use cosmic::iced::core::image::Renderer as _;
use cosmic::iced::core::widget::operation::Focusable;
use cosmic::iced::core::widget::{Id, Operation, Tree, tree};
use cosmic::iced::core::{
    Background, Border, Clipboard, Element, Event, Layout, Length, Point, Rectangle, Renderer as _,
    Shadow, Shell, Size, Vector, Widget, image, keyboard, layout, mouse, overlay, renderer, window,
};
use std::time::{Duration, Instant};

/// How long the pointer stays on a picture before it shows bigger: a
/// pointer that only crosses the grid shows nothing
const DELAY: Duration = Duration::from_millis(150);
/// Between the grid and the big picture
const GAP: f32 = 12.0;
/// The least room between the big picture and the window's edges
const MARGIN: f32 = 8.0;
/// The ring around the big picture, in the window's color: it parts it
/// from what it covers
const RIM: f32 = 3.0;
/// Its shadow, which lifts it from the page
const SHADOW_BLUR: f32 = 24.0;
const SHADOW_DROP: f32 = 6.0;

/// `rows`, the rows of picture buttons, with each button's big picture, in
/// the same order (none while it is read): `size` pixels wide
pub fn picture_preview<'a, M: 'a>(
    rows: impl Into<cosmic::Element<'a, M>>,
    big: Vec<Option<image::Handle>>,
    size: f32,
) -> cosmic::Element<'a, M> {
    Element::new(Preview {
        rows: rows.into(),
        big,
        size,
    })
}

struct Preview<'a, M> {
    rows: cosmic::Element<'a, M>,
    big: Vec<Option<image::Handle>>,
    size: f32,
}

#[derive(Default)]
struct State {
    /// The picture under the pointer; between two, the last one
    pointed: Option<usize>,
    /// When the pointer came on it, until it shows
    since: Option<Instant>,
    /// The picture under the pointer shows
    open: bool,
    /// A key was the last thing pressed: the picture the keyboard is on
    /// shows, not the one under the pointer
    keyboard: bool,
}

impl State {
    /// What decides the picture shown, but for the keyboard's place
    fn shown(&self) -> (Option<usize>, bool) {
        (self.pointed.filter(|_| self.open), self.keyboard)
    }
}

/// The places of the pictures, row after row
fn cells(layout: Layout<'_>) -> Vec<Rectangle> {
    layout
        .children()
        .flat_map(|row| row.children().map(|cell| cell.bounds()))
        .collect()
}

/// The picture under the pointer `at`: between two pictures, still the
/// one pointed at `before`, so that the big one does not flicker; none
/// once the pointer has left the grid
fn pointed(
    cells: &[Rectangle],
    grid: Rectangle,
    at: Option<Point>,
    before: Option<usize>,
) -> Option<usize> {
    let at = at.filter(|at| grid.contains(*at))?;
    cells.iter().position(|cell| cell.contains(at)).or(before)
}

/// Where the big picture of `cell` goes in a window of `window`'s size:
/// over the cell's column, GAP above the grid, or below the grid when the
/// window has no room above; MARGIN inside the window. None when it fits
/// neither above nor below.
fn place(cell: Rectangle, grid: Rectangle, window: Size, size: f32) -> Option<Rectangle> {
    let x = (cell.center_x() - size / 2.0)
        .min(window.width - MARGIN - size)
        .max(MARGIN);
    let above = grid.y - GAP - size;
    let below = grid.y + grid.height + GAP;
    let y = if above >= MARGIN {
        above
    } else if below + size <= window.height - MARGIN {
        below
    } else {
        return None;
    };
    Some(Rectangle::new(
        Point::new(x.round(), y.round()),
        Size::new(size, size),
    ))
}

/// The bounds of the focused button, if one is
struct Focused(Option<Rectangle>);

impl Operation for Focused {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn focusable(&mut self, _id: Option<&Id>, bounds: Rectangle, state: &mut dyn Focusable) {
        if state.is_focused() {
            self.0 = Some(bounds);
        }
    }
}

impl<M> Preview<'_, M> {
    /// The big picture to show, and where
    fn bubble(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &cosmic::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<Bubble> {
        let cells = cells(layout);
        let (pointed, keyboard) = tree.state.downcast_ref::<State>().shown();
        let shown = if keyboard {
            // libcosmic's buttons keep the focus from the keyboard only: a
            // click takes it away
            let mut focused = Focused(None);
            self.rows.as_widget_mut().operate(
                &mut tree.children[0],
                layout,
                renderer,
                &mut focused,
            );
            let focused = focused.0?;
            cells
                .iter()
                .position(|cell| cell.contains(focused.center()))
        } else {
            pointed
        }?;
        let cell = *cells.get(shown)? + translation;
        // (a focused picture scrolled out of sight shows nothing)
        if !viewport.contains(cell.center()) {
            return None;
        }
        Some(Bubble {
            handle: self.big.get(shown)?.clone()?,
            cell,
            grid: layout.bounds() + translation,
            size: self.size,
        })
    }
}

impl<M> Widget<M, cosmic::Theme, cosmic::Renderer> for Preview<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.rows)]
    }

    fn diff(&mut self, tree: &mut Tree) {
        tree.diff_children(&mut [self.rows.as_widget_mut()]);
    }

    fn size(&self) -> Size<Length> {
        self.rows.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.rows.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &cosmic::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.rows
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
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
        self.rows.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &cosmic::Renderer,
        operation: &mut dyn Operation,
    ) {
        self.rows
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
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
        self.rows.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        let state = tree.state.downcast_mut::<State>();
        let before = state.shown();
        // The last one used wins: a key shows the keyboard's picture, a
        // move of the pointer the one under it
        match event {
            Event::Keyboard(keyboard::Event::KeyPressed { .. }) => state.keyboard = true,
            Event::Mouse(mouse::Event::CursorMoved { .. }) => state.keyboard = false,
            _ => {}
        }
        if let Event::Mouse(_)
        | Event::Touch(_)
        | Event::Window(window::Event::RedrawRequested(_)) = event
        {
            let pointed = pointed(
                &cells(layout),
                layout.bounds(),
                cursor.position(),
                state.pointed,
            );
            if pointed != state.pointed {
                state.pointed = pointed;
                // Once shown, it follows the pointer at once
                if !state.open {
                    state.since = pointed.map(|_| Instant::now());
                }
                if pointed.is_none() {
                    state.open = false;
                }
            }
            if let (false, Some(since)) = (state.open, state.since) {
                if since.elapsed() >= DELAY {
                    state.open = true;
                } else {
                    shell.request_redraw_at(since + DELAY);
                }
            }
        }
        // The big picture is laid out again with the page, so that it is
        // never drawn where the one before was
        if state.shown() != before {
            shell.invalidate_layout();
            shell.request_redraw();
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
        self.rows.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &cosmic::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, cosmic::Theme, cosmic::Renderer>> {
        let bubble = self
            .bubble(tree, layout, renderer, viewport, translation)
            .map(|bubble| overlay::Element::new(Box::new(bubble)));
        let rows = self.rows.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        );
        match (rows, bubble) {
            (Some(rows), Some(bubble)) => {
                Some(overlay::Group::with_children(vec![rows, bubble]).overlay())
            }
            (rows, bubble) => rows.or(bubble),
        }
    }

    // Screen readers read the buttons (a picture's name), not the big one
    fn a11y_nodes(
        &self,
        layout: Layout<'_>,
        state: &Tree,
        cursor: mouse::Cursor,
    ) -> iced_accessibility::A11yTree {
        self.rows
            .as_widget()
            .a11y_nodes(layout, &state.children[0], cursor)
    }
}

/// The big picture over the page
struct Bubble {
    handle: image::Handle,
    cell: Rectangle,
    grid: Rectangle,
    size: f32,
}

/// What the big picture's ring and shadow take around it
const HALO: f32 = RIM + SHADOW_BLUR + SHADOW_DROP;

impl<M> overlay::Overlay<M, cosmic::Theme, cosmic::Renderer> for Bubble {
    // With its ring and shadow, which an overlay's own place clips; nothing
    // when the window has no room for it
    fn layout(&mut self, _renderer: &cosmic::Renderer, bounds: Size) -> layout::Node {
        match place(self.cell, self.grid, bounds, self.size) {
            Some(place) => {
                layout::Node::new(place.expand(HALO).size()).move_to(place.expand(HALO).position())
            }
            None => layout::Node::new(Size::ZERO),
        }
    }

    fn draw(
        &self,
        renderer: &mut cosmic::Renderer,
        theme: &cosmic::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
    ) {
        let bounds = layout.bounds();
        if bounds.width < self.size {
            return;
        }
        // On whole pixels of the screen, for a sharp picture
        let scale = if style.scale_factor > 0.0 {
            style.scale_factor as f32
        } else {
            1.0
        };
        let snap = |v: f32| (v * scale).round() / scale;
        let picture = Rectangle::new(
            Point::new(snap(bounds.x + HALO), snap(bounds.y + HALO)),
            Size::new(self.size, self.size),
        );
        let ring = picture.expand(RIM);
        let cosmic = theme.cosmic();
        // The theme's shade, darker: the picture stands above a page
        let mut shade = cosmic.shade;
        shade.alpha = 0.55;
        renderer.fill_quad(
            renderer::Quad {
                bounds: ring,
                border: Border {
                    radius: (ring.width / 2.0).into(),
                    ..Border::default()
                },
                shadow: Shadow {
                    color: shade.into(),
                    offset: Vector::new(0.0, SHADOW_DROP),
                    blur_radius: SHADOW_BLUR,
                },
                snap: true,
            },
            Background::Color(cosmic.bg_color().into()),
        );
        renderer.draw_image(image::Image::new(self.handle.clone()), picture, picture);
    }
}

#[cfg(test)]
mod tests {
    use super::{GAP, MARGIN, place, pointed};
    use cosmic::iced::core::{Point, Rectangle, Size};

    fn rect(x: f32, y: f32, width: f32, height: f32) -> Rectangle {
        Rectangle::new(Point::new(x, y), Size::new(width, height))
    }

    #[test]
    fn pointed_picture() {
        // Two pictures of 48 px, 6 px apart
        let cells = [
            rect(100.0, 300.0, 48.0, 48.0),
            rect(154.0, 300.0, 48.0, 48.0),
        ];
        let grid = rect(100.0, 300.0, 102.0, 48.0);
        let at = |x, y| Some(Point::new(x, y));
        assert_eq!(pointed(&cells, grid, at(120.0, 320.0), None), Some(0));
        assert_eq!(pointed(&cells, grid, at(160.0, 320.0), Some(0)), Some(1));
        // Between the two, the one before stays
        assert_eq!(pointed(&cells, grid, at(150.0, 320.0), Some(1)), Some(1));
        assert_eq!(pointed(&cells, grid, at(150.0, 320.0), None), None);
        // Out of the grid, or no pointer: none
        assert_eq!(pointed(&cells, grid, at(150.0, 290.0), Some(1)), None);
        assert_eq!(pointed(&cells, grid, None, Some(1)), None);
    }

    #[test]
    fn big_picture_places() {
        let window = Size::new(1000.0, 760.0);
        let grid = rect(300.0, 400.0, 592.0, 102.0);
        // Above the grid, over the picture's column
        let cell = rect(500.0, 454.0, 48.0, 48.0);
        let place_of = |cell, grid| place(cell, grid, window, 144.0);
        assert_eq!(
            place_of(cell, grid),
            Some(rect(452.0, 400.0 - GAP - 144.0, 144.0, 144.0))
        );
        // Kept inside the window, on the left and on the right
        let first = rect(10.0, 400.0, 48.0, 48.0);
        assert_eq!(place_of(first, grid).map(|place| place.x), Some(MARGIN));
        let last = rect(950.0, 400.0, 48.0, 48.0);
        assert_eq!(
            place_of(last, grid).map(|place| place.x),
            Some(1000.0 - MARGIN - 144.0)
        );
        // Below the grid when there is no room above
        let high = rect(300.0, 100.0, 592.0, 102.0);
        let cell = rect(500.0, 100.0, 48.0, 48.0);
        assert_eq!(
            place_of(cell, high).map(|place| place.y),
            Some(100.0 + 102.0 + GAP)
        );
        // Nowhere in a window too low for it
        let low = Size::new(1000.0, 300.0);
        assert_eq!(place(cell, high, low, 144.0), None);
    }
}
