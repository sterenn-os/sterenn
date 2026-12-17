// Parental controls: the child's "Ask a parent" window, opened from the
// notification of a site or an application that the service refused
// (parental_agent_asks.rs). The request goes as the window opens, and the
// parent sees it in Parental controls. A parent who is there can also allow
// it until midnight, with the parental code or their password, as for more
// time (parental_code_view.rs).

use super::*;
use parental_checkup::{Level, status_icon};
use parental_requests::{Item, Kind};

/// Sends a request, without a password: the service only takes what it
/// refused lately
const ASK: &str = "/usr/libexec/sterenn-parental-ask";

/// What became of the child's request
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Delivery {
    #[default]
    Sending,
    Sent,
    /// Too many requests wait already
    Full,
    /// A parent said no today
    NoToday,
    Failed,
}

/// `--ask site|app NAME`: the item asked for (inside, None: not one)
pub(super) fn asked(args: &[String]) -> Option<Option<Item>> {
    let at = args.iter().position(|arg| arg == "--ask")?;
    let item = args.get(at + 1).zip(args.get(at + 2));
    Some(item.and_then(|(kind, name)| Item::new(kind, name)))
}

/// Sends the request (sterenn-parental-ask's exit status says how it went)
pub(super) fn send(item: &Item) -> Task<Message> {
    let mut args = vec![ASK.to_owned(), user_name()];
    args.extend(item.args());
    Task::perform(
        async move {
            let output = tokio::process::Command::new("pkexec")
                .args(&args)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::piped())
                .output()
                .await;
            match output.as_ref().map(|output| output.status.code()) {
                Ok(Some(0)) => Delivery::Sent,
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

impl App {
    /// The words of the item asked for (an application's name) and its
    /// picture
    fn asked_item(&self, item: &Item) -> (String, Element<'_, Message>) {
        match item.kind {
            Kind::Site => (
                item.name.clone(),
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
        }
    }

    /// What the parent confirms in the code's and the password's steps
    pub(super) fn ask_what_for(&self, item: &Item, name: &str) -> String {
        tr("To allow {what} for {name} today.")
            .replace("{what}", &self.asked_item(item).0)
            .replace("{name}", name)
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
        let user = user_name();
        let account = self.account(&user);
        let name = account.map_or(user.clone(), |account| account.name.clone());
        let picture: Element<'_, Message> = match account {
            Some(account) => avatar(account, 96),
            None => widget::icon::from_name(ICON).size(96).into(),
        };
        if self.code.password.is_some() {
            return self.password_step(picture, &name);
        }
        if self.code.step {
            return self.code_step(picture, &name);
        }
        let (title, why) = match item.kind {
            Kind::Site => (
                tr("{} asks for a site"),
                tr("Not among the sites allowed on this account."),
            ),
            Kind::App => (
                tr("{} asks for an application"),
                tr("Not allowed on this account yet."),
            ),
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
                    .push(style::dim_caption(why).wrapping(Wrapping::Word))
                    .width(Length::Fill)
                    .into(),
            ])
            .spacing(space_s),
        );
        let (level, said, caption) = match self.sent {
            Delivery::Sending => (None, "", ""),
            Delivery::Sent => (
                Some(Level::Fine),
                "Request sent",
                "A parent will see it when they log in.",
            ),
            Delivery::Full => (
                Some(Level::Info),
                "Too many requests are waiting",
                "A parent must answer them first.",
            ),
            Delivery::NoToday => (
                Some(Level::Info),
                "A parent said no today",
                "You can ask again tomorrow.",
            ),
            Delivery::Failed => (
                Some(Level::Warn),
                "The request could not be sent",
                "Try again later.",
            ),
        };
        let sent: Element<'_, Message> = match level {
            None => widget::progress_bar::indeterminate_circular().into(),
            Some(level) => widget::column::with_capacity(2)
                .spacing(space_xxs)
                .align_x(Alignment::Center)
                .push(
                    widget::row::with_capacity(2)
                        .spacing(space_xs)
                        .align_y(Alignment::Center)
                        .push(status_icon(level, 20))
                        .push(text::body(tr(said))),
                )
                .push(style::dim_caption(tr(caption)).center().width(Length::Fill))
                .into(),
        };
        let here = if self.code.exists {
            tr(
                "Is a parent here? They can allow it for today with the parental code or their password.",
            )
        } else {
            tr("Is a parent here? They can allow it for today with their password.")
        };
        let column = widget::column::with_capacity(6)
            .spacing(space_s)
            .padding([0, space_m])
            .align_x(Alignment::Center)
            .push(picture)
            .push(
                text::title3(fill(title, &name))
                    .center()
                    .width(Length::Fill),
            )
            .push(card)
            .push(sent)
            .push(widget::space::vertical().height(space_xxs))
            .push(
                style::dim_caption(here)
                    .wrapping(Wrapping::Word)
                    .center()
                    .width(Length::Fill),
            );
        let allow: Element<'_, Message> = if self.busy {
            widget::progress_bar::indeterminate_circular().into()
        } else {
            widget::button::suggested(tr("Allow today"))
                .on_press(Message::Give)
                .into()
        };
        let buttons = widget::row::with_capacity(3)
            .spacing(space_s)
            .padding([space_s, space_m, space_m, space_m])
            .push(widget::space::horizontal().width(Length::Fill))
            .push(widget::button::standard(tr("Close")).on_press(Message::Close))
            .push(allow);
        style::centered_above_buttons(column, buttons, 460.0)
    }
}

/// Every text of the child's window, for the translation check
pub(super) const TEXTS: &[&str] = &[
    "Ask a parent",
    "{} asks for a site",
    "{} asks for an application",
    "Not among the sites allowed on this account.",
    "Not allowed on this account yet.",
    "Request sent",
    "A parent will see it when they log in.",
    "Too many requests are waiting",
    "A parent must answer them first.",
    "A parent said no today",
    "You can ask again tomorrow.",
    "The request could not be sent",
    "Try again later.",
    "Is a parent here? They can allow it for today with the parental code or their password.",
    "Is a parent here? They can allow it for today with their password.",
    "Close",
    "Allow today",
    "To allow {what} for {name} today.",
];
