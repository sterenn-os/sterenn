// The Help page of Control Center (tools.rs): the guide first, the first
// steps again, then a place to ask questions and the bug report of `ujust
// report-bug`, as buttons.
// "Report a problem" runs /usr/libexec/sterenn-report-bug, the same
// script as `ujust report-bug`: it opens the bug report form with the system
// details filled in (sterenn-system-info: no personal data). Technical
// details, under the list, shows those details first, and can copy them. A
// page or a form that does not open is handed to the window, which shows
// its card (tools.rs).

use crate::after_close;
use crate::ai;
use crate::common::{ToastAsk, label, state_icon};
use crate::failure::{self, Failed, REPORT};
use crate::i18n::tr;
use cosmic::app::Task;
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, settings, text};
use cosmic::{Apply, Element, cosmic_theme, theme};

const QUESTIONS: &str = "https://github.com/sterenn-os/sterenn/discussions/categories/q-a";
const SYSTEM_INFO: &str = "/usr/libexec/sterenn-system-info";

pub const TEXTS: &[&str] = &[
    "Find answers, ask a question, or tell us what goes wrong.",
    "Read the guide",
    "Updates, software, tips: most answers are there.",
    "Open",
    "First steps again",
    "The guided tour of the first start.",
    "Talk to someone",
    "On GitHub, with a free account.",
    "Ask a parent for help",
    "They can also ask the makers of Sterenn OS.",
    "Ask a question",
    "Other users and the makers of Sterenn OS answer.",
    "Report a problem",
    "With this computer’s details, no personal data.",
    "Report",
    "What the report holds:",
    "Copy",
    "Copied.",
];

#[derive(Clone, Debug)]
pub enum Message {
    Docs,
    /// First steps, the tour of the first start
    Tour,
    Questions,
    /// Show or hide the system details
    Details,
    Info(String),
    Copy,
    Report,
    /// A toast for the window to show (tools.rs)
    Toast(ToastAsk<Message>),
    /// A page or the form did not open
    Failed(Box<Failed<Message>>),
    /// The AI assistant (ai.rs)
    Ai(crate::ai::Message),
}

pub struct Page {
    /// The system details, once shown
    details: Option<String>,
    /// What did not work, until the window takes it for its dialog
    failed: Option<Failed<Message>>,
    pub ai: crate::ai::Ai,
}

fn system_info() -> String {
    std::process::Command::new(SYSTEM_INFO)
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .map(|output| {
            String::from_utf8_lossy(&output.stdout)
                .trim_end()
                .to_owned()
        })
        .unwrap_or_else(|error| format!("{SYSTEM_INFO}: {error}"))
}

