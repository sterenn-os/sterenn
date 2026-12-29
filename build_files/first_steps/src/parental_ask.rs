// Parental controls: the child's "Ask a parent" window, opened from the
// notification of a site or an application that the service refused
// (parental_agent_asks.rs), or by "Ask" in the More time window. The
// request goes as the window opens, and the parent sees it in Parental
// controls, on this computer and the linked ones. The window follows it
// until it is answered. A parent who is there can also allow it until
// midnight, or give the time, with the parental code or their password
// (parental_code_view.rs).

use super::*;
use parental_checkup::{Level, status_icon};
use parental_requests::{Answer, Answered, Item, Kind, Time};

/// Sends a request, without a password: the service only takes what it
/// refused lately
const ASK: &str = "/usr/libexec/sterenn-parental-ask";

/// The lines of "Is a parent here?…" at the bottom of the window
pub(super) const HERE_LINES: f32 = 2.0;

/// What became of the child's request
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Delivery {
    #[default]
    Sending,
    /// When (seconds since 1970): an answer comes after it
    Sent(u64),
    /// Too many requests wait already
    Full,
    /// A parent said no today
    NoToday,
    Failed,
}

/// `--ask site|app|time NAME`: the item asked for (inside, None: not one).
/// "-" for the name: it is the first line of the standard input
pub(super) fn asked(args: &[String]) -> Option<Option<Item>> {
    let at = args.iter().position(|arg| arg == "--ask")?;
    let item = args.get(at + 1).zip(args.get(at + 2));
    Some(item.and_then(|(kind, name)| Item::read(kind, name)))
}

/// pkexec with the name of what is asked for on its standard input
async fn pkexec(args: &[String], name: &str) -> std::io::Result<std::process::Output> {
    use std::process::Stdio;
    use tokio::io::AsyncWriteExt;
    let mut child = tokio::process::Command::new("pkexec")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        // (one that ended already has said why)
        let _ = stdin.write_all(name.as_bytes()).await;
    }
    child.wait_with_output().await
}

/// Sends the request (sterenn-parental-ask's exit status says how it went)
pub(super) fn send(item: &Item) -> Task<Message> {
    let mut args = vec![ASK.to_owned(), session_user()];
    args.extend(item.args());
    let name = item.line();
    Task::perform(
        async move {
            let output = pkexec(&args, &name).await;
            match output.as_ref().map(|output| output.status.code()) {
                Ok(Some(0)) => Delivery::Sent(
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |now| now.as_secs()),
                ),
                Ok(Some(21)) => Delivery::Full,
                Ok(Some(22)) => Delivery::NoToday,
                _ => {
                    if let Ok(output) = &output {
                        eprintln!("{ASK}: {}", String::from_utf8_lossy(&output.stderr));
                    }
                    Delivery::Failed
                }
            }
        },
        |sent| cosmic::Action::App(Message::Sent(sent)),
    )
}

/// Who allowed a site or an app: a parent's name when it is known
pub(super) fn allowed_by(by: Option<&str>, today: bool) -> String {
    let (named, unnamed) = if today {
        (
            "{name} allowed it until midnight.",
            "A parent allowed it until midnight.",
        )
    } else {
        ("{name} allowed it.", "A parent allowed it.")
    };
    match by {
        Some(by) => tr(named).replace("{name}", by),
        None => tr(unnamed).to_owned(),
    }
}

/// Opens what a parent allowed: the site in the browser, or the app
fn open(item: &Item) {
    match item.kind {
        Kind::Site => process::spawn("xdg-open", &[&format!("https://{}", item.name)]),
        Kind::App => {
            if let Some(path) = parental_apps::launcher_file(&item.name) {
                process::spawn("gio", &["launch", &path.to_string_lossy()]);
            }
        }
        Kind::Time => {}
    }
}

