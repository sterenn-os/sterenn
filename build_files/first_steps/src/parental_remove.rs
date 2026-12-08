// Parental controls: "Remove the rules", at the end of a child's
// Applications tab, once the child has grown up. The account becomes a
// standard one again: sterenn-parental-helper erases its rules and
// what the service kept about it. The account itself stays.

use super::*;

#[derive(Clone, Debug)]
pub(super) enum Remove {
    /// The button: asks first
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
            Remove::Ask(user) => self.removing = Some(user),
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
                        self.page = Page::Home;
                        return self.reload();
                    }
                    Some(Err(failure)) => {
                        self.card = Some(Card::new(
                            tr("Remove the rules"),
                            failure,
                            Retry::Remove(user),
                        ));
                    }
                    None => {}
                }
            }
        }
        Task::none()
    }

    /// Its row, under the child's account: not an everyday action, so not
    /// in the page's header. Not while its rules are being saved: they
    /// would come back after being erased.
    pub(super) fn remove_row<'a>(&self, account: &Account) -> Option<Element<'a, Message>> {
        account.rules.as_ref()?;
        let ready = !self.saving && !self.busy;
        Some(
            settings::item_row(vec![
                avatar(account, 32),
                two_lines(
                    tr("Remove the rules"),
                    fill(
                        tr("When {} has grown up: their account becomes a standard account, with no limit or filter."),
                        &account.name,
                    ),
                ),
                widget::button::standard(tr("Remove…"))
                    .on_press_maybe(
                        ready.then(|| Message::Remove(Remove::Ask(account.user.clone()))),
                    )
                    .into(),
            ])
            .spacing(theme::spacing().space_s)
            .into(),
        )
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
                    tr("The account becomes a standard account, with no time limit, no web filter and no applications to validate."),
                    tr("Its rules, its screen time and its history are erased. The account, its files and its applications stay."),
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