impl Page {
    pub fn new() -> (Self, Task<Message>) {
        (
            Page {
                details: None,
                failed: None,
                ai: crate::ai::Ai::new(),
            },
            Task::none(),
        )
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Docs => {
                return failure::launch(
                    sterenn_apps::GUIDE,
                    &[],
                    tr("Read the guide"),
                    Message::Docs,
                    Message::Failed,
                );
            }
            Message::Tour => {
                return failure::launch(
                    crate::TOUR,
                    &[],
                    tr("First steps again"),
                    Message::Tour,
                    Message::Failed,
                );
            }
            Message::Questions => {
                return failure::launch(
                    "xdg-open",
                    &[QUESTIONS],
                    tr("Ask a question"),
                    Message::Questions,
                    Message::Failed,
                );
            }
            Message::Details => {
                if self.details.take().is_none() {
                    // Reading the details takes a few seconds (rpm-ostree)
                    return Task::perform(
                        async {
                            tokio::task::spawn_blocking(system_info)
                                .await
                                .unwrap_or_default()
                        },
                        |info| cosmic::Action::App(Message::Info(info)),
                    );
                }
            }
            Message::Info(info) => self.details = Some(info),
            Message::Copy => {
                if let Some(details) = &self.details {
                    return Task::batch([
                        cosmic::iced::clipboard::write(details.clone()),
                        crate::common::toast(tr("Copied.").to_owned(), None, Message::Toast),
                    ]);
                }
            }
            Message::Report => {
                return failure::launch(
                    REPORT,
                    &["open"],
                    tr("Report a problem"),
                    Message::Report,
                    Message::Failed,
                );
            }
            Message::Failed(failed) => {
                // (a setup that did not start, a removal that left a part)
                if matches!(failed.retry, Message::Ai(_)) {
                    self.ai.update(ai::Message::Over);
                }
                self.failed = Some(*failed);
            }
            Message::Ai(message) => return self.ai_update(message),
            // The window shows it (tools.rs)
            Message::Toast(_) => {}
        }
        Task::none()
    }

    /// The AI assistant's page, and what it starts: the setup as a user
    /// unit, so that it goes on if the window closes
    fn ai_update(&mut self, message: ai::Message) -> Task<Message> {
        let retry = Message::Ai(message.clone());
        match self.ai.update(message) {
            Some(ai::Run::Setup(model)) => failure::launch(
                "systemd-run",
                &[
                    "--user",
                    "--unit=sterenn-ai-setup",
                    "--collect",
                    "--quiet",
                    "--",
                    ai::ASSISTANT,
                    "setup",
                    model,
                ],
                tr("Install"),
                retry,
                Message::Failed,
            ),
            Some(ai::Run::Goose) => failure::launch_within(
                ai::OPEN_WATCH,
                ai::ASSISTANT,
                &["open"],
                tr("Open"),
                retry,
                Message::Failed,
            ),
            Some(ai::Run::Remove) => Task::perform(
                after_close::told(
                    tr("AI assistant"),
                    failure::run(ai::ASSISTANT, vec!["remove".into()], None),
                ),
                move |outcome| {
                    cosmic::Action::App(match outcome {
                        Some(Err(failure)) => Message::Failed(Box::new(Failed::new(
                            tr("Remove"),
                            failure,
                            retry.clone(),
                        ))),
                        _ => Message::Ai(ai::Message::Over),
                    })
                },
            ),
            None => Task::none(),
        }
    }

    /// What did not work, for the window's dialog (tools.rs)
    pub fn take_failed(&mut self) -> Option<Failed<Message>> {
        self.failed.take()
    }

    /// The page. With `ai`, the AI assistant's row (technical details shown,
    /// not a child's account: tools_view.rs)
    pub fn view(&self, ai: bool) -> Element<'_, Message> {
        if self.ai.is_open() {
            return self.ai.view().map(Message::Ai);
        }
        let cosmic_theme::Spacing {
            space_xxs, space_s, ..
        } = theme::spacing();
        let row = |icon: &'static str,
                   title: &'static str,
                   caption: &'static str,
                   button: Element<'static, Message>| {
            settings::item_row(vec![
                state_icon(icon, false),
                label(title, tr(caption).to_owned()),
                button,
            ])
            .spacing(space_s)
        };
        let open = |message: Message| -> Element<'static, Message> {
            widget::button::standard(tr("Open"))
                .on_press(message)
                .into()
        };
        // The guide, GitHub's questions and its report form open in the
        // browser: the mark of an outside link says so
        let open_web = |message: Message| -> Element<'static, Message> {
            crate::style::web_button(tr("Open"))
                .on_press(message)
                .into()
        };

        // (GitHub, where both happen, is said once, under the heading)
        let report = settings::section()
            .add(row(
                "dialog-question-symbolic",
                tr("Ask a question"),
                "Other users and the makers of Sterenn OS answer.",
                open_web(Message::Questions),
            ))
            // (the same report, sterenn-report-bug)
            .add(crate::tools_details::with_command(
                row(
                    "mail-message-new-symbolic",
                    tr("Report a problem"),
                    "With this computer’s details, no personal data.",
                    crate::style::web_button(tr("Report"))
                        .on_press(Message::Report)
                        .into(),
                ),
                "ujust report-bug",
            ));
        // What the report holds, under the list: the details as in a
        // failure's card, then a button to copy them
        let details = widget::row::with_capacity(2)
            .spacing(space_xxs)
            .align_y(Alignment::Center)
            .push(crate::style::dim_caption(tr("What the report holds:")))
            .push(
                widget::button::standard(tr("Technical details"))
                    .trailing_icon(crate::style::symbol_handle(
                        if self.details.is_some() {
                            "go-up-symbolic"
                        } else {
                            "go-down-symbolic"
                        },
                        0,
                    ))
                    .on_press(Message::Details),
            )
            .width(Length::Fill);
        let shown = self.details.as_ref().map(|details| {
            settings::section().add(
                widget::column::with_capacity(2)
                    .spacing(space_xxs)
                    .push(
                        text::monotext(details.as_str())
                            .size(12)
                            .width(Length::Fill),
                    )
                    .push(widget::button::standard(tr("Copy")).on_press(Message::Copy))
                    .padding([space_xxs, space_s]),
            )
        });

        let heading = |title: &'static str, caption: &'static str| {
            widget::column::with_capacity(2)
                .spacing(2)
                .push(text::heading(tr(title)))
                .push(crate::style::dim_caption(tr(caption)))
                .width(Length::Fill)
                .apply(widget::container)
                .padding([space_xxs, 0, 0, 0])
        };
        let content = widget::column::with_capacity(6)
            .spacing(space_s)
            .align_x(Alignment::Center)
            .push(
                settings::section()
                    .add(row(
                        "help-contents-symbolic",
                        tr("Read the guide"),
                        "Updates, software, tips: most answers are there.",
                        widget::button::suggested(tr("Open"))
                            .trailing_icon(widget::button::link::icon())
                            .on_press(Message::Docs)
                            .into(),
                    ))
                    .add(row(
                        "starred-symbolic",
                        tr("First steps again"),
                        "The guided tour of the first start.",
                        open(Message::Tour),
                    ))
                    .apply(|section| {
                        if ai {
                            section.add(self.ai.row().map(Message::Ai))
                        } else {
                            section
                        }
                    }),
            );
        // A child asks a parent: not an account on a public site
        if crate::tools_account::child() {
            return content
                .push(heading(
                    "Ask a parent for help",
                    "They can also ask the makers of Sterenn OS.",
                ))
                .into();
        }
        content
            .push(heading(
                "Talk to someone",
                "On GitHub, with a free account.",
            ))
            .push(report)
            .push(details)
            .push_maybe(shown)
            .into()
    }
}
