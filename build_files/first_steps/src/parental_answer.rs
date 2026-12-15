// Parental controls: the children's requests on the parent's first page
// (parental_requests.rs). One card under the check-up shows the oldest
// request waiting, and the next one takes its place once it is answered.
// "Allow…" asks whether for today or for good; the parent's password
// confirms, as for any change to the rules (sterenn-parental-helper answer).

use super::*;
use crate::i18n::tr_n;
use parental_requests::{Asked, Item, Kind};

#[derive(Clone, Debug)]
pub(super) enum AnswerMessage {
    Refuse,
    /// "Allow…": its dialog, "Today" (false) or "Always" (true) picked,
    /// confirmed, closed
    Open,
    Always(bool),
    Allow,
    Close,
    /// The helper's work done: the child, the item, the answer's word, and
    /// whether it worked (None: cancelled)
    Done(String, Item, &'static str, Outcome),
    /// The toast's Undo, after "Refuse"
    Undo(widget::ToastId, String, Item),
}

#[derive(Default)]
pub(super) struct Answering {
    /// The dialog of "Allow…", when open: whether "Always" is picked
    dialog: Option<bool>,
    /// An answer being given
    busy: bool,
}

/// When a request was made: "Today at 16:42", "Yesterday at 18:05", else
/// the day of the week
fn asked_when(unix: u64, now: &Now) -> String {
    let minute =
        i64::from(now.minute) + (i64::try_from(unix).unwrap_or(now.unix) - now.unix).div_euclid(60);
    let day = minute.div_euclid(24 * 60);
    let clock = parental_rules::clock(minute.rem_euclid(24 * 60) as u32);
    match day {
        0.. => fill(tr("Today at {}"), &clock),
        -1 => fill(tr("Yesterday at {}"), &clock),
        _ => {
            let weekday = (i64::from(now.weekday) - 1 + day).rem_euclid(7) + 1;
            tr(weekday_name(weekday as u32)).to_owned()
        }
    }
}

impl App {
    /// The requests waiting, each with its child, the oldest first
    fn waiting(&self) -> Vec<(&Account, &Asked)> {
        let mut waiting: Vec<(&Account, &Asked)> = self
            .accounts
            .iter()
            .filter(|account| account.rules.is_some())
            .flat_map(|account| {
                account
                    .requests
                    .waiting
                    .iter()
                    .map(move |asked| (account, asked))
            })
            .collect();
        waiting.sort_by_key(|(_, asked)| asked.unix);
        waiting
    }

    /// A site, or an application's name
    pub(super) fn item_label(&self, item: &Item) -> String {
        parental_agent_asks::label(item, self.apps.as_deref().unwrap_or(&self.launchers))
    }

    /// The card of the oldest request, under the check-up
    pub(super) fn request_card(&self) -> Option<Element<'_, Message>> {
        let waiting = self.waiting();
        let (account, asked) = waiting.first()?;
        let space_s = theme::spacing().space_s;
        let space_xs = theme::spacing().space_xs;
        let mut title = widget::row::with_capacity(2)
            .spacing(space_xs)
            .align_y(Alignment::Center)
            .push(style::row_title(
                tr("{name} asks for {what}")
                    .replace("{name}", &account.name)
                    .replace("{what}", &self.item_label(&asked.item)),
            ));
        if let Some(age) = self
            .ages
            .get(&asked.item.name)
            .filter(|_| asked.item.kind == Kind::App)
        {
            title = title.push(pill_text(format!("{age}+"), false));
        }
        let mut caption = vec![
            tr(match asked.item.kind {
                Kind::Site => "Site",
                Kind::App => "Application",
            })
            .to_owned(),
            self.now
                .as_ref()
                .map(|now| asked_when(asked.unix, now))
                .unwrap_or_default(),
        ];
        match waiting.len() - 1 {
            0 => {}
            more => caption.push(fill(
                tr_n("then {} more request", "then {} more requests", more as u64),
                &more.to_string(),
            )),
        }
        let free = !self.answering.busy;
        let message = |message: AnswerMessage| free.then_some(Message::Answer(message));
        // Under the check-up's card: the picture centered on its symbol, the
        // text in line with its text
        let (picture, out) = style::on_symbols(avatar(account, 32), 32);
        Some(style::status_card(
            widget::row::with_capacity(3)
                .spacing(space_s - out)
                .align_y(Alignment::Center)
                .push(picture)
                .push(
                    widget::column::with_capacity(2)
                        .push(title)
                        .push(style::dim_caption(caption.join(" · ")).wrapping(Wrapping::Word))
                        .width(Length::Fill),
                )
                .push(
                    widget::row::with_capacity(2)
                        .spacing(space_xs)
                        .push(
                            widget::button::standard(tr("Refuse"))
                                .on_press_maybe(message(AnswerMessage::Refuse)),
                        )
                        .push(
                            widget::button::standard(tr("Allow…"))
                                .on_press_maybe(message(AnswerMessage::Open)),
                        ),
                ),
            false,
            f32::INFINITY,
        ))
    }

