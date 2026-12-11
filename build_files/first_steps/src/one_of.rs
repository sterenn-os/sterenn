// One of several contents in the same place, as high as the tallest of
// them: what explains the choice picked above it changes, and the rows under
// it stay where they are. Only the one shown is drawn and read by screen
// readers. `at_least` is the same with a room that is never shown: a row's
// text as high in every state.

use cosmic::iced::core::widget::{Operation, Tree};
use cosmic::iced::core::{
    Clipboard, Element, Event, Layout, Length, Point, Rectangle, Shell, Size, Widget, layout,
    mouse, renderer,
};

/// `contents[shown]`, in a place as high as the tallest of `contents`
pub fn one_of<'a, M: 'a>(
    contents: Vec<cosmic::Element<'a, M>>,
    shown: usize,
) -> cosmic::Element<'a, M> {
    Element::new(OneOf {
        contents,
        shown,
        centered: false,
    })
}

/// `content`, centered in a place at least as high as `room`, which is
/// laid out in the same width but never drawn
pub fn at_least<'a, M: 'a>(
    content: cosmic::Element<'a, M>,
    room: cosmic::Element<'a, M>,
) -> cosmic::Element<'a, M> {
    Element::new(OneOf {
        contents: vec![content, room],
        shown: 0,
        centered: true,
    })
}

struct OneOf<'a, M> {
    contents: Vec<cosmic::Element<'a, M>>,
    shown: usize,
    /// The one shown in the middle of the place, else at its top
    centered: bool,
}

impl<'a, M> OneOf<'a, M> {
    /// The content shown, its state and its place
    fn shown<'b>(
        &'b self,
        tree: &'b Tree,
        layout: Layout<'b>,
    ) -> Option<(&'b cosmic::Element<'a, M>, &'b Tree, Layout<'b>)> {
        let content = self.contents.get(self.shown)?;
        let state = tree.children.get(self.shown)?;
        let place = layout.children().nth(self.shown)?;
        Some((content, state, place))
    }
}

impl<M> Widget<M, cosmic::Theme, cosmic::Renderer> for OneOf<'_, M> {
    fn children(&self) -> Vec<Tree> {
        self.contents.iter().map(Tree::new).collect()
    }

    fn diff(&mut self, tree: &mut Tree) {
        tree.diff_children(self.contents.as_mut_slice());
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
        let limits = limits.width(Length::Fill).height(Length::Shrink);
        // Each one laid out at the top, in the same width
        let mut nodes: Vec<layout::Node> = self
            .contents
            .iter_mut()
            .zip(&mut tree.children)
            .map(|(content, state)| content.as_widget_mut().layout(state, renderer, &limits))
            .collect();
        let height = nodes
            .iter()
            .map(|node| node.size().height)
            .fold(0.0, f32::max);
        if self.centered
            && let Some(node) = nodes.get_mut(self.shown)
        {
            let top = (height - node.size().height) / 2.0;
            node.move_to_mut(Point::new(0.0, top));
        }
        let size = limits.resolve(Length::Fill, Length::Shrink, Size::new(0.0, height));
        layout::Node::with_children(Size::new(size.width, height), nodes)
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
        if let Some((content, state, place)) = self.shown(tree, layout) {
            content
                .as_widget()
                .draw(state, renderer, theme, style, place, cursor, viewport);
        }
    }

    // The one shown gets the events: a progress bar moves on to its value
    // as the window is drawn again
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
        let shown = self.shown;
        if let (Some(content), Some(state), Some(place)) = (
            self.contents.get_mut(shown),
            tree.children.get_mut(shown),
            layout.children().nth(shown),
        ) {
            content.as_widget_mut().update(
                state, event, place, cursor, renderer, clipboard, shell, viewport,
            );
        }
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &cosmic::Renderer,
        operation: &mut dyn Operation,
    ) {
        let shown = self.shown;
        if let (Some(content), Some(state), Some(place)) = (
            self.contents.get_mut(shown),
            tree.children.get_mut(shown),
            layout.children().nth(shown),
        ) {
            content
                .as_widget_mut()
                .operate(state, place, renderer, operation);
        }
    }

    // Screen readers read the one shown only
    fn a11y_nodes(
        &self,
        layout: Layout<'_>,
        state: &Tree,
        cursor: mouse::Cursor,
    ) -> iced_accessibility::A11yTree {
        self.shown(state, layout)
            .map(|(content, state, place)| content.as_widget().a11y_nodes(place, state, cursor))
            .unwrap_or_default()
    }
}
