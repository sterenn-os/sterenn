// The keys of an open "More actions" menu: the keyboard stays in it, as in
// the quick menu. Its first entry gets the focus when it opens. Tab and the
// arrows go from entry to entry, Escape closes it. Meanwhile the window's own
// Tab order is set aside (Core::set_keyboard_nav), else Tab would leave for
// the controls under the menu.

use cosmic::iced::keyboard::{self, key::Named};
use cosmic::iced::{Event, Subscription, Task, event};
use cosmic::widget::Id;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuKey {
    Next,
    Previous,
    /// Enter or Space with no entry focused
    Run,
    Close,
}

/// The keys, for an app's subscription while one of its menus is open
pub fn keys() -> Subscription<MenuKey> {
    event::listen_with(|event, status, _| {
        let Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) = event else {
            return None;
        };
        match key {
            keyboard::Key::Named(Named::ArrowDown) => Some(MenuKey::Next),
            keyboard::Key::Named(Named::ArrowUp) => Some(MenuKey::Previous),
            keyboard::Key::Named(Named::Tab) if modifiers.shift() => Some(MenuKey::Previous),
            keyboard::Key::Named(Named::Tab) => Some(MenuKey::Next),
            keyboard::Key::Named(Named::Escape) => Some(MenuKey::Close),
            // (a focused entry takes Enter itself)
            keyboard::Key::Named(Named::Enter) if status == event::Status::Ignored => {
                Some(MenuKey::Run)
            }
            key if crate::space_key::is_space(&key) && status == event::Status::Ignored => {
                Some(MenuKey::Run)
            }
            _ => None,
        }
    })
}

/// The id of a menu's entry, by its place among those that can be pressed
pub fn entry(at: usize) -> Id {
    Id::new(format!("menu-entry-{at}"))
}

/// Gives the keyboard to that entry
pub fn focus<T: Send + 'static>(at: usize) -> Task<T> {
    cosmic::iced::widget::operation::focus(entry(at))
}

/// The entry a key moves to, among `count`, round
pub fn step(at: usize, count: usize, key: MenuKey) -> usize {
    match (key, count) {
        (_, 0) => 0,
        (MenuKey::Next, _) => (at + 1) % count,
        (MenuKey::Previous, _) => (at + count - 1) % count,
        _ => at.min(count - 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keys_go_round_the_entries() {
        assert_eq!(step(0, 3, MenuKey::Next), 1);
        assert_eq!(step(2, 3, MenuKey::Next), 0);
        assert_eq!(step(0, 3, MenuKey::Previous), 2);
        assert_eq!(step(5, 3, MenuKey::Run), 2);
        assert_eq!(step(0, 0, MenuKey::Next), 0);
    }
}