    /// "Allow…": for today, or for good
    pub(super) fn answer_dialog(&self) -> Option<Element<'_, Message>> {
        let always = self.answering.dialog?;
        let waiting = self.waiting();
        let (account, asked) = waiting.first()?;
        let what = self.item_label(&asked.item);
        let name = &account.name;
        let captions = match asked.item.kind {
            Kind::Site => [
                tr("Until midnight. Tomorrow, the site is blocked again.").to_owned(),
                tr("The site joins {name}’s allowed sites. You can remove it on their page, Internet tab.")
                    .replace("{name}", name),
            ],
            Kind::App => [
                fill(
                    tr("Until midnight. Tomorrow, the application is closed to {} again."),
                    name,
                ),
                tr("The application joins {name}’s allowed applications. You can remove it on their page, Applications tab.")
                    .replace("{name}", name),
            ],
        };
        let captions = captions
            .into_iter()
            .map(|caption| {
                style::dim_caption(caption)
                    .wrapping(Wrapping::Word)
                    .center()
                    .width(Length::Fill)
                    .into()
            })
            .collect();
        let choices = widget::container(style::choices(
            &[tr("Today"), tr("Always")],
            usize::from(always),
            |index| Message::Answer(AnswerMessage::Always(index == 1)),
        ))
        .center_x(Length::Fill);
        let space_s = theme::spacing().space_s;
        let age = self
            .ages
            .get(&asked.item.name)
            .filter(|_| asked.item.kind == Kind::App)
            .map(|age| {
                style::dim_caption(fill(
                    tr("Age suggested by the app store (Flathub): {}."),
                    &age.to_string(),
                ))
                .wrapping(Wrapping::Word)
                .center()
                .width(Length::Fill)
            });
        let control = widget::column::with_capacity(3)
            .spacing(space_s)
            .push_maybe(age)
            .push(choices)
            .push(style::one_of(captions, usize::from(always)));
        let allow: Element<'_, Message> = if self.answering.busy {
            widget::progress_bar::indeterminate_circular().into()
        } else {
            widget::button::suggested(tr("Allow"))
                .on_press(Message::Answer(AnswerMessage::Allow))
                .into()
        };
        Some(
            widget::dialog()
                .title(
                    tr("Allow {what} for {name}?")
                        .replace("{what}", &what)
                        .replace("{name}", name),
                )
                .control(control)
                .primary_action(allow)
                .secondary_action(
                    widget::button::standard(tr("Cancel"))
                        .on_press(Message::Answer(AnswerMessage::Close)),
                )
                .into(),
        )
    }

    /// Gives an answer with the helper (a parent's password)
    fn give_answer(&mut self, user: String, item: Item, word: &'static str) -> Task<Message> {
        self.answering.busy = true;
        self.card = None;
        let mut args = vec![HELPER.to_owned(), "answer".to_owned(), user.clone()];
        args.extend(item.args());
        args.push(word.to_owned());
        Task::perform(failure::run("pkexec", args, None), move |result| {
            cosmic::Action::App(Message::Answer(AnswerMessage::Done(
                user.clone(),
                item.clone(),
                word,
                result,
            )))
        })
    }

    pub(super) fn answer_update(&mut self, message: AnswerMessage) -> Task<Message> {
        let first = self
            .waiting()
            .first()
            .map(|(account, asked)| (account.user.clone(), asked.item.clone()));
        match message {
            AnswerMessage::Refuse => {
                let Some((user, item)) = first.filter(|_| !self.answering.busy) else {
                    return Task::none();
                };
                // The next request at once; back if the parent cancels
                if let Some(account) = self.accounts.iter_mut().find(|a| a.user == user) {
                    account.requests.waiting.retain(|asked| asked.item != item);
                }
                return self.give_answer(user, item, "no");
            }
            AnswerMessage::Open => self.answering.dialog = Some(false),
            AnswerMessage::Always(always) => {
                if self.answering.dialog.is_some() && !self.answering.busy {
                    self.answering.dialog = Some(always);
                }
            }
            AnswerMessage::Close => {
                if !self.answering.busy {
                    self.answering.dialog = None;
                }
            }
            AnswerMessage::Allow => {
                let (Some(always), Some((user, item))) = (self.answering.dialog, first) else {
                    return Task::none();
                };
                if self.answering.busy {
                    return Task::none();
                }
                return self.give_answer(user, item, if always { "always" } else { "today" });
            }
            AnswerMessage::Done(user, item, word, result) => {
                self.answering.busy = false;
                // After an answer, the files again: on another adult's
                // account, the helper hands them over anew (Always changed
                // the rules too)
                let refresh = if matches!(result, Some(Ok(()))) {
                    self.reload()
                } else {
                    self.refresh()
                };
                let name = self
                    .account(&user)
                    .map_or(user.clone(), |account| account.name.clone());
                let what = self.item_label(&item);
                let toast = match (result, word) {
                    (Some(Ok(())), "no") => {
                        let text = tr("Request refused: {what} for {name}.")
                            .replace("{what}", &what)
                            .replace("{name}", &name);
                        widget::toaster::Toast::new(text)
                            .action(tr("Undo").to_owned(), move |id| {
                                Message::Answer(AnswerMessage::Undo(id, user.clone(), item.clone()))
                            })
                            .duration(widget::toaster::Duration::Long)
                    }
                    (Some(Ok(())), "today" | "always") => {
                        self.answering.dialog = None;
                        widget::toaster::Toast::new(
                            tr(if word == "today" {
                                "{what} allowed for {name} until midnight."
                            } else {
                                "{what} allowed for {name}."
                            })
                            .replace("{what}", &what)
                            .replace("{name}", &name),
                        )
                    }
                    (Some(Err(failure)), _) => {
                        self.answering.dialog = None;
                        self.card = Some(Card::new(
                            tr("A child’s request"),
                            failure,
                            Retry::Answer(user, item, word),
                        ));
                        return refresh;
                    }
                    _ => return refresh,
                };
                let toast = self.toasts.push(toast).map(cosmic::Action::App);
                return Task::batch([refresh, toast]);
            }
            AnswerMessage::Undo(id, user, item) => {
                self.toasts.remove(id);
                return self.give_answer(user, item, "undo");
            }
        }
        Task::none()
    }

    /// A card's "Try again"
    pub(super) fn answer_again(
        &mut self,
        user: String,
        item: Item,
        word: &'static str,
    ) -> Task<Message> {
        self.give_answer(user, item, word)
    }
}

