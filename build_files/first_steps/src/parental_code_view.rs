// Parental controls: the parental code (parental_code.rs). The parent
// chooses it from the home page's header, in a dialog; in the child's "More
// time" window, a parent then types it instead of their password, in a step
// of the same window. The service checks it (parental_code_check.rs).

use super::*;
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
    /// said; back to the amount, or the password instead
    Typed(String),
    Confirm,
    Checked(Check),
    Back,
    UsePassword,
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

#[derive(Default)]
pub(super) struct Code {
    /// The parent's dialog, when open: its two fields
    dialog: Option<(String, String)>,
    /// A code is chosen (read when the dialog or the child's window opens)
    pub(super) exists: bool,
    /// The child's window: the code step shown, what is typed, and what
    /// the service said of the last code
    pub(super) step: bool,
    typed: String,
    answer: Option<Check>,
}

/// pkexec with the code on its standard input: the exit status says how it
/// went (sterenn-parental-extend-code)
async fn check(args: Vec<String>, code: String) -> Check {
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
        let _ = stdin.write_all(format!("{code}\n").as_bytes()).await;
    }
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

/// A caption in the theme's error color
fn error_caption<'a>(caption: String) -> Element<'a, Message> {
    text::caption(caption)
        .class(theme::Text::Custom(|theme| {
            cosmic::iced::widget::text::Style {
                color: Some(theme.cosmic().destructive_text_color().into()),
                ..Default::default()
            }
        }))
        .center()
        .width(Length::Fill)
        .into()
}

/// The hour and minute of a unix time, today's time zone
fn clock_at(unix: i64) -> String {
    let Some(now) = Now::read() else {
        return String::new();
    };
    let minutes = i64::from(now.minute) + (unix - now.unix).div_euclid(60);
    parental_rules::clock(minutes.rem_euclid(24 * 60) as u32)
}

/// The wrong codes typed today, when a parent should know: "3 wrong
/// parental codes today at 17:48, in Tom's session"
pub(super) fn wrong_codes(app: &App) -> Option<String> {
    let now = Now::read()?;
    let day_start = now.unix - i64::from(now.minute) * 60;
    let attempts = parental_code::load();
    let (count, last) = parental_code::wrong_since(&attempts, day_start)?;
    if count < parental_code::TOLD {
        return None;
    }
    let name = app
        .account(&last.user)
        .map_or(last.user.clone(), |account| account.name.clone());
    Some(
        tr("{count} wrong parental codes today at {time}, in {name}'s session.")
            .replace("{count}", &count.to_string())
            .replace("{time}", &clock_at(last.at))
            .replace("{name}", &name),
    )
}

