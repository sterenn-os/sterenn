//! A tooltip that keeps its content in the accessibility tree, with its name:
//! libcosmic's own leaves it out. That one lies on an empty space here, as
//! large as the content and over it.

use cosmic::iced::core::widget::{Operation, Tree};
use cosmic::iced::core::{
    Clipboard, Element, Event, Layout, Length, Rectangle, Shell, Size, Vector, Widget, layout,
    mouse, overlay, renderer,
};
use cosmic::widget::{self, tooltip::Position};
use std::borrow::Cow;
use std::time::Duration;

/// The wait of a tooltip that covers something, or on a large target: the
/// pointer that only crosses it does not open it
pub const A_MOMENT: Duration = Duration::from_millis(400);

/// `content`, with `words` under it while the pointer is on it
pub fn under<'a, M: 'a>(
    content: impl Into<cosmic::Element<'a, M>>,
    words: impl Into<Cow<'a, str>> + 'a,
) -> cosmic::Element<'a, M> {
    let words = widget::text::body(words);
    beside(content, words, Position::Bottom, Duration::ZERO)
}

/// The same above it, as the tooltip of an icon button
pub fn above<'a, M: 'a>(
    content: impl Into<cosmic::Element<'a, M>>,
    words: impl Into<Cow<'a, str>> + 'a,
) -> cosmic::Element<'a, M> {
    let words = widget::text(words).size(14);
    beside(content, words, Position::Top, Duration::ZERO)
}

/// The same at its left, past the `over` pixels that lie before it. It
/// waits: in a narrow window it covers what comes before them
pub fn before<'a, M: 'a>(
    content: impl Into<cosmic::Element<'a, M>>,
    words: impl Into<Cow<'a, str>> + 'a,
    over: f32,
) -> cosmic::Element<'a, M> {
    let words = widget::text::body(words);
    around(content, words, Position::Left, A_MOMENT, over)
}

/// `content`, with `tip` beside it once the pointer has been on it for `delay`
pub fn beside<'a, M: 'a>(
    content: impl Into<cosmic::Element<'a, M>>,
    tip: impl Into<cosmic::Element<'a, M>>,
    position: Position,
    delay: Duration,
) -> cosmic::Element<'a, M> {
    around(content, tip, position, delay, 0.0)
}

fn around<'a, M: 'a>(
    content: impl Into<cosmic::Element<'a, M>>,
    tip: impl Into<cosmic::Element<'a, M>>,
    position: Position,
    delay: Duration,
    gap: f32,
) -> cosmic::Element<'a, M> {
    let nothing = widget::space::Space::new()
        .width(Length::Fill)
        .height(Length::Fill);
    Element::new(Tip {
        content: content.into(),
        tip: widget::tooltip(nothing, tip, position)
            .delay(delay)
            .gap(gap)
            .into(),
    })
}

struct Tip<'a, M> {
    content: cosmic::Element<'a, M>,
    tip: cosmic::Element<'a, M>,
}

impl<M> Widget<M, cosmic::Theme, cosmic::Renderer> for Tip<'_, M> {
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content), Tree::new(&self.tip)]
    }

    fn diff(&mut self, tree: &mut Tree) {
        tree.diff_children(&mut [&mut self.content, &mut self.tip]);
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
        let [content, tip] = &mut tree.children[..] else {
            unreachable!("two children");
        };
        let content = self
            .content
            .as_widget_mut()
            .layout(content, renderer, limits);
        let size = content.size();
        let over = layout::Limits::new(Size::ZERO, size);
        let tip = self.tip.as_widget_mut().layout(tip, renderer, &over);
        layout::Node::with_children(size, vec![content, tip])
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
        let (tree, layout) = (&tree.children[0], layout.child(0));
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
        let (tree, layout) = (&mut tree.children[0], layout.child(0));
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
        for ((part, tree), layout) in [&mut self.tip, &mut self.content]
            .into_iter()
            .zip(tree.children.iter_mut().rev())
            .zip([layout.child(1), layout.child(0)])
        {
            part.as_widget_mut().update(
                tree, event, layout, cursor, renderer, clipboard, shell, viewport,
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
        let (tree, layout) = (&tree.children[0], layout.child(0));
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
        let shown: Vec<_> = [&mut self.content, &mut self.tip]
            .into_iter()
            .zip(&mut tree.children)
            .zip(layout.children())
            .filter_map(|((part, tree), layout)| {
                part.as_widget_mut()
                    .overlay(tree, layout, renderer, viewport, translation)
            })
            .collect();
        (!shown.is_empty()).then(|| overlay::Group::with_children(shown).overlay())
    }

    fn a11y_nodes(
        &self,
        layout: Layout<'_>,
        tree: &Tree,
        cursor: mouse::Cursor,
    ) -> iced_accessibility::A11yTree {
        let (tree, layout) = (&tree.children[0], layout.child(0));
        self.content.as_widget().a11y_nodes(layout, tree, cursor)
    }

    fn drag_destinations(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        renderer: &cosmic::Renderer,
        dnd_rectangles: &mut cosmic::iced::core::clipboard::DndDestinationRectangles,
    ) {
        let (tree, layout) = (&tree.children[0], layout.child(0));
        self.content
            .as_widget()
            .drag_destinations(tree, layout, renderer, dnd_rectangles);
    }
}