/// The first letter as a capital ("A day without a limit")
fn capitalized(words: &str) -> String {
    let mut chars = words.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

impl App {
    /// The words of the item asked for (an application's name, the time)
    /// and its picture
    fn asked_item(&self, item: &Item) -> (String, Element<'_, Message>) {
        match item.kind {
            Kind::Site => (
                readable(&item.name),
                style::symbol("globe-symbolic", 32).into(),
            ),
            Kind::App => {
                let app = self.apps.iter().flatten().find(|app| app.id == item.name);
                (
                    app.map_or_else(
                        || parental_apps::short_name(&item.name),
                        |app| app.name.clone(),
                    ),
                    widget::icon::from_name(
                        app.map_or("application-x-executable", |app| app.icon.as_str()),
                    )
                    .size(32)
                    .into(),
                )
            }
            Kind::Time => (
                capitalized(&self.item_label(item)),
                style::symbol("alarm-symbolic", 32).into(),
            ),
        }
    }

    /// What the parent confirms in the code's and the password's steps
    pub(super) fn ask_what_for(&self, item: &Item, name: &str) -> String {
        match item.as_time() {
            Some(Time::Day) => fill(tr("To remove today’s limit for {}."), name),
            Some(Time::Minutes(minutes, _)) => tr("To give {time} to {name}.")
                .replace("{time}", &duration(u64::from(minutes) * 60))
                .replace("{name}", name),
            None => tr("To allow {what} for {name} today.")
                .replace("{what}", &self.asked_item(item).0)
                .replace("{name}", name),
        }
    }

    /// "Ask" in the More time window: the time chosen, asked for
    pub(super) fn ask_time(&mut self) -> Task<Message> {
        let time = if self.no_limit {
            Time::Day
        } else {
            Time::Minutes(self.extra, !self.keep_bedtime)
        };
        let item = Item::time(time);
        self.sent = Delivery::Sending;
        self.mode = Mode::Ask(item.clone());
        send(&item)
    }

    /// "Try again", once the request could not be sent
    pub(super) fn ask_again(&mut self) -> Task<Message> {
        let Mode::Ask(item) = &self.mode else {
            return Task::none();
        };
        self.sent = Delivery::Sending;
        send(item)
    }

    /// "Open", once a parent allowed it: the window has nothing left to say
    pub(super) fn open_asked(&mut self) -> Task<Message> {
        if let Mode::Ask(item) = &self.mode {
            open(item);
        }
        self.more_time_close()
    }

    /// The row of the More time window under the choices: asking, when no
    /// parent is there
    pub(super) fn ask_time_row(&self) -> Element<'_, Message> {
        let computers = self.linked.working();
        let caption = match computers.as_slice() {
            [] => tr("A parent will see it when they log in.").to_owned(),
            [_] => fill(
                tr("Send the request to {}."),
                &parental_link::computers_quoted(&computers),
            ),
            // (their names would not fit)
            _ => tr("Ask on the linked computers.").to_owned(),
        };
        settings::section()
            .add(
                settings::item_row(vec![
                    two_lines(tr("No parent here?").to_owned(), caption),
                    widget::button::standard(tr("Ask"))
                        .on_press_maybe((!self.busy).then_some(Message::AskTime))
                        .into(),
                ])
                .spacing(theme::spacing().space_s),
            )
            .into()
    }

    /// The request as the service keeps it, once sent: when it was made
    /// (asked earlier, it was waiting already), and the answer once there
    /// is one (a "no" once its Undo is over)
    fn followed(&self, item: &Item) -> (u64, Option<&Answered>) {
        let Delivery::Sent(sent) = self.sent else {
            return (0, None);
        };
        let Some(account) = self.account(&session_user()) else {
            return (sent, None);
        };
        let now = self
            .now
            .as_ref()
            .map_or(0, |now| u64::try_from(now.unix).unwrap_or(0));
        let waiting = account
            .requests
            .waiting
            .iter()
            .find(|asked| asked.item.same_request(item))
            .map(|asked| asked.unix);
        let answered = account
            .requests
            .answered
            .iter()
            .rev()
            .find(|answered| answered.item.same_request(item) && answered.unix >= sent)
            .filter(|answered| {
                waiting.is_none()
                    && (answered.answer != Answer::No
                        || answered.unix + parental_agent_asks::NO_AFTER <= now)
            });
        (waiting.unwrap_or(sent), answered)
    }

    /// Where the request is: sent, on its way to a linked computer, or
    /// answered. None while it goes. Under a request that could not be sent,
    /// the words of a button
    fn delivery_words(&self, item: &Item) -> Option<(Level, String, String)> {
        let (level, said, caption) = match self.sent {
            Delivery::Sending => return None,
            Delivery::Full => (
                Level::Info,
                "Too many requests are waiting",
                "A parent must answer them first.",
            ),
            Delivery::NoToday => (
                Level::Info,
                "A parent said no today",
                "You can ask again tomorrow.",
            ),
            Delivery::Failed => (Level::Warn, "The request could not be sent", "Try again"),
            Delivery::Sent(_) => return self.sent_words(item),
        };
        Some((level, tr(said).to_owned(), tr(caption).to_owned()))
    }

    fn sent_words(&self, item: &Item) -> Option<(Level, String, String)> {
        let (asked, answered) = self.followed(item);
        let what = self.item_label(item);
        if let Some(answered) = answered {
            let by = answered.who.as_ref().map(|who| who.by.as_str());
            let given = self.item_label(&answered.item);
            return Some(match (answered.answer, item.kind, by) {
                (Answer::No, ..) => (
                    Level::Info,
                    fill(tr("A parent said no to {}"), &what),
                    tr("You can ask again tomorrow.").to_owned(),
                ),
                (_, Kind::Time, Some(by)) => (
                    Level::Fine,
                    tr("{name} gave you {what}")
                        .replace("{name}", by)
                        .replace("{what}", &given),
                    tr("For today only.").to_owned(),
                ),
                (_, Kind::Time, None) => (
                    Level::Fine,
                    fill(tr("A parent gave you {}"), &given),
                    tr("For today only.").to_owned(),
                ),
                (Answer::Today, _, by) => (
                    Level::Fine,
                    fill(tr("You can open {} today"), &what),
                    allowed_by(by, true),
                ),
                (Answer::Always, _, by) => (
                    Level::Fine,
                    fill(tr("You can open {}"), &what),
                    allowed_by(by, false),
                ),
            });
        }
        // Linked: whether the other computer got it, else once it has had
        // time to
        let reached = self.linked.reached_since(asked);
        let now = self.now.as_ref().map_or(0, |now| now.unix);
        if !reached.is_empty() {
            return Some((
                Level::Fine,
                tr("Request sent").to_owned(),
                fill(
                    tr("It shows on {}. A parent can answer there."),
                    &parental_link::computers_quoted(&reached),
                ),
            ));
        }
        // No linked computer, or none that it can go to
        let computers = self.linked.working();
        if computers.is_empty() {
            return Some((
                Level::Fine,
                tr("Request sent").to_owned(),
                tr("A parent will see it when they log in.").to_owned(),
            ));
        }
        if now < i64::try_from(asked).unwrap_or(0) + 15 {
            return None;
        }
        let away = match computers.as_slice() {
            [_] => tr("{} is off or away. The request goes as soon as it is back."),
            _ => tr("{} are off or away. The request goes as soon as one of them is back."),
        };
        Some((
            Level::Info,
            tr("Request waiting").to_owned(),
            fill(away, &parental_link::computers_quoted(&computers)),
        ))
    }

    /// The child's window: what was asked, that it is sent, and what a
    /// parent who is there can do at once
    pub(super) fn ask_window<'a>(&'a self, item: &'a Item) -> Element<'a, Message> {
        let cosmic_theme::Spacing {
            space_xxs,
            space_xs,
            space_s,
            space_m,
            ..
        } = theme::spacing();
        let user = session_user();
        let account = self.account(&user);
        let name = account.map_or(user.clone(), |account| account.name.clone());
        let picture = self.asker(account);
        if self.code.password.is_some() {
            return self.password_step(picture, &name);
        }
        if self.code.step {
            return self.code_step(picture, &name);
        }
        let time = item.kind == Kind::Time;
        let answered = self.followed(item).1;
        let title = tr(match item.kind {
            Kind::Site => "{} asks for a site",
            Kind::App => "{} asks for an app",
            Kind::Time => "{} asks for more time",
        });
        // Why it is asked, until the answer
        let why = match (answered, item.kind) {
            (Some(answered), _) => {
                let at = i64::try_from(answered.unix).unwrap_or(0);
                self.now.as_ref().map_or_else(String::new, |now| {
                    fill(tr("Answered at {}."), &now.clock_of(at))
                })
            }
            (None, Kind::Site) => tr("Not among the sites allowed on this account.").to_owned(),
            (None, Kind::App) => tr("Not allowed on this account yet.").to_owned(),
            // Once given: when the session would close
            (None, Kind::Time) => self
                .child
                .as_ref()
                .and_then(|child| {
                    let (now, after) = child.texts(self.no_limit, self.extra, self.keep_bedtime);
                    after.or(now)
                })
                .unwrap_or_default(),
        };
        let (what, icon) = self.asked_item(item);
        let mut what_line = widget::row::with_capacity(2)
            .spacing(space_xs)
            .align_y(Alignment::Center)
            .push(style::row_title(what));
        if let Some(age) = self.ages.get(&item.name).filter(|_| item.kind == Kind::App) {
            what_line = what_line.push(pill_text(format!("{age}+"), false));
        }
        let card = settings::section().add(
            settings::item_row(vec![
                icon,
                widget::column::with_capacity(2)
                    .spacing(2)
                    .push(what_line)
                    .push_maybe(
                        (!why.is_empty()).then(|| style::dim_caption(why).wrapping(Wrapping::Word)),
                    )
                    .width(Length::Fill)
                    .into(),
            ])
            .spacing(space_s),
        );
        let words = self.delivery_words(item);
        let sent: Element<'_, Message> = match words {
            // (as high as "Request sent" and its caption)
            None => widget::progress_bar::indeterminate_circular()
                .size(16.0)
                .apply(widget::container)
                .center_y(Length::Fixed(44.0))
                .into(),
            Some((level, said, caption)) => widget::column::with_capacity(2)
                .spacing(space_xxs)
                .align_x(Alignment::Center)
                .push(
                    widget::row::with_capacity(2)
                        .spacing(space_xs)
                        .align_y(Alignment::Center)
                        .push(status_icon(level, 20))
                        .push(text::body(said)),
                )
                .push(if self.sent == Delivery::Failed {
                    // (here rather than with the other buttons, whose words
                    // would not all fit)
                    Element::from(widget::button::standard(caption).on_press(Message::AskAgain))
                } else {
                    style::dim_caption(caption)
                        .wrapping(Wrapping::Word)
                        .center()
                        .width(Length::Fill)
                        .into()
                })
                .into(),
        };
        let here = match (time, self.code.exists) {
            (false, true) => tr(
                "Is a parent here? They can allow it for today with the parental code or their password.",
            ),
            (false, false) => {
                tr("Is a parent here? They can allow it for today with their password.")
            }
            (true, true) => tr(
                "Is a parent here? They can give this time with the parental code or their password.",
            ),
            (true, false) => tr("Is a parent here? They can give this time with their password."),
        };
        let column = widget::column::with_capacity(6)
            .spacing(space_s)
            .padding([0, space_m])
            .align_x(Alignment::Center)
            .push(picture)
            .push(
                text::title3(self.once_read(fill(title, &name)))
                    .center()
                    .width(Length::Fill),
            )
            .push(card)
            .push(sent)
            .push(widget::space::vertical().height(space_xxs))
            // (its room stays once it leaves: nothing moves)
            .push(
                widget::container(answered.is_none().then(|| {
                    style::dim_caption(here)
                        .wrapping(Wrapping::Word)
                        .center()
                        .width(Length::Fill)
                }))
                .height(Length::Fixed(HERE_LINES * style::CAPTION_LINE)),
            );
        let allow: Option<Element<'_, Message>> = if let Some(answered) = answered {
            (!time && answered.answer != Answer::No).then(|| {
                widget::button::suggested(tr("Open"))
                    .on_press(Message::OpenAsked)
                    .into()
            })
        } else {
            let label = if time {
                self.give_label()
            } else {
                tr("Allow today").to_owned()
            };
            Some(if self.busy {
                style::button_at_work(label)
            } else {
                widget::button::suggested(label)
                    .on_press(Message::Give)
                    .into()
            })
        };
        let buttons = widget::row::with_capacity(3)
            .spacing(space_s)
            .padding([space_s, space_m, space_m, space_m])
            .push(widget::space::horizontal().width(Length::Fill))
            .push(widget::button::standard(tr("Close")).on_press(Message::Close))
            .push_maybe(allow);
        style::centered_above_buttons(column, buttons, 460.0)
    }
}

/// Every text of the child's window, for the translation check
pub(super) const TEXTS: &[&str] = &[
    "Ask a parent",
    "{} asks for more time",
    "No parent here?",
    "Send the request to {}.",
    "Ask on the linked computers.",
    "Ask",
    "It shows on {}. A parent can answer there.",
    "Request waiting",
    "{} is off or away. The request goes as soon as it is back.",
    "{} are off or away. The request goes as soon as one of them is back.",
    "Is a parent here? They can give this time with the parental code or their password.",
    "Is a parent here? They can give this time with their password.",
    "To remove today’s limit for {}.",
    "To give {time} to {name}.",
    "{} asks for a site",
    "{} asks for an app",
    "Not among the sites allowed on this account.",
    "Not allowed on this account yet.",
    "Answered at {}.",
    "Request sent",
    "A parent will see it when they log in.",
    "Too many requests are waiting",
    "A parent must answer them first.",
    "A parent said no today",
    "You can ask again tomorrow.",
    "The request could not be sent",
    "Is a parent here? They can allow it for today with the parental code or their password.",
    "Is a parent here? They can allow it for today with their password.",
    "Close",
    "Allow today",
    "To allow {what} for {name} today.",
];
