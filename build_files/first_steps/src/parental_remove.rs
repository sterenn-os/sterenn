// Parental controls: "Remove the rules…", in the ⋯ menu of a child's page,
// once the child has grown up. The account becomes a standard one again:
// sterenn-parental-helper erases its rules and what the service kept about
// it. The account itself stays.

use super::*;
use sterenn_apps::menu_keys::{self, MenuKey};

/// The menu's width, as the Downloads window's line menus
const MENU_WIDTH: f32 = 250.0;

#[derive(Clone, Debug)]
pub(super) enum Remove {
    /// The ⋯ menu of a child's page: open (that child's), or closed
    Menu(Option<String>),
    /// A key while it is open (menu_keys.rs)
    Key(MenuKey),
    /// Its entry: asks first
    Ask(String),
    /// "Cancel"
    Keep,
    Confirm(String),
    /// Whether it worked (None: no password given)
    Done(String, Outcome),
}

impl App {
    pub(super) fn remove(&mut self, message: Remove) -> Task<Message> {
        match message {
            // The window's own Tab order waits while the menu is open: its
            // entry has the keyboard, the ⋯ button gets it back after
            Remove::Menu(user) => {
                self.core.set_keyboard_nav(user.is_none());
                let opens = user.is_some();
                let was = std::mem::replace(&mut self.menu, user);
                if opens {
                    return menu_keys::focus(0);
                }
                if was.is_some() && self.removing.is_none() {
                    return cosmic::iced::widget::operation::focus(more_id());
                }
            }
            Remove::Key(MenuKey::Close) => return self.remove(Remove::Menu(None)),
            Remove::Key(MenuKey::Run) => {
                if let Some(user) = self.menu.clone().filter(|_| !self.saving && !self.busy) {
                    return self.remove(Remove::Ask(user));
                }
            }
            // One entry: it keeps the keyboard
            Remove::Key(_) => return menu_keys::focus(0),
            Remove::Ask(user) => {
                self.removing = Some(user);
                return self.remove(Remove::Menu(None));
            }
            Remove::Keep => self.removing = None,
            Remove::Confirm(user) => {
                self.removing = None;
                self.card = None;
                self.busy = true;
                let args = vec![HELPER.to_owned(), "remove".to_owned(), user.clone()];
                return Task::perform(failure::run("pkexec", args, None), move |result| {
                    cosmic::Action::App(Message::Remove(Remove::Done(user.clone(), result)))
                });
            }
            Remove::Done(user, result) => {
                self.busy = false;
                match result {
                    // The account is now under "Other accounts"
                    Some(Ok(())) => {
                        if let Some(account) = self.accounts.iter_mut().find(|a| a.user == user) {
                            account.rules = None;
                        }
                        if self.shown_user() == Some(user.as_str()) {
                            self.page = Page::Home;
                        }
                        return self.reload();
                    }
                    Some(Err(failure)) => {
                        self.failed(tr("Remove the rules"), failure, Retry::Remove(user));
                    }
                    None => {}
                }
            }
        }
        Task::none()
    }

    /// The ⋯ button of a child's page header, beside More time…: what is
    /// seldom done there, so that no tab grows for it. Not while its rules
    /// are being saved: they would come back after being erased.
    pub(super) fn more_menu<'a>(&self, account: &Account) -> Element<'a, Message> {
        let user = account.user.clone();
        let open = self.menu.as_ref() == Some(&user);
        let button = widget::button::icon(widget::icon::from_name("view-more-symbolic"))
            .name(tr("More actions"))
            .id(more_id())
            .on_press(Message::Remove(Remove::Menu((!open).then(|| user.clone()))));
        let button = sterenn_apps::tip::above(button, tr("More actions"));
        if !open {
            return button;
        }
        let ready = !self.saving && !self.busy;
        let entry = widget::button::custom(text::body(tr("Remove the rules…")))
            .id(menu_keys::entry(0))
            .class(theme::Button::MenuItem)
            .padding([8, 16])
            .width(Length::Fill)
            .on_press_maybe(ready.then(|| Message::Remove(Remove::Ask(user))));
        widget::popover(button)
            .popup(
                widget::container(entry)
                    .padding([8, 0])
                    .width(MENU_WIDTH)
                    .class(theme::Container::Dropdown),
            )
            .on_close(Message::Remove(Remove::Menu(None)))
            // Right edges aligned, just under the 32 px button
            .position(widget::popover::Position::Point(cosmic::iced::Point::new(
                32.0 - MENU_WIDTH,
                36.0,
            )))
            .into()
    }

    /// The keys of the ⋯ menu while it is open
    pub(super) fn menu_keys(&self) -> cosmic::iced::Subscription<Message> {
        match self.menu {
            Some(_) => menu_keys::keys().map(|key| Message::Remove(Remove::Key(key))),
            None => cosmic::iced::Subscription::none(),
        }
    }

    /// The question, in a dialog over the page
    pub(super) fn remove_dialog(&self) -> Option<Element<'_, Message>> {
        let user = self.removing.as_ref()?;
        let account = self.account(user)?;
        Some(
            widget::dialog()
                .title(fill(tr("Remove the rules of {}?"), &account.name))
                .body(format!(
                    "{}\n\n{}",
                    tr("The account becomes a standard account, with no time limit, no web filter and no apps to validate."),
                    tr("Its rules, its screen time and its history are erased. The account, its files and its apps stay."),
                ))
                .primary_action(
                    widget::button::destructive(tr("Remove the rules"))
                        .on_press(Message::Remove(Remove::Confirm(user.clone()))),
                )
                .secondary_action(
                    widget::button::standard(tr("Cancel"))
                        .on_press(Message::Remove(Remove::Keep)),
                )
                .into(),
        )
    }
}

/// The ⋯ button (one per page)
fn more_id() -> widget::Id {
    widget::Id::new("more-actions")
}
