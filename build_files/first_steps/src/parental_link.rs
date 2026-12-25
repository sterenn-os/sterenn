// Parental controls: linking this computer to another one of the home, so
// that the children's requests show on both (parental_links.rs). A row of
// the Parents section opens it. The page "Linked computers" lists them,
// with Unlink…. Linking runs `sterenn-parental-helper link` (a parent's
// password): the first computer shows a code, the second finds it and the
// parent types the code there. The helper prints a line at each step
// (family_pairing.rs). Closing the dialog closes its input, which cancels.

use super::*;
use parental_checkup::{Level, names, status_icon};
use parental_linked::{Computer, Linked, seen_words};
use tokio::sync::mpsc::UnboundedSender;

/// How often the parent's window reads the linked computers' requests again
const EVERY: std::time::Duration = std::time::Duration::from_secs(20);
/// And the child's window, after a request (whether it reached the other
/// computer, and the answer)
const FOLLOW: std::time::Duration = std::time::Duration::from_secs(2);
/// pkexec: no password given
const NOT_AUTHORIZED: i32 = 126;
/// The run canceled (family_pairing.rs)
const CANCELLED: i32 = 5;

#[derive(Clone, Debug)]
pub(super) enum LinkMessage {
    /// "Link…": a new run
    Start,
    /// "Manage": the page of the linked computers
    Open,
    /// What the run says
    Run(RunEvent),
    /// The code typed, and "Link"
    Code(String),
    Join,
    /// "Show a code here instead"
    ShowHere,
    /// The dialog closed (the run canceled)
    Close,
    /// "Unlink…", confirmed, done
    Unlink(String),
    UnlinkNow,
    Unlinked(String, Outcome),
    /// Time to read the linked computers again, and what was read (with
    /// the child's requests, in the child's window)
    Tick,
    Read(Box<Linked>, Option<parental_requests::Requests>),
}

#[derive(Clone, Debug)]
pub(super) enum RunEvent {
    /// Where to send the code typed
    Ready(UnboundedSender<String>),
    Line(String),
    /// The helper's exit status (None: it could not start)
    Ended(Option<i32>),
}

#[derive(Clone, Debug, PartialEq)]
enum Step {
    /// Looking for a computer showing a code
    Starting,
    /// This computer shows a code
    Show(String),
    /// The other computer shows one: its name (several when more than one
    /// says so)
    Type(Vec<String>),
    /// The code typed, being checked
    Joining(Vec<String>),
    /// None: typed on the other computer
    Wrong(Option<Vec<String>>),
    Expired,
    Failed,
    /// Linked to that computer
    Done(String),
}

/// Linking and unlinking
#[derive(Default)]
pub(super) struct Linking {
    /// The run's dialog, while open, and the run's number (a new run, a
    /// new subscription)
    step: Option<Step>,
    run: u64,
    running: bool,
    input: Option<UnboundedSender<String>>,
    typed: String,
    /// The computer whose unlinking is asked, and whether it is under way
    unlink: Option<String>,
    busy: bool,
}

impl Linking {
    /// Closes the dialogs (Escape), not while unlinking
    pub(super) fn close(&mut self) {
        if !self.busy {
            self.step = None;
            self.running = false;
            self.input = None;
            self.unlink = None;
        }
    }
}

