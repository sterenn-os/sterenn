//! An app's toasts (libcosmic's), whose Undo the keyboard reaches too: the
//! toaster lets no key go to the buttons of its toasts, so Ctrl + Z does
//! what the newest Undo on screen does (docs/interface.md). A toast stays for
//! as long as the pointer is over it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use cosmic::iced::core::widget::{Tree, tree};
use cosmic::iced::core::{
    Clipboard, Event, Layout, Length, Rectangle, Shell, Size, Vector, Widget, layout, mouse,
    overlay, renderer,
};
use cosmic::widget::toaster::{self, Toast, ToastId};
use cosmic::{Element, Task};
use tokio::sync::watch;

use crate::i18n::tr;

/// How long a toast with a button stays: the time to read it, then to reach
/// its button
pub const TO_REACH: Duration = Duration::from_secs(30);

/// How long a toast whose time is up stays once the pointer has left it
const AFTER_POINTER: Duration = Duration::from_secs(2);

/// The Undo button of a toast, with the key that does the same
pub const UNDO: &str = "Undo (Ctrl + Z)";

/// How long a toast with no button stays: twice as long for a long text
pub fn to_read(text: &str) -> Duration {
    Duration::from_secs(if text.chars().count() > 40 { 10 } else { 5 })
}

pub struct Toasts<M> {
    shown: toaster::Toasts<M>,
    /// What the Undo buttons on screen send, the newest first: each button
    /// gives its message as it is drawn
    undo: Rc<RefCell<Vec<M>>>,
    on_close: fn(ToastId) -> M,
    pointed: Pointer,
}

/// The pointer, and the toasts
struct Pointer {
    /// Whether it is over them
    over: watch::Sender<bool>,
    /// The last event was a finger's, whose place is kept although it left
    finger: Cell<bool>,
}

impl Pointer {
    /// (with no toast yet too: a tap can bring one where the finger was)
    fn moves(&self, event: &Event) {
        match event {
            Event::Touch(_) => self.finger.set(true),
            Event::Mouse(_) => self.finger.set(false),
            _ => {}
        }
    }

    fn is_over(&self, now: bool) {
        self.over
            .send_if_modified(|before| std::mem::replace(before, now) != now);
    }
}

impl<M: Clone + Send + 'static> Toasts<M> {
    pub fn new(on_close: fn(ToastId) -> M) -> Self {
        Toasts {
            shown: toaster::Toasts::new(on_close),
            undo: Rc::default(),
            on_close,
            pointed: Pointer {
                over: watch::Sender::new(false),
                finger: Cell::new(false),
            },
        }
    }

    /// `toast` with its Undo button, which sends `undo`'s message
    pub fn with_undo(&self, toast: Toast<M>, undo: impl Fn(ToastId) -> M + 'static) -> Toast<M> {
        let drawn = Rc::clone(&self.undo);
        toast
            .action(tr(UNDO).to_owned(), move |id| {
                let message = undo(id);
                drawn.borrow_mut().push(message.clone());
                message
            })
            .duration(TO_REACH)
    }

    /// Shows `toast`. Its close comes once its time is up and the pointer is
    /// elsewhere
    pub fn push(&mut self, toast: Toast<M>) -> Task<M> {
        let pointed = self.pointed.over.subscribe();
        self.shown.push(toast).then(move |close| {
            let left = left(pointed.clone());
            Task::future(async move {
                left.await;
                close
            })
        })
    }

    /// The same, but its close comes at once: that message alone has its id
    /// (`closes` is then for its time)
    pub fn push_known(&mut self, toast: Toast<M>) -> Task<M> {
        self.shown.push(toast.duration(Duration::ZERO))
    }

    /// The close of a toast shown by `push_known`, after `stays`
    pub fn closes(&self, id: ToastId, stays: Duration) -> Task<M> {
        let (pointed, on_close) = (self.pointed.over.subscribe(), self.on_close);
        Task::future(async move {
            tokio::time::sleep(stays).await;
            left(pointed).await;
            on_close(id)
        })
    }

    pub fn remove(&mut self, id: ToastId) {
        self.shown.remove(id);
    }

    /// What the Undo buttons on screen send
    pub fn undos(&self) -> Vec<M> {
        self.undo.borrow().clone()
    }

    /// The window's page, with its toasts over it and the keys every window
    /// has (space_key.rs)
    pub fn over<'a>(&'a self, page: impl Into<Element<'a, M>>) -> Element<'a, M> {
        self.undo.borrow_mut().clear();
        let page = self.beside(page);
        let newest = self.undo.borrow().first().cloned();
        crate::space_key::with_undo(page, newest)
    }

    /// `page` with the toasts over it, without the keys. The toaster is beside
    /// the page, not around it: it would leave the page out of the
    /// accessibility tree. It takes no room, its toasts show at the bottom of
    /// the window.
    pub fn beside<'a>(&'a self, page: impl Into<Element<'a, M>>) -> Element<'a, M> {
        let page = page.into();
        let size = page.as_widget().size_hint();
        let nothing = cosmic::widget::space::vertical().height(0.0);
        let toasts = Element::new(Pointed {
            toasts: toaster::toaster(&self.shown, nothing),
            pointed: &self.pointed,
        });
        // (`push` would leave out what takes no room)
        cosmic::iced::widget::Column::from_vec(vec![page, toasts])
            .width(size.width)
            .height(size.height)
            .into()
    }
}

