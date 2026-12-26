// Parental controls: in the child's "More time" window, a parent chooses
// their account and types their password, in a step of the window, as for
// the parental code (parental_code_view.rs): the parent's own choice, and
// typed in this window rather than in a dialog of the session. The service
// checks it, with tries of its own (parental_code_check.rs): wrong codes do
// not keep a parent waiting.

use super::*;
use crate::i18n::tr_n;
use parental_code_view::{Check, CodeMessage, error_caption};
use std::ffi::{c_int, c_ulong};

unsafe extern "C" {
    fn prctl(option: c_int, ...) -> c_int;
}
const PR_SET_DUMPABLE: c_int = 4;

/// The other programs of the child's session cannot read this window's
/// memory (a debugger, /proc/<pid>/mem), and no core dump keeps it: from
/// the start in the child's windows, again at the password step
pub(super) fn keep_private() {
    // SAFETY: PR_SET_DUMPABLE takes one integer and changes only a flag of
    // this process
    if unsafe { prctl(PR_SET_DUMPABLE, 0 as c_ulong) } != 0 {
        eprintln!("prctl: {}", std::io::Error::last_os_error());
    }
}

/// Writes over a password once it is no longer needed, rather than leave
/// it in freed memory
pub(super) fn forget(mut secret: String) {
    wipe(&mut secret);
}

fn wipe(secret: &mut String) {
    // SAFETY: zeros keep the text valid UTF-8
    for byte in unsafe { secret.as_mut_vec() } {
        // SAFETY: a byte of the string's own buffer
        unsafe { std::ptr::write_volatile(byte, 0) };
    }
    std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
}

impl App {
    /// The password step, for the amount chosen
    pub(super) fn open_password_step(&mut self) -> Task<Message> {
        keep_private();
        self.code.step = false;
        self.code.typed.clear();
        self.code.password = Some((None, String::new()));
        self.code.answer = None;
        widget::text_input::focus(password_id())
    }

    /// The parents who can give time: the administrators
    pub(super) fn parents(&self) -> Vec<&Account> {
        self.accounts
            .iter()
            .filter(|account| account.admin)
            .collect()
    }

    /// The parent chosen, or the first one
    pub(super) fn parent_chosen(&self) -> Option<&Account> {
        let parents = self.parents();
        let chosen = self
            .code
            .password
            .as_ref()
            .and_then(|(chosen, _)| chosen.as_ref());
        parents
            .iter()
            .find(|parent| Some(&parent.user) == chosen)
            .or(parents.first())
            .copied()
    }