impl App {
    pub(super) fn code_update(&mut self, message: CodeMessage) -> Task<Message> {
        match message {
            CodeMessage::Open => {
                self.code.exists = parental_code::has_code();
                self.code.dialog = Some((String::new(), String::new()));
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
                        return self.toast(if saved {
                            "Parental code saved"
                        } else {
                            "Parental code removed"
                        });
                    }
                    Some(Err(failure)) => {
                        self.card = Some(Card::new(tr("Parental code"), failure, Retry::Code));
                    }
                    None => {}
                }
            }
            CodeMessage::Typed(typed) => {
                self.code.typed = digits(typed);
                // A new code typed: the last answer goes, but not the wait
                if !matches!(self.code.answer, Some(Check::Wait(_))) {
                    self.code.answer = None;
                }
            }
            CodeMessage::Confirm => {
                if !parental_code::valid(&self.code.typed) || self.busy {
                    return Task::none();
                }
                self.busy = true;
                let mut args = vec![EXTEND_CODE.to_owned()];
                args.extend(self.extend_args());
                let code = std::mem::take(&mut self.code.typed);
                return Task::perform(check(args, code), |answer| {
                    cosmic::Action::App(Message::Code(CodeMessage::Checked(answer)))
                });
            }
            CodeMessage::Checked(answer) => {
                self.busy = false;
                match answer {
                    Check::Given => sterenn_apps::quit(),
                    // Removed meanwhile: a parent's password, as before
                    Check::NoCode => {
                        self.code.step = false;
                        return self.give_with_password();
                    }
                    Check::Failed(failure) => {
                        self.card = Some(Card::new(tr("Ask for more time"), failure, Retry::Give));
                    }
                    answer => self.code.answer = Some(answer),
                }
            }
            CodeMessage::Back => {
                self.code.step = false;
                self.code.typed.clear();
            }
            CodeMessage::UsePassword => {
                self.code.step = false;
                self.code.typed.clear();
                return self.give_with_password();
            }
        }
        Task::none()
    }

    /// The code step of the "More time" window, for the amount chosen
    pub(super) fn open_code_step(&mut self) {
        self.code.step = true;
        self.code.typed.clear();
        if !matches!(self.code.answer, Some(Check::Wait(until)) if until > now_unix()) {
            self.code.answer = None;
        }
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

    /// The home page header's button
    pub(super) fn code_button(&self) -> Element<'_, Message> {
        widget::button::standard(tr("Parental code…"))
            .on_press_maybe((!self.busy).then_some(Message::Code(CodeMessage::Open)))
            .into()
    }

    /// The parent's dialog: the code twice; once one is chosen, removing it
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
                    field(first, CodeMessage::First).into(),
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
            style::dim_caption(tr(
                "Avoid your phone's code and birth dates. After 3 wrong codes, a wait comes, and you see it here.",
            ))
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
                tr("It only gives more time to a child. To change a rule, your password is still asked.")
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
        let what = if self.no_limit {
            fill(tr("To remove today's limit for {}."), name)
        } else {
            tr("To give {time} to {name}.")
                .replace("{time}", &duration(u64::from(self.extra) * 60))
                .replace("{name}", name)
        };
        let waiting = match self.code.answer {
            Some(Check::Wait(until)) if until > now_unix() => Some(until),
            _ => None,
        };
        let mut field = widget::secure_input("", self.code.typed.clone(), None, true)
            .width(Length::Fixed(200.0));
        if waiting.is_none() && !self.busy {
            field = field
                .on_input(|typed| Message::Code(CodeMessage::Typed(typed)))
                .on_submit(|_| Message::Code(CodeMessage::Confirm));
        }
        let said: Element<'_, Message> = match (&self.code.answer, waiting) {
            (_, Some(until)) => error_caption(fill(
                tr("Too many tries. A new code is possible at {}."),
                &clock_at(until),
            )),
            (Some(Check::Wrong(1)), _) => error_caption(tr("Wrong code. 1 try left.").to_owned()),
            (Some(Check::Wrong(tries)), _) => {
                error_caption(fill(tr("Wrong code. {} tries left."), &tries.to_string()))
            }
            _ => style::dim_caption(tr("A parent types their code."))
                .center()
                .width(Length::Fill)
                .into(),
        };
        if matches!(self.code.answer, Some(Check::Wrong(_))) || waiting.is_some() {
            field = field.error("");
        }
        let confirm: Element<'_, Message> = if self.busy {
            widget::progress_bar::indeterminate_circular().into()
        } else {
            widget::button::suggested(tr("Confirm"))
                .on_press_maybe(
                    (parental_code::valid(&self.code.typed) && waiting.is_none())
                        .then_some(Message::Code(CodeMessage::Confirm)),
                )
                .into()
        };
        widget::column::with_capacity(7)
            .spacing(space_s)
            .padding([0, space_m, space_m, space_m])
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
                widget::button::link(tr("Use the password")).on_press_maybe(
                    (!self.busy).then_some(Message::Code(CodeMessage::UsePassword)),
                ),
            )
            .push(widget::space::vertical().height(Length::Fill))
            .push(
                widget::row::with_capacity(3)
                    .spacing(space_s)
                    .push(widget::space::horizontal().width(Length::Fill))
                    .push(
                        widget::button::standard(tr("Back")).on_press_maybe(
                            (!self.busy).then_some(Message::Code(CodeMessage::Back)),
                        ),
                    )
                    .push(confirm),
            )
            .max_width(420.0)
            .apply(widget::container)
            .center_x(Length::Fill)
            .into()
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

fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64)
}

/// Every text of the parental code, for the translation check
pub(super) const TEXTS: &[&str] = &[
    "Parental code…",
    "Parental code",
    "Choose a parental code",
    "It only gives more time to a child. To change a rule, your password is still asked.",
    "A code is chosen. It only gives more time to a child.",
    "Code",
    "New code",
    "4 to 6 digits",
    "Once more",
    "The two codes are not the same.",
    "Avoid your phone's code and birth dates. After 3 wrong codes, a wait comes, and you see it here.",
    "Save",
    "Remove the code",
    "Parental code saved",
    "Parental code removed",
    "{count} wrong parental codes today at {time}, in {name}'s session.",
    "A parent confirms with the parental code.",
    "To give {time} to {name}.",
    "To remove today's limit for {}.",
    "A parent types their code.",
    "Use the password",
    "Confirm",
    "Wrong code. 1 try left.",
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