/// Once the pointer is no longer over the toasts, for a moment
async fn left(mut pointed: watch::Receiver<bool>) {
    while *pointed.borrow() {
        if pointed.wait_for(|pointed| !pointed).await.is_err() {
            return;
        }
        tokio::time::sleep(AFTER_POINTER).await;
    }
}

/// The toaster, which tells whether the pointer is over its toasts. It shows
/// nothing itself: they are its overlay
struct Pointed<'a, M> {
    toasts: Element<'a, M>,
    pointed: &'a Pointer,
}

impl<M> Widget<M, cosmic::Theme, cosmic::Renderer> for Pointed<'_, M> {
    fn tag(&self) -> tree::Tag {
        self.toasts.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.toasts.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.toasts.as_widget().children()
    }

    fn diff(&mut self, tree: &mut Tree) {
        self.toasts.as_widget_mut().diff(tree);
    }

    fn size(&self) -> Size<Length> {
        self.toasts.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &cosmic::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.toasts.as_widget_mut().layout(tree, renderer, limits)
    }

    fn update(
        &mut self,
        _: &mut Tree,
        event: &Event,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &cosmic::Renderer,
        _: &mut dyn Clipboard,
        _: &mut Shell<'_, M>,
        _: &Rectangle,
    ) {
        self.pointed.moves(event);
    }

    fn draw(
        &self,
        _: &Tree,
        _: &mut cosmic::Renderer,
        _: &cosmic::Theme,
        _: &renderer::Style,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &cosmic::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, cosmic::Theme, cosmic::Renderer>> {
        let toasts = self.toasts.as_widget_mut();
        let toasts = toasts.overlay(tree, layout, renderer, viewport, translation);
        if toasts.is_none() {
            self.pointed.is_over(false);
        }
        toasts.map(|toasts| {
            overlay::Element::new(Box::new(PointedOver {
                toasts,
                pointed: self.pointed,
            }))
        })
    }
}

/// The toasts as they show
struct PointedOver<'a, M> {
    toasts: overlay::Element<'a, M, cosmic::Theme, cosmic::Renderer>,
    pointed: &'a Pointer,
}

impl<M> overlay::Overlay<M, cosmic::Theme, cosmic::Renderer> for PointedOver<'_, M> {
    fn layout(&mut self, renderer: &cosmic::Renderer, bounds: Size) -> layout::Node {
        self.toasts.as_overlay_mut().layout(renderer, bounds)
    }

    fn draw(
        &self,
        renderer: &mut cosmic::Renderer,
        theme: &cosmic::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
    ) {
        let toasts = self.toasts.as_overlay();
        toasts.draw(renderer, theme, style, layout, cursor);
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
        self.pointed.moves(event);
        let over = !self.pointed.finger.get() && cursor.is_over(layout.bounds());
        self.pointed.is_over(over);
        let toasts = self.toasts.as_overlay_mut();
        toasts.update(event, layout, cursor, renderer, clipboard, shell);
    }

    fn mouse_interaction(
        &self,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &cosmic::Renderer,
    ) -> mouse::Interaction {
        let toasts = self.toasts.as_overlay();
        toasts.mouse_interaction(layout, cursor, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        layout: Layout<'b>,
        renderer: &cosmic::Renderer,
    ) -> Option<overlay::Element<'b, M, cosmic::Theme, cosmic::Renderer>> {
        self.toasts.as_overlay_mut().overlay(layout, renderer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug, PartialEq)]
    enum Message {
        Close(ToastId),
        Undo(ToastId, u8),
        Open,
    }

    /// The Undo that Ctrl + Z would do
    fn newest(toasts: &Toasts<Message>) -> Option<u8> {
        let _page = toasts.over(cosmic::widget::text("A page"));
        match toasts.undo.borrow().first() {
            Some(Message::Undo(_, n)) => Some(*n),
            _ => None,
        }
    }

    #[test]
    fn the_newest_undo_on_screen() {
        let mut toasts = Toasts::new(Message::Close);
        assert_eq!(newest(&toasts), None);
        for n in [1, 2] {
            let toast = toasts.with_undo(Toast::new("Removed"), move |id| Message::Undo(id, n));
            let _ = toasts.push(toast);
            assert_eq!(newest(&toasts), Some(n));
        }
        // A toast with no button, then another button: neither is an Undo
        let _ = toasts.push(Toast::new("Copied"));
        let _ = toasts.push(Toast::new("Added").action("Open".to_owned(), |_| Message::Open));
        assert_eq!(newest(&toasts), Some(2));
        // Once it is done or closed, the one before
        let Some(Message::Undo(id, 2)) = toasts.undo.borrow().first().cloned() else {
            panic!("no Undo");
        };
        toasts.remove(id);
        assert_eq!(newest(&toasts), Some(1));
        assert_eq!(toasts.undos().len(), 1);
    }
}