    /// The child's window, second step: a parent's account and password
    pub(super) fn password_step<'a>(
        &'a self,
        picture: Element<'a, Message>,
        name: &str,
    ) -> Element<'a, Message> {
        let cosmic_theme::Spacing {
            space_xxs,
            space_xs,
            space_s,
            space_m,
            ..
        } = theme::spacing();
        let typed = self
            .code
            .password
            .as_ref()
            .map_or("", |(_, typed)| typed.as_str());
        let parents = self.parents();
        let chosen = self.parent_chosen().map(|parent| parent.user.clone());
        let waiting = self.code.password_wait.active();
        // One row per parent, with a choice when there are several
        let mut list = settings::section();
        for parent in &parents {
            let mut row = widget::row::with_capacity(3)
                .spacing(space_s)
                .align_y(Alignment::Center)
                .push(avatar(parent, 32))
                .push(style::row_title(parent.name.clone()).width(Length::Fill));
            if parents.len() > 1 {
                let user = parent.user.clone();
                let selected = (chosen.as_ref() == Some(&parent.user)).then_some(true);
                row = row.push(widget::radio("", true, selected, move |_| {
                    Message::Code(CodeMessage::Parent(user.clone()))
                }));
            }
            let row = settings::item_row(vec![row.into()]);
            // The whole row picks the parent, with the keyboard too
            list = list.add(if parents.len() > 1 {
                style::switch_row(
                    row,
                    parent.name.clone(),
                    (!self.busy).then(|| Message::Code(CodeMessage::Parent(parent.user.clone()))),
                )
            } else {
                Element::from(row)
            });
        }
        // As wide as the code's field
        let mut field = widget::secure_input("", typed.to_owned(), None, true)
            .id(password_id())
            .width(Length::Fixed(200.0));
        if !waiting && !self.busy {
            field = field
                .on_input(|typed| Message::Code(CodeMessage::Password(typed)))
                .on_submit(|_| Message::Code(CodeMessage::Confirm));
        }
        if matches!(self.code.answer, Some(Check::Wrong(_))) || waiting {
            field = field.error("");
        }
        let said: Element<'_, Message> = match (&self.code.answer, waiting) {
            (_, true) => error_caption(fill(
                tr("Too many tries. A new try is possible at {}."),
                &self.code.password_wait.clock,
            )),
            (Some(Check::Wrong(tries)), _) => error_caption(fill(
                tr_n(
                    "Wrong password. {} try left.",
                    "Wrong password. {} tries left.",
                    u64::from(*tries),
                ),
                &tries.to_string(),
            )),
            // The code is the safer way: the password is typed in a window
            // of the child's session
            _ => style::dim_caption(format!(
                "{} {}",
                match (parents.len(), parents.first()) {
                    (1, Some(parent)) => fill(tr("{} types their password."), &parent.name),
                    _ => tr("The parent chosen types their password.").to_owned(),
                },
                tr("On a child’s account, the parental code is safer.")
            ))
            .center()
            .width(Length::Fill)
            .into(),
        };
        let confirm: Element<'_, Message> = if self.busy {
            style::button_at_work(tr("Confirm"))
        } else {
            widget::button::suggested(tr("Confirm"))
                .on_press_maybe(
                    (!typed.is_empty() && chosen.is_some() && !waiting)
                        .then_some(Message::Code(CodeMessage::Confirm)),
                )
                .into()
        };
        let content = widget::column::with_capacity(7)
            .spacing(space_s)
            .padding([0, space_m])
            .align_x(Alignment::Center)
            .push(picture)
            .push(
                widget::column::with_capacity(2)
                    .spacing(space_xxs)
                    .push(
                        text::title3(tr("A parent’s password"))
                            .center()
                            .width(Length::Fill),
                    )
                    .push(
                        style::dim_caption(what_for(self, name))
                            .center()
                            .width(Length::Fill),
                    ),
            )
            .push(widget::space::vertical().height(space_xs))
            .push(list)
            .push(widget::space::vertical().height(space_xs))
            .push(field)
            .push(said);
        let buttons = widget::row::with_capacity(3)
            .spacing(space_s)
            .padding([space_s, space_m, space_m, space_m])
            .push(widget::space::horizontal().width(Length::Fill))
            .push(
                widget::button::standard(tr("Back"))
                    .on_press_maybe((!self.busy).then_some(Message::Code(CodeMessage::Back))),
            )
            .push(confirm);
        style::above_buttons(content, buttons, 460.0)
    }
}

/// "To give 30 min to Léa.", or the day without a limit
pub(super) fn what_for(app: &App, name: &str) -> String {
    if let Mode::Ask(item) = &app.mode {
        app.ask_what_for(item, name)
    } else if app.no_limit {
        fill(tr("To remove today’s limit for {}."), name)
    } else {
        tr("To give {time} to {name}.")
            .replace("{time}", &duration(u64::from(app.extra) * 60))
            .replace("{name}", name)
    }
}

/// Every text of the password step, for the translation check
pub(super) const TEXTS: &[&str] = &[
    "Use a parent’s password",
    "A parent’s password",
    "The parent chosen types their password.",
    "On a child’s account, the parental code is safer.",
    "{} types their password.",
    "Wrong password. {} try left.",
    "Wrong password. {} tries left.",
    "Too many tries. A new try is possible at {}.",
];

#[cfg(test)]
mod tests {
    #[test]
    fn a_password_is_written_over() {
        let mut secret = String::from("motdepasse·é");
        let length = secret.len();
        super::wipe(&mut secret);
        assert_eq!(secret.len(), length);
        assert!(secret.bytes().all(|byte| byte == 0));
    }
}
