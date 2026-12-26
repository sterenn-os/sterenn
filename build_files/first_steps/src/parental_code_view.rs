// Parental controls: the parental code (parental_code.rs). The parent
// chooses it from the home page (its row under the parents), in a dialog. In the child's "More
// time" window, a parent then types it in a step of the same window, or
// their password (parental_password_view.rs). The service checks it
// (parental_code_check.rs).

use super::*;
use crate::i18n::tr_n;
use parental_password_view::forget;
use sterenn_apps::parental_code;

/// Gives more time once the code is checked (pkexec, no password)
const EXTEND_CODE: &str = "/usr/libexec/sterenn-parental-extend-code";

#[derive(Clone, Debug)]
pub(super) enum CodeMessage {
    /// The parent's dialog: opened, its two fields, saved, removed, closed,
    /// and whether that worked (true: saved)
    Open,
    First(String),
    Second(String),
    Save,
    Remove,
    Close,
    Done(bool, Outcome),
    /// The child's window: the code typed, confirmed, what the service
    /// said. Back to the amount
    Typed(String),
    Confirm,
    Checked(Check),
    Back,
    /// Or a parent's password: that step, the parent chosen, the password
    /// typed (confirmed and checked as the code)
    UsePassword,
    Parent(String),
    Password(String),
    /// When the window opens: until when a code, and a password, cannot be
    /// typed (unix times, 0: now), after too many wrong ones
    Waits(i64, i64),
}

/// What the service said of a code typed
#[derive(Clone, Debug)]
pub(super) enum Check {
    Given,
    /// Wrong, with this many tries left before a wait
    Wrong(u32),
    /// Too many wrong codes: none before this unix time
    Wait(i64),
    /// No code any more (removed meanwhile)
    NoCode,
    Failed(failure::Failure),
}

/// Too many wrong tries: none before this unix time
#[derive(Default)]
pub(super) struct Wait {
    until: i64,
    /// That time, "17:48" (read once, not at each drawing of the window)
    pub(super) clock: String,
}

impl Wait {
    fn new(until: i64) -> Self {
        Wait {
            until,
            clock: clock_at(until),
        }
    }

    pub(super) fn active(&self) -> bool {
        self.until > now_unix()
    }
}

#[derive(Default)]
pub(super) struct Code {
    /// The parent's dialog, when open: its two fields
    dialog: Option<(String, String)>,
    /// A code is chosen (read with the accounts, and when the dialog or the
    /// child's window opens)
    pub(super) exists: bool,
    /// The child's window: the code step shown, what is typed, and what
    /// the service said of the last code (or password)
    pub(super) step: bool,
    pub(super) typed: String,
    pub(super) answer: Option<Check>,
    /// The code and the passwords each have their own tries: a parent can
    /// still type their password after too many wrong codes
    pub(super) code_wait: Wait,
    pub(super) password_wait: Wait,
    /// The password step instead: the parent chosen (else the first one)
    /// and the password typed
    pub(super) password: Option<(Option<String>, String)>,
}