/// The run: the helper's lines as they come, the code typed sent to it
fn run(_: &u64) -> impl cosmic::iced::futures::Stream<Item = Message> + use<> {
    cosmic::iced::stream::channel(4, async move |mut output| {
        use cosmic::iced::futures::SinkExt;
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
        let event = |event| Message::Link(LinkMessage::Run(event));
        let child = tokio::process::Command::new("pkexec")
            .args([HELPER, "link"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn();
        let (Ok(mut child), (send, mut typed)) = (child, tokio::sync::mpsc::unbounded_channel())
        else {
            let _ = output.send(event(RunEvent::Ended(None))).await;
            return;
        };
        if output.send(event(RunEvent::Ready(send))).await.is_err() {
            return;
        }
        let mut stdin = child.stdin.take();
        let Some(stdout) = child.stdout.take() else {
            return;
        };
        let mut lines = tokio::io::BufReader::new(stdout).lines();
        loop {
            tokio::select! {
                line = lines.next_line() => match line {
                    Ok(Some(line)) => {
                        if output.send(event(RunEvent::Line(line))).await.is_err() {
                            return;
                        }
                    }
                    _ => break,
                },
                Some(code) = typed.recv() => {
                    if let Some(stdin) = stdin.as_mut() {
                        let _ = stdin.write_all(format!("{code}\n").as_bytes()).await;
                    }
                }
            }
        }
        let status = child.wait().await.ok().and_then(|status| status.code());
        let _ = output.send(event(RunEvent::Ended(status))).await;
    })
}

/// The linked computers read again, and in the child's window its requests
fn read(user: Option<String>) -> Task<Message> {
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || {
                (
                    Linked::read_with_pictures(),
                    user.map(|user| parental_requests::Requests::load(&user)),
                )
            })
            .await
            .unwrap_or_default()
        },
        |(linked, requests)| {
            cosmic::Action::App(Message::Link(LinkMessage::Read(Box::new(linked), requests)))
        },
    )
}

fn code_id() -> widget::Id {
    widget::Id::new("link-code")
}

/// "“Office”", or "“Office” and “Paul’s laptop”"
fn quoted<'a>(names_of: impl Iterator<Item = &'a str>) -> String {
    let quoted: Vec<String> = names_of.map(|name| fill(tr("“{}”"), name)).collect();
    names(&quoted)
}

/// The same for linked computers
pub(super) fn computers_quoted(computers: &[&Computer]) -> String {
    quoted(computers.iter().map(|computer| computer.name.as_str()))
}

impl App {
    /// The children of this computer, by name
    fn our_children(&self) -> Vec<String> {
        self.accounts
            .iter()
            .filter(|account| !account.admin && account.rules.is_some())
            .map(|account| account.name.clone())
            .collect()
    }

    /// Under a linked computer's name: whose requests go where, and when
    /// it was last seen
    fn computer_caption(&self, computer: &Computer) -> String {
        let theirs = self.linked.children_of(&computer.id);
        let what = if !theirs.is_empty() {
            fill(tr("{}’s requests come here"), &names(&theirs))
        } else if !self.our_children().is_empty() {
            tr("The requests also show there").to_owned()
        } else {
            tr("Its children’s requests come here").to_owned()
        };
        match &self.now {
            Some(now) => format!("{what} · {}", seen_words(computer.seen, now)),
            None => what,
        }
    }

