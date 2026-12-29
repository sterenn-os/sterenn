//! An app's toasts (libcosmic's), whose Undo the keyboard reaches too: the
//! toaster lets no key go to the buttons of its toasts, so Ctrl + Z does
//! what the newest Undo on screen does (docs/interface.md).

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use cosmic::widget::toaster::{self, Toast, ToastId};
use cosmic::{Element, Task};

use crate::i18n::tr;

/// How long a toast with a button stays: the time to read it, then to reach
/// its button
pub const TO_REACH: Duration = Duration::from_secs(30);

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
}

impl<M: Clone + Send + 'static> Toasts<M> {
    pub fn new(on_close: fn(ToastId) -> M) -> Self {
        Toasts {
            shown: toaster::Toasts::new(on_close),
            undo: Rc::default(),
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

    pub fn push(&mut self, toast: Toast<M>) -> Task<M> {
        self.shown.push(toast)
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
        let page = over(&self.shown, page);
        let newest = self.undo.borrow().first().cloned();
        crate::space_key::with_undo(page, newest)
    }
}

/// `page` with `toasts` over it. The toaster is beside the page, not around
/// it: it would leave the page out of the accessibility tree. It takes no
/// room, its toasts show at the bottom of the window.
pub fn over<'a, M: Clone + 'static>(
    toasts: &'a toaster::Toasts<M>,
    page: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let page = page.into();
    let size = page.as_widget().size_hint();
    let nothing = cosmic::widget::space::vertical().height(0.0);
    // (`push` would leave out what takes no room)
    cosmic::iced::widget::Column::from_vec(vec![page, toaster::toaster(toasts, nothing)])
        .width(size.width)
        .height(size.height)
        .into()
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