/// Every text of the requests on the parent's side, for the translation
/// check
pub(super) const TEXTS: &[&str] = &[
    "{name} asks for {what}",
    "Site",
    "Application",
    "Today at {}",
    "Yesterday at {}",
    "then {} more request",
    "then {} more requests",
    "Refuse",
    "Allow…",
    "Until midnight. Tomorrow, the site is blocked again.",
    "The site joins {name}’s allowed sites. You can remove it on their page, Internet tab.",
    "Until midnight. Tomorrow, the application is closed to {} again.",
    "The application joins {name}’s allowed applications. You can remove it on their page, Applications tab.",
    "Today",
    "Always",
    "Age suggested by the app store (Flathub): {}.",
    "Allow",
    "Cancel",
    "Allow {what} for {name}?",
    "Request refused: {what} for {name}.",
    "Undo",
    "{what} allowed for {name} until midnight.",
    "{what} allowed for {name}.",
    "A child’s request",
    // The notifications of a session (parental_agent_asks.rs)
    "The site {} is not allowed",
    "This account only opens the sites a parent allowed.",
    "{} is not allowed",
    "A parent must allow it first.",
    "You can open {} today",
    "A parent allowed it until midnight.",
    "You can open {}",
    "A parent allowed it.",
    "A parent said no to {}",
    "{} request from your children",
    "{} requests from your children",
    "They wait for your answer in Parental controls.",
    "Answer",
    // The child's History tab (parental_grants.rs)
    "Allowed until midnight",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_when_a_request_was_made() {
        // Tuesday 2026-12-08 at 18:00
        let now = Now {
            date: "2026-12-08".to_owned(),
            minute: 18 * 60,
            weekday: 2,
            unix: 1_800_000_000,
        };
        let at = |minutes_ago: i64| u64::try_from(now.unix - minutes_ago * 60).unwrap_or(0);
        assert_eq!(asked_when(at(78), &now), "Today at 16:42");
        assert_eq!(asked_when(at(18 * 60 + 5), &now), "Yesterday at 23:55");
        assert_eq!(asked_when(at(24 * 60), &now), "Yesterday at 18:00");
        // Before yesterday: the day of the week (Saturday)
        assert_eq!(asked_when(at(3 * 24 * 60), &now), "Saturday");
    }
}