    /// A linked computer's name and caption: in the warning color when the
    /// link no longer works
    fn computer_words(&self, title: String, computer: &Computer) -> Element<'_, Message> {
        match computer.trouble() {
            Some(said) => two_lines_warned(title, said),
            None => two_lines(title, self.computer_caption(computer)),
        }
    }

    /// The row while a link no longer works: which computer, why, and what
    /// settles it
    fn broken_row(&self, computer: &Computer, said: String) -> Element<'_, Message> {
        let one = self.linked.computers.len() == 1;
        let (button, message) = if one && computer.refused {
            let unlink = LinkMessage::Unlink(computer.id.clone());
            (tr("Unlink…"), Message::Link(unlink))
        } else if one {
            (tr("Update"), Message::Checkup(CheckupMessage::OpenUpdate))
        } else {
            (tr("Manage"), Message::Link(LinkMessage::Open))
        };
        settings::item_row(vec![
            status_icon(Level::Warn, 20),
            two_lines_warned(fill(tr("Linked computer: {}"), &computer.name), said),
            widget::button::standard(button)
                .on_press_maybe((!self.busy).then_some(message))
                .into(),
        ])
        .spacing(theme::spacing().space_s)
        .into()
    }

    /// The row under the parental code: link a computer, or the ones linked
    pub(super) fn linked_row(&self) -> Element<'_, Message> {
        let computers = &self.linked.computers;
        if let Some((computer, said)) = computers
            .iter()
            .find_map(|computer| Some((computer, computer.trouble()?)))
        {
            return self.broken_row(computer, said);
        }
        let (title, caption, button, message) = match computers.as_slice() {
            [] if self.our_children().is_empty() => (
                tr("Requests from another computer").to_owned(),
                tr("Link a child’s computer to answer their requests here.").to_owned(),
                tr("Link…"),
                LinkMessage::Start,
            ),
            [] => (
                tr("Answer from another computer").to_owned(),
                tr("The children’s requests also show on the linked computer.").to_owned(),
                tr("Link…"),
                LinkMessage::Start,
            ),
            [one] => (
                fill(tr("Linked computer: {}"), &one.name),
                self.computer_caption(one),
                tr("Manage"),
                LinkMessage::Open,
            ),
            several => (
                tr("Linked computers").to_owned(),
                computers_quoted(&several.iter().collect::<Vec<_>>()),
                tr("Manage"),
                LinkMessage::Open,
            ),
        };
        settings::item_row(vec![
            two_lines(title, caption),
            widget::button::standard(button)
                .on_press_maybe((!self.busy).then_some(Message::Link(message)))
                .into(),
        ])
        .spacing(theme::spacing().space_s)
        .into()
    }

    /// The page of the linked computers
    pub(super) fn links_page(&self) -> Element<'_, Message> {
        let space_s = theme::spacing().space_s;
        let ours = self.our_children();
        let free = !self.busy && !self.linking.busy;
        let mut linked = settings::section();
        for computer in &self.linked.computers {
            linked = linked.add(
                settings::item_row(vec![
                    match computer.trouble() {
                        Some(_) => status_icon(Level::Warn, 24),
                        None => style::symbol("computer-symbolic", 24).into(),
                    },
                    self.computer_words(computer.name.clone(), computer),
                    if computer.newer && !computer.refused {
                        widget::button::standard(tr("Update"))
                            .on_press(Message::Checkup(CheckupMessage::OpenUpdate))
                            .into()
                    } else {
                        widget::space::horizontal().width(0).into()
                    },
                    widget::button::standard(tr("Unlink…"))
                        .on_press_maybe(
                            free.then(|| Message::Link(LinkMessage::Unlink(computer.id.clone()))),
                        )
                        .into(),
                ])
                .spacing(space_s),
            );
        }
        let link = settings::section().add(
            settings::item_row(vec![
                two_lines(
                    tr("Link another computer").to_owned(),
                    tr("A Sterenn OS computer at home, on the same network.").to_owned(),
                ),
                widget::button::standard(tr("Link…"))
                    .on_press_maybe(free.then_some(Message::Link(LinkMessage::Start)))
                    .into(),
            ])
            .spacing(space_s),
        );
        let (under, note) = if ours.is_empty() {
            (
                tr("The requests of their children come here.").to_owned(),
                tr("The limits and rules stay on each child’s computer."),
            )
        } else {
            (
                fill(
                    tr("{}’s requests also show on these computers."),
                    &names(&ours),
                ),
                tr("A parent answers there with their password."),
            )
        };
        let content = widget::column::with_capacity(3)
            .spacing(theme::spacing().space_m)
            .push_maybe((!self.linked.computers.is_empty()).then_some(linked))
            .push(link)
            .push(style::dim_caption(note).wrapping(Wrapping::Word));
        self.frame(
            app_icon(),
            tr("Linked computers").to_owned(),
            Some(under),
            content.into(),
        )
    }

    /// The dialog of a run, or of unlinking
    pub(super) fn link_dialog(&self) -> Option<Element<'_, Message>> {
        if let Some(id) = &self.linking.unlink {
            return Some(self.unlink_dialog(id));
        }
        let step = self.linking.step.as_ref()?;
        let space_s = theme::spacing().space_s;
        let space_xs = theme::spacing().space_xs;
        let cancel =
            widget::button::standard(tr("Cancel")).on_press(Message::Link(LinkMessage::Close));
        let start_again = || {
            widget::button::suggested(tr("Start again")).on_press(Message::Link(LinkMessage::Start))
        };
        let centered = |words: String| {
            style::dim_caption(words)
                .wrapping(Wrapping::Word)
                .center()
                .width(Length::Fill)
        };
        let waiting = |words: &'static str| {
            widget::row::with_capacity(2)
                .spacing(space_xs)
                .align_y(Alignment::Center)
                .push(widget::progress_bar::indeterminate_circular().size(16.0))
                .push(text::body(tr(words)))
        };
        let dialog = widget::dialog().title(tr("Link a computer"));
        let dialog = match step {
            // About as tall as the code's field with its line, which often
            // comes next: the dialog then keeps its size
            Step::Starting => dialog
                .control(
                    widget::container(waiting("Looking for a computer showing a code…"))
                        .center_x(Length::Fill)
                        .center_y(Length::Fixed(112.0)),
                )
                .secondary_action(cancel),
            Step::Show(code) => {
                let shown = format!("{} {}", &code[..3.min(code.len())], &code[3.min(code.len())..]);
                dialog
                    .body(tr(
                        "On the other computer, open Parental controls, choose Link… and type this code:",
                    ))
                    .control(
                        widget::column::with_capacity(3)
                            .spacing(space_s)
                            .align_x(Alignment::Center)
                            .push(text::title2(shown).center().width(Length::Fill))
                            .push(waiting("Waiting for the other computer…"))
                            .push(centered(tr("The code works once, for 10 minutes.").to_owned())),
                    )
                    .secondary_action(cancel)
            }
            // One size from the code typed to the wrong one: only the line
            // under the field and the buttons change
            Step::Type(names) | Step::Joining(names) | Step::Wrong(Some(names)) => {
                let wrong = matches!(step, Step::Wrong(_));
                let digits = self.linking.typed.chars().filter(char::is_ascii_digit).count();
                let line: Element<'_, Message> = if wrong {
                    parental_code_view::error_caption(
                        tr("That is not the right code. Start again on both computers.")
                            .to_owned(),
                    )
                } else {
                    centered(tr("Both computers must be on the same network.").to_owned()).into()
                };
                let dialog = dialog
                    .body(match names.as_slice() {
                        [name] => fill(
                            tr("“{}” is waiting to be linked. Type the code shown on its screen."),
                            name,
                        ),
                        several => fill(
                            tr("{} are waiting to be linked. Type the code shown on the one to link."),
                            &quoted(several.iter().map(String::as_str)),
                        ),
                    })
                    .control(
                        widget::column::with_capacity(2)
                            .spacing(space_s)
                            .push(self.code_row(step))
                            .push(line),
                    )
                    .secondary_action(cancel);
                match step {
                    Step::Type(_) => dialog
                        .primary_action(
                            widget::button::suggested(tr("Link")).on_press_maybe(
                                (digits == 6).then_some(Message::Link(LinkMessage::Join)),
                            ),
                        )
                        .tertiary_action(
                            widget::button::text(tr("Show a code here instead"))
                                .on_press(Message::Link(LinkMessage::ShowHere)),
                        ),
                    Step::Joining(_) => dialog.primary_action(style::button_at_work(tr("Link"))),
                    _ => dialog.primary_action(start_again()),
                }
            }
            Step::Wrong(None) => dialog
                .control(parental_code_view::error_caption(
                    tr("That is not the right code. Start again on both computers.").to_owned(),
                ))
                .primary_action(start_again())
                .secondary_action(cancel),
            Step::Expired => dialog
                .body(tr("The code is no longer valid. Start again on both computers."))
                .primary_action(start_again())
                .secondary_action(cancel),
            Step::Failed => dialog
                .body(tr(
                    "The computers could not be linked. Check that both are on the same network, then start again.",
                ))
                .primary_action(start_again())
                .secondary_action(cancel),
            Step::Done(name) => {
                let ours = self.our_children();
                let then = if ours.is_empty() {
                    fill(tr("The requests of the children of “{}” will show here."), name)
                } else {
                    tr("{names}’s requests will also show on “{computer}”. A parent answers there with their password.")
                        .replace("{names}", &names(&ours))
                        .replace("{computer}", name)
                };
                let done = widget::row::with_capacity(2)
                    .spacing(space_xs)
                    .align_y(Alignment::Center)
                    .push(status_icon(Level::Fine, 20))
                    .push(text::body(fill(tr("“{}” and this computer are linked."), name)));
                widget::dialog()
                    .title(tr("Computers linked"))
                    .control(
                        widget::column::with_capacity(2)
                            .spacing(space_s)
                            .align_x(Alignment::Center)
                            .push(done)
                            .push(centered(then)),
                    )
                    .primary_action(
                        widget::button::standard(tr("Close"))
                            .on_press(Message::Link(LinkMessage::Close)),
                    )
            }
        };
        Some(dialog.into())
    }

    /// The code's row, with its field
    fn code_row(&self, step: &Step) -> Element<'_, Message> {
        let mut field = style::text_field("", self.linking.typed.as_str())
            .id(code_id())
            .width(Length::Fixed(140.0));
        if matches!(step, Step::Type(_)) {
            field = field
                .on_input(|typed| Message::Link(LinkMessage::Code(typed)))
                .on_submit(|_| Message::Link(LinkMessage::Join));
        }
        if matches!(step, Step::Wrong(_)) {
            field = field.error("");
        }
        settings::section()
            .add(
                settings::item_row(vec![
                    style::row_title(tr("Code")).width(Length::Fill).into(),
                    field.into(),
                ])
                .spacing(theme::spacing().space_s),
            )
            .into()
    }

    fn unlink_dialog(&self, id: &str) -> Element<'_, Message> {
        let name = self
            .linked
            .computers
            .iter()
            .find(|computer| computer.id == id)
            .map_or("", |computer| computer.name.as_str());
        let ours = self.our_children();
        let body = if ours.is_empty() {
            tr("Its children’s requests no longer come here. This computer forgets it at once, even if the other one is off.").to_owned()
        } else {
            fill(
                tr(
                    "{}’s requests can no longer be answered from there. This computer forgets it at once, even if the other one is off.",
                ),
                &names(&ours),
            )
        };
        let unlink: Element<'_, Message> = if self.linking.busy {
            style::button_at_work(tr("Unlink"))
        } else {
            widget::button::destructive(tr("Unlink"))
                .on_press(Message::Link(LinkMessage::UnlinkNow))
                .into()
        };
        widget::dialog()
            .title(fill(tr("Unlink “{}”?"), name))
            .body(body)
            .primary_action(unlink)
            .secondary_action(
                widget::button::standard(tr("Cancel")).on_press_maybe(
                    (!self.linking.busy).then_some(Message::Link(LinkMessage::Close)),
                ),
            )
            .into()
    }

    pub(super) fn link_update(&mut self, message: LinkMessage) -> Task<Message> {
        match message {
            LinkMessage::Start => {
                self.card = None;
                self.linking.run += 1;
                self.linking.running = true;
                self.linking.input = None;
                self.linking.typed.clear();
                self.linking.step = Some(Step::Starting);
            }
            LinkMessage::Open => self.page = Page::Links,
            LinkMessage::Run(event) => return self.run_event(event),
            LinkMessage::Code(typed) => {
                if matches!(self.linking.step, Some(Step::Type(_)))
                    && typed.chars().all(|c| c.is_ascii_digit() || c == ' ')
                    && typed.chars().filter(char::is_ascii_digit).count() <= 6
                {
                    self.linking.typed = typed;
                }
            }
            LinkMessage::Join => {
                let digits: String = self
                    .linking
                    .typed
                    .chars()
                    .filter(char::is_ascii_digit)
                    .collect();
                if let (Some(Step::Type(names)), Some(input), 6) =
                    (&self.linking.step, &self.linking.input, digits.len())
                    && input.send(digits).is_ok()
                {
                    self.linking.step = Some(Step::Joining(names.clone()));
                }
            }
            LinkMessage::ShowHere => {
                // (the code comes at once: the dialog changes then)
                if let (Some(Step::Type(_)), Some(input)) =
                    (&self.linking.step, &self.linking.input)
                {
                    let _ = input.send("show".to_owned());
                }
            }
            LinkMessage::Close => {
                let linked = matches!(self.linking.step, Some(Step::Done(_)));
                self.linking.close();
                if linked {
                    return self.reload();
                }
            }
            LinkMessage::Unlink(id) => self.linking.unlink = Some(id),
            LinkMessage::UnlinkNow => {
                let Some(id) = self.linking.unlink.clone().filter(|_| !self.linking.busy) else {
                    return Task::none();
                };
                self.linking.busy = true;
                self.card = None;
                let args = vec![HELPER.to_owned(), "unlink".to_owned(), id.clone()];
                return Task::perform(failure::run("pkexec", args, None), move |result| {
                    cosmic::Action::App(Message::Link(LinkMessage::Unlinked(id.clone(), result)))
                });
            }
            LinkMessage::Unlinked(id, result) => {
                self.linking.busy = false;
                self.linking.unlink = None;
                let name = self
                    .linked
                    .computers
                    .iter()
                    .find(|computer| computer.id == id)
                    .map_or(String::new(), |computer| computer.name.clone());
                match result {
                    Some(Ok(())) => {
                        self.linked.computers.retain(|computer| computer.id != id);
                        // The last one gone: nothing left on the page
                        if self.linked.computers.is_empty() && self.page == Page::Links {
                            self.page = self.first_page();
                        }
                        let toast = widget::toaster::Toast::new(fill(
                            tr("“{}” is no longer linked."),
                            &name,
                        ));
                        let toast = self.toasts.push(toast).map(cosmic::Action::App);
                        return Task::batch([toast, self.reload()]);
                    }
                    Some(Err(failure)) => {
                        self.card = Some(Card::new(
                            tr("Linked computers"),
                            failure,
                            Retry::Unlink(id),
                        ));
                    }
                    None => {}
                }
            }
            LinkMessage::Tick => {
                let user = matches!(self.mode, Mode::Ask(_)).then(session_user);
                return read(user);
            }
            LinkMessage::Read(linked, requests) => {
                self.linked = *linked;
                self.now = Now::read();
                if let Some(requests) = requests {
                    let user = session_user();
                    if let Some(account) = self.accounts.iter_mut().find(|a| a.user == user) {
                        account.requests = requests;
                    }
                }
            }
        }
        Task::none()
    }

    fn run_event(&mut self, event: RunEvent) -> Task<Message> {
        if self.linking.step.is_none() {
            return Task::none();
        }
        match event {
            RunEvent::Ready(input) => self.linking.input = Some(input),
            RunEvent::Line(line) => {
                let (word, rest) = line.split_once(' ').unwrap_or((line.as_str(), ""));
                let step = match word {
                    "code" if rest.len() == 6 => Step::Show(rest.to_owned()),
                    // (a line for each computer that says it shows a code)
                    "found" => {
                        let mut names = match self.linking.step.take() {
                            Some(Step::Type(names)) => names,
                            _ => Vec::new(),
                        };
                        names.push(rest.to_owned());
                        Step::Type(names)
                    }
                    "linked" => Step::Done(rest.to_owned()),
                    "wrong" => Step::Wrong(match &self.linking.step {
                        Some(Step::Joining(names)) => Some(names.clone()),
                        _ => None,
                    }),
                    "expired" => Step::Expired,
                    "failed" => Step::Failed,
                    _ => return Task::none(),
                };
                // The code is typed at once, without a click on the field
                let typing = matches!(step, Step::Type(_));
                self.linking.step = Some(step);
                if typing {
                    return widget::text_input::focus(code_id());
                }
            }
            RunEvent::Ended(status) => {
                self.linking.running = false;
                self.linking.input = None;
                let open = matches!(
                    self.linking.step,
                    Some(Step::Starting | Step::Show(_) | Step::Type(_) | Step::Joining(_))
                );
                if open {
                    match status {
                        Some(NOT_AUTHORIZED | CANCELLED) => self.linking.step = None,
                        _ => self.linking.step = Some(Step::Failed),
                    }
                }
                // Linked: the row and the page show it at once
                if matches!(self.linking.step, Some(Step::Done(_))) {
                    return self.reload();
                }
            }
        }
        Task::none()
    }

    /// The run while it lasts. The linked computers read again now and
    /// then, in the parent's window, and in the child's after a request
    pub(super) fn link_subscription(&self) -> cosmic::iced::Subscription<Message> {
        let mut subscriptions = Vec::new();
        if self.linking.running {
            subscriptions.push(cosmic::iced::Subscription::run_with(self.linking.run, run));
        }
        let every = match &self.mode {
            Mode::Parent { .. } if !self.linked.computers.is_empty() => Some(EVERY),
            Mode::Ask(_) if matches!(self.sent, parental_ask::Delivery::Sent(_)) => Some(FOLLOW),
            _ => None,
        };
        if let Some(every) = every {
            subscriptions
                .push(cosmic::iced::time::every(every).map(|_| Message::Link(LinkMessage::Tick)));
        }
        cosmic::iced::Subscription::batch(subscriptions)
    }
}