/// pkexec with the name of what is allowed, if any, then the code on its
/// standard input: the exit status says how it went
/// (sterenn-parental-extend-code)
async fn check(args: Vec<String>, name: String, code: String) -> Check {
    use tokio::io::AsyncWriteExt;
    let child = tokio::process::Command::new("pkexec")
        .args(&args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn();
    let mut child = match child {
        Ok(child) => child,
        Err(error) => return Check::Failed(failure::local(&format!("pkexec: {error}"))),
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(name.as_bytes()).await;
        let _ = stdin.write_all(code.as_bytes()).await;
        let _ = stdin.write_all(b"\n").await;
    }
    forget(code);
    let output = match child.wait_with_output().await {
        Ok(output) => output,
        Err(error) => return Check::Failed(failure::local(&format!("pkexec: {error}"))),
    };
    let said = String::from_utf8_lossy(&output.stdout);
    let number = said.trim();
    match output.status.code() {
        Some(0) => Check::Given,
        Some(10) => Check::Wrong(number.parse().unwrap_or(0)),
        Some(11) => Check::Wait(number.parse().unwrap_or(0)),
        Some(12) => Check::NoCode,
        _ => {
            let error = String::from_utf8_lossy(&output.stderr);
            eprintln!("{EXTEND_CODE}: {}\n{error}", output.status);
            Check::Failed(failure::local(&format!(
                "{error}\n{EXTEND_CODE}: {}",
                output.status
            )))
        }
    }
}

/// What was typed and cannot be taken, under the digits: in the warning
/// color, as under a field (style::with_field_error)
pub(super) fn error_caption<'a>(caption: String) -> Element<'a, Message> {
    warning_caption(caption).center().width(Length::Fill).into()
}

/// A caption in the warning color
pub(super) fn warning_caption<'a>(caption: String) -> widget::Text<'a, cosmic::Theme> {
    style::caption(caption).class(theme::Text::Custom(|theme| {
        cosmic::iced::widget::text::Style {
            color: Some(theme.cosmic().warning_color().into()),
            ..Default::default()
        }
    }))
}

/// The waits left by the wrong codes and passwords typed before, as the
/// window opens: without them, closing and opening it again would hide one
/// (the service would still refuse). None when the service cannot say.
pub(super) fn read_waits(user: String) -> Task<Message> {
    Task::perform(
        async move {
            let output = tokio::process::Command::new("pkexec")
                .args([EXTEND_CODE, "--waits", &user])
                .stdin(std::process::Stdio::null())
                .output()
                .await
                .ok()
                .filter(|output| output.status.success())?;
            let said = String::from_utf8_lossy(&output.stdout);
            let mut numbers = said.split_whitespace().map(str::parse::<i64>);
            Some((numbers.next()?.ok()?, numbers.next()?.ok()?))
        },
        |waits| match waits {
            Some((code, password)) => {
                cosmic::Action::App(Message::Code(CodeMessage::Waits(code, password)))
            }
            None => cosmic::Action::None,
        },
    )
}

/// The hour and minute of a unix time, today's time zone
fn clock_at(unix: i64) -> String {
    Now::read().map_or_else(String::new, |now| now.clock_of(unix))
}

impl App {
    pub(super) fn code_update(&mut self, message: CodeMessage) -> Task<Message> {
        match message {
            CodeMessage::Open => {
                self.code.exists = parental_code::has_code();
                self.code.dialog = Some((String::new(), String::new()));
                return widget::text_input::focus(new_code_id());
            }
            CodeMessage::First(typed) => {
                if let Some((first, _)) = &mut self.code.dialog {
                    *first = digits(typed);
                }
            }
            CodeMessage::Second(typed) => {
                if let Some((_, second)) = &mut self.code.dialog {
                    *second = digits(typed);
                }
            }
            CodeMessage::Close => self.code.dialog = None,
            CodeMessage::Save => {
                let Some((first, second)) = self.code.dialog.take() else {
                    return Task::none();
                };
                if !parental_code::valid(&first) || first != second {
                    self.code.dialog = Some((first, second));
                    return Task::none();
                }
                return self.code_change(vec!["set-code".to_owned()], Some(first), true);
            }
            CodeMessage::Remove => {
                self.code.dialog = None;
                return self.code_change(vec!["remove-code".to_owned()], None, false);
            }
            CodeMessage::Done(saved, result) => {
                self.busy = false;
                match result {
                    Some(Ok(())) => {
                        self.code.exists = saved;
                        let toast = self.toast(if saved {
                            "Parental code saved"
                        } else {
                            "Parental code removed"
                        });
                        // The check-up's wrong codes are dealt with
                        return Task::batch([toast, self.read_checkup()]);
                    }
                    Some(Err(failure)) => {
                        self.card = Some(Card::new(tr("Parental code"), failure, Retry::Code));
                    }
                    None => {}
                }
            }
            CodeMessage::Typed(typed) => {
                self.code.typed = digits(typed);
                self.forget_answer();
            }
            CodeMessage::UsePassword => return self.open_password_step(),
            CodeMessage::Waits(code, password) => {
                self.code.code_wait = Wait::new(code);
                self.code.password_wait = Wait::new(password);
            }
            CodeMessage::Parent(user) => {
                if let Some((chosen, typed)) = &mut self.code.password {
                    *chosen = Some(user);
                    forget(std::mem::take(typed));
                }
                self.forget_answer();
                return widget::text_input::focus(password_id());
            }
            CodeMessage::Password(password) => {
                if let Some((_, typed)) = &mut self.code.password {
                    let new = password.chars().filter(|c| *c != '\n').take(512).collect();
                    forget(std::mem::replace(typed, new));
                }
                forget(password);
                self.forget_answer();
            }
            CodeMessage::Confirm => {
                if self.busy {
                    return Task::none();
                }
                let mut args = vec![EXTEND_CODE.to_owned()];
                // The parent's password, or the code
                let secret = if self.code.password.is_some() {
                    let Some(parent) = self.parent_chosen().map(|parent| parent.user.clone())
                    else {
                        return Task::none();
                    };
                    match &mut self.code.password {
                        Some((_, typed)) if !typed.is_empty() => {
                            args.extend(["--parent".to_owned(), parent]);
                            std::mem::take(typed)
                        }
                        _ => return Task::none(),
                    }
                } else if parental_code::valid(&self.code.typed) {
                    std::mem::take(&mut self.code.typed)
                } else {
                    return Task::none();
                };
                self.busy = true;
                args.extend(self.extend_args());
                return Task::perform(check(args, self.extend_input(), secret), |answer| {
                    cosmic::Action::App(Message::Code(CodeMessage::Checked(answer)))
                });
            }
            CodeMessage::Checked(answer) => {
                self.busy = false;
                match answer {
                    Check::Given => sterenn_apps::quit(),
                    // Removed meanwhile: a parent's password
                    Check::NoCode => return self.open_password_step(),
                    Check::Failed(failure) => {
                        self.card = Some(Card::new(self.give_title(), failure, Retry::Give));
                    }
                    // Too many wrong ones: the wait of what was typed
                    Check::Wait(until) => {
                        self.code.answer = None;
                        if self.code.password.is_some() {
                            self.code.password_wait = Wait::new(until);
                        } else {
                            self.code.code_wait = Wait::new(until);
                        }
                    }
                    // Wrong: typed again at once
                    answer => {
                        self.code.answer = Some(answer);
                        return widget::text_input::focus(if self.code.password.is_some() {
                            password_id()
                        } else {
                            code_id()
                        });
                    }
                }
            }
            // From the password, back to the code when there is one
            CodeMessage::Back => {
                let password = self.code.password.take();
                let to_code = password.is_some() && parental_code::has_code();
                if let Some((_, typed)) = password {
                    forget(typed);
                }
                self.code.step = to_code;
                self.code.typed.clear();
                if to_code {
                    return widget::text_input::focus(code_id());
                }
            }
        }
        Task::none()
    }

    /// Something new typed or chosen: the last answer goes (a wait stays)
    fn forget_answer(&mut self) {
        self.code.answer = None;
    }

    /// The code step of the "More time" window, for the amount chosen
    pub(super) fn open_code_step(&mut self) -> Task<Message> {
        self.code.step = true;
        self.code.password = None;
        self.code.typed.clear();
        self.code.answer = None;
        widget::text_input::focus(code_id())
    }

    fn code_change(
        &mut self,
        args: Vec<String>,
        code: Option<String>,
        saved: bool,
    ) -> Task<Message> {
        self.busy = true;
        self.card = None;
        let mut command = vec![HELPER.to_owned()];
        command.extend(args);
        let input = code.map(|code| format!("{code}\n"));
        Task::perform(failure::run("pkexec", command, input), move |result| {
            cosmic::Action::App(Message::Code(CodeMessage::Done(saved, result)))
        })
    }

    /// The parent's dialog: the code twice. Once one is chosen, removing it
    pub(super) fn code_dialog(&self) -> Option<Element<'_, Message>> {
        let (first, second) = self.code.dialog.as_ref()?;
        let space_s = theme::spacing().space_s;
        let field = |value: &str, on_input: fn(String) -> CodeMessage| {
            widget::secure_input("", value.to_owned(), None, true)
                .on_input(move |typed| Message::Code(on_input(typed)))
                .on_submit(|_| Message::Code(CodeMessage::Save))
                .width(Length::Fixed(140.0))
        };
        let fields = settings::section()
            .add(
                settings::item_row(vec![
                    two_lines(
                        if self.code.exists {
                            tr("New code")
                        } else {
                            tr("Code")
                        },
                        tr("4 to 6 digits").to_owned(),
                    ),
                    field(first, CodeMessage::First).id(new_code_id()).into(),
                ])
                .spacing(space_s),
            )
            .add(
                settings::item_row(vec![
                    style::row_title(tr("Once more")).width(Length::Fill).into(),
                    field(second, CodeMessage::Second).into(),
                ])
                .spacing(space_s),
            );
        let different = second.len() >= first.len().max(parental_code::SHORTEST) && first != second;
        let note: Element<'_, Message> = if different {
            error_caption(tr("The two codes are not the same.").to_owned())
        } else {
            style::dim_caption(tr("Avoid your phone’s code and birth dates."))
                .center()
                .width(Length::Fill)
                .into()
        };
        let ready = parental_code::valid(first) && first == second && !self.busy;
        let mut dialog = widget::dialog()
            .title(if self.code.exists {
                tr("Parental code")
            } else {
                tr("Choose a parental code")
            })
            .body(if self.code.exists {
                tr("A code is chosen. It only gives more time to a child.")
            } else {
                tr("It only gives more time to a child.")
            })
            .control(
                widget::column::with_capacity(2)
                    .spacing(space_s)
                    .push(fields)
                    .push(note),
            )
            .primary_action(
                widget::button::suggested(tr("Save"))
                    .on_press_maybe(ready.then_some(Message::Code(CodeMessage::Save))),
            )
            .secondary_action(
                widget::button::standard(tr("Cancel")).on_press(Message::Code(CodeMessage::Close)),
            );
        if self.code.exists {
            dialog = dialog.tertiary_action(
                widget::button::standard(tr("Remove the code"))
                    .on_press_maybe((!self.busy).then_some(Message::Code(CodeMessage::Remove))),
            );
        }
        Some(dialog.into())
    }

    /// The child's window, second step: a parent types the code
    pub(super) fn code_step<'a>(
        &'a self,
        picture: Element<'a, Message>,
        name: &str,
    ) -> Element<'a, Message> {
        let cosmic_theme::Spacing {
            space_xxs,
            space_s,
            space_m,
            ..
        } = theme::spacing();
        let what = parental_password_view::what_for(self, name);
        let waiting = self.code.code_wait.active();
        let mut field = widget::secure_input("", self.code.typed.clone(), None, true)
            .id(code_id())
            .width(Length::Fixed(200.0));
        if !waiting && !self.busy {
            field = field
                .on_input(|typed| Message::Code(CodeMessage::Typed(typed)))
                .on_submit(|_| Message::Code(CodeMessage::Confirm));
        }
        let said: Element<'_, Message> = match (&self.code.answer, waiting) {
            (_, true) => error_caption(fill(
                tr("Too many tries. A new code is possible at {}."),
                &self.code.code_wait.clock,
            )),
            (Some(Check::Wrong(tries)), _) => error_caption(fill(
                tr_n(
                    "Wrong code. {} try left.",
                    "Wrong code. {} tries left.",
                    u64::from(*tries),
                ),
                &tries.to_string(),
            )),
            _ => style::dim_caption(tr("A parent types their code."))
                .center()
                .width(Length::Fill)
                .into(),
        };
        if matches!(self.code.answer, Some(Check::Wrong(_))) || waiting {
            field = field.error("");
        }
        let confirm: Element<'_, Message> = if self.busy {
            style::button_at_work(tr("Confirm"))
        } else {
            widget::button::suggested(tr("Confirm"))
                .on_press_maybe(
                    (parental_code::valid(&self.code.typed) && !waiting)
                        .then_some(Message::Code(CodeMessage::Confirm)),
                )
                .into()
        };
        let content = widget::column::with_capacity(6)
            .spacing(space_s)
            .padding([0, space_m])
            .align_x(Alignment::Center)
            .push(picture)
            .push(
                widget::column::with_capacity(2)
                    .spacing(space_xxs)
                    .push(
                        text::title3(tr("Parental code"))
                            .center()
                            .width(Length::Fill),
                    )
                    .push(style::dim_caption(what).center().width(Length::Fill)),
            )
            .push(widget::space::vertical().height(space_s))
            .push(field)
            .push(said)
            .push(
                widget::button::standard(tr("Use a parent’s password")).on_press_maybe(
                    (!self.busy).then_some(Message::Code(CodeMessage::UsePassword)),
                ),
            );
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

/// Only the digits typed, six at most
fn digits(typed: String) -> String {
    typed
        .chars()
        .filter(char::is_ascii_digit)
        .take(parental_code::LONGEST)
        .collect()
}

pub(super) fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64)
}

/// Every text of the parental code, for the translation check
pub(super) const TEXTS: &[&str] = &[
    "Parental code",
    "Choose a parental code",
    "It only gives more time to a child.",
    "A code is chosen. It only gives more time to a child.",
    "Code",
    "New code",
    "4 to 6 digits",
    "Once more",
    "The two codes are not the same.",
    "Avoid your phone’s code and birth dates.",
    "Save",
    "Remove the code",
    "Parental code saved",
    "Parental code removed",
    "A parent confirms with the parental code or their password.",
    "To give {time} to {name}.",
    "To remove today’s limit for {}.",
    "A parent types their code.",
    "Confirm",
    "Wrong code. {} try left.",
    "Wrong code. {} tries left.",
    "Too many tries. A new code is possible at {}.",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_digits_are_typed() {
        assert_eq!(digits("12a3 4".into()), "1234");
        assert_eq!(digits("12345678".into()), "123456");
    }
}