/// Every text of linking, for the translation check
pub(super) const TEXTS: &[&str] = &[
    "“{}”",
    "{}’s requests come here",
    "The requests also show there",
    "Its children’s requests come here",
    "Requests from another computer",
    "Link a child’s computer to answer their requests here.",
    "Link…",
    "Answer from another computer",
    "The children’s requests also show on the linked computer.",
    "Linked computer: {}",
    "Manage",
    "Linked computers",
    "Unlink…",
    "Link another computer",
    "A Sterenn OS computer at home, on the same network.",
    "The requests of their children come here.",
    "The limits and rules stay on each child’s computer.",
    "{}’s requests also show on these computers.",
    "A parent answers there with their password.",
    "Cancel",
    "Start again",
    "Link a computer",
    "Looking for a computer showing a code…",
    "On the other computer, open Parental controls, choose Link… and type this code:",
    "Waiting for the other computer…",
    "The code works once, for 10 minutes.",
    "Link",
    "“{}” is waiting to be linked. Type the code shown on its screen.",
    "{} are waiting to be linked. Type the code shown on the one to link.",
    "Show a code here instead",
    "Both computers must be on the same network.",
    "That is not the right code. Start again on both computers.",
    "The code is no longer valid. Start again on both computers.",
    "The computers could not be linked. Check that both are on the same network, then start again.",
    "The requests of the children of “{}” will show here.",
    "{names}’s requests will also show on “{computer}”. A parent answers there with their password.",
    "“{}” and this computer are linked.",
    "Computers linked",
    "Close",
    "Code",
    "Its children’s requests no longer come here. This computer forgets it at once, even if the other one is off.",
    "{}’s requests can no longer be answered from there. This computer forgets it at once, even if the other one is off.",
    "Unlink",
    "Unlink “{}”?",
    "“{}” is no longer linked.",
    // When a linked computer was last seen (parental_linked.rs)
    "Not seen yet",
    "Unlinked on that computer. Unlink it here too.",
    "Update Sterenn OS here to keep the link.",
    "Update",
    "Seen just now",
    "Seen today at {}",
    "Seen yesterday at {}",
    "Seen {} day ago",
    "Seen {} days ago",
    "Not seen for more than a week",
];

#[cfg(test)]
#[path = "parental_link_tests.rs"]
mod tests;
