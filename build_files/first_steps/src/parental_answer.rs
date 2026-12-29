// Parental controls: the children's requests on the parent's first page
// (parental_requests.rs), this computer's and those of the computers linked
// to it (parental_linked.rs). One card under the check-up shows the oldest
// request waiting, and the next one takes its place once it is answered.
// "Allow…" asks whether for today or for good, "Give…" how much time. The
// parent's password confirms, as for any change to the rules
// (sterenn-parental-helper answer, or answer-remote, which signs the answer
// for the linked computer).

use super::*;
use crate::i18n::tr_n;
use parental_requests::{Asked, Item, Kind, Time};
use sterenn_apps::parental_links::Child;

/// A request being answered: whose, what, and where it was made
#[derive(Clone, Debug)]
pub(super) struct Target {
    pub(super) user: String,
    /// The child's name, as shown
    pub(super) name: String,
    /// What was asked. For time, the time given
    pub(super) item: Item,
    pub(super) remote: Option<Remote>,
}

/// A linked computer's request: that computer, and the request's id
#[derive(Clone, Debug)]
pub(super) struct Remote {
    pub(super) link: String,
    pub(super) computer: String,
    pub(super) id: String,
}

#[derive(Clone, Debug)]
pub(super) enum AnswerMessage {
    Refuse,
    /// "Allow…" or "Give…": its dialog, "Today" (false) or "Always" (true)
    /// picked, confirmed, closed
    Open,
    Always(bool),
    Allow,
    Close,
    /// The helper's work done: the request, the answer's word, and whether
    /// it worked (None: canceled)
    Done(Box<Target>, &'static str, Outcome),
    /// The toast's Undo, after "Refuse"
    Undo(widget::ToastId, Box<Target>),
}

#[derive(Default)]
pub(super) struct Answering {
    /// The dialog, when open: whether "Always" is picked
    dialog: Option<bool>,
    /// An answer being given
    busy: bool,
    /// The request the dialog answers, as it was when it opened
    target: Option<Target>,
}

/// A request waiting, on this computer or a linked one
struct Pending<'a> {
    target: Target,
    asked: &'a Asked,
    account: Option<&'a Account>,
    child: Option<&'a Child>,
}

/// When a request was made: "Today at 16:42", "Yesterday at 18:05", else
/// the day of the week
fn asked_when(unix: u64, now: &Now) -> String {
    let at = i64::try_from(unix).unwrap_or(now.unix);
    let day = now.minute_of(at).div_euclid(24 * 60);
    let clock = now.clock_of(at);
    match day {
        0.. => fill(tr("Today at {}"), &clock),
        -1 => fill(tr("Yesterday at {}"), &clock),
        _ => {
            let weekday = (i64::from(now.weekday) - 1 + day).rem_euclid(7) + 1;
            tr(weekday_name(weekday as u32)).to_owned()
        }
    }
}

/// The time chosen in the dialog
fn chosen(no_limit: bool, extra: u32, keep_bedtime: bool) -> Time {
    if no_limit {
        Time::Day
    } else {
        Time::Minutes(extra, !keep_bedtime)
    }
}

impl App {
    /// The requests waiting, the oldest first: this computer's children's,
    /// then those of the linked computers that wait for an answer from here
    fn waiting(&self) -> Vec<Pending<'_>> {
        let now = self.now.as_ref();
        let today = now.map_or("", |now| now.date.as_str());
        let local = self
            .accounts
            .iter()
            .filter(|account| account.rules.is_some())
            .flat_map(|account| {
                account
                    .requests
                    .waiting
                    .iter()
                    .filter(|asked| asked.item.kind != Kind::Time || asked.day == today)
                    .map(move |asked| Pending {
                        target: Target {
                            user: account.user.clone(),
                            name: account.name.clone(),
                            item: asked.item.clone(),
                            remote: None,
                        },
                        asked,
                        account: Some(account),
                        child: None,
                    })
            });
        let remote = self
            .linked
            .waiting_at(now)
            .into_iter()
            .map(|waiting| Pending {
                target: Target {
                    user: waiting.child.user.clone(),
                    name: waiting.child.name.clone(),
                    item: waiting.asked.item.clone(),
                    remote: Some(Remote {
                        link: waiting.link.to_owned(),
                        computer: waiting.computer.to_owned(),
                        id: waiting.asked.id.clone(),
                    }),
                },
                asked: waiting.asked,
                account: None,
                child: Some(waiting.child),
            });
        let mut waiting: Vec<Pending<'_>> = local.chain(remote).collect();
        waiting.sort_by_key(|pending| pending.asked.unix);
        waiting
    }

    /// A site, an application's name, or the time asked for
    pub(super) fn item_label(&self, item: &Item) -> String {
        parental_agent_asks::label(item, self.apps.as_deref().unwrap_or(&self.launchers))
    }

    /// The suggested age of an application asked for, if it has one
    fn age_of(&self, item: &Item) -> Option<u8> {
        self.ages
            .get(&item.name)
            .copied()
            .filter(|_| item.kind == Kind::App)
    }

    /// The child's allowed sites leave no room for the one asked for
    fn no_room_for(&self, target: &Target) -> bool {
        let rules = match &target.remote {
            None => self
                .accounts
                .iter()
                .find(|account| account.user == target.user)
                .and_then(|account| account.rules.as_ref()),
            Some(remote) => self
                .linked
                .lists
                .iter()
                .filter(|list| list.id == remote.link)
                .flat_map(|list| &list.children)
                .find(|child| child.user == target.user)
                .map(|child| &child.rules),
        };
        target.item.kind == Kind::Site
            && rules.is_some_and(|rules| !parental_sites::takes(rules, &target.item.name))
    }

    /// The card of the oldest request, in the check-up's place
    pub(super) fn request_card(&self) -> Option<Element<'_, Message>> {
        let waiting = self.waiting();
        let pending = waiting.first()?;
        let item = &pending.target.item;
        let space_s = theme::spacing().space_s;
        let space_xs = theme::spacing().space_xs;
        // The line stays short: bedtime is said under it
        let late = matches!(item.as_time(), Some(Time::Minutes(_, true)));
        let short = match item.as_time() {
            Some(Time::Minutes(minutes, true)) => Item::time(Time::Minutes(minutes, false)),
            _ => item.clone(),
        };
        let mut title = widget::row::with_capacity(2)
            .spacing(space_xs)
            .align_y(Alignment::Center)
            .push(style::row_title(
                tr("{name} asks for {what}")
                    .replace("{name}", &pending.target.name)
                    .replace("{what}", &self.item_label(&short)),
            ));
        if let Some(age) = self.age_of(item) {
            title = title.push(pill_text(format!("{age}+"), false));
        }
        let mut caption = vec![
            self.now
                .as_ref()
                .map(|now| asked_when(pending.asked.unix, now))
                .unwrap_or_default(),
            tr(match item.kind {
                Kind::Site => "Site",
                Kind::App => "App",
                Kind::Time if late => "Past bedtime",
                Kind::Time => "Screen time",
            })
            .to_owned(),
        ];
        // Made on another computer: its name
        if let Some(remote) = &pending.target.remote {
            caption.push(remote.computer.clone());
        }
        match waiting.len() - 1 {
            0 => {}
            more => caption.push(fill(
                tr_n("then {} more request", "then {} more requests", more as u64),
                &more.to_string(),
            )),
        }
        let free = !self.answering.busy;
        let message = |message: AnswerMessage| free.then_some(Message::Answer(message));
        let picture = match (pending.account, pending.child) {
            (Some(account), _) => avatar(account, 32),
            (None, Some(child)) => self.linked.picture(child, 32),
            (None, None) => widget::icon::from_name("avatar-default-symbolic")
                .size(32)
                .into(),
        };
        // In the check-up's place: the picture centered on its symbol, the
        // text in line with its text
        let (picture, out) = style::on_symbols(picture, 32);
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
                            widget::button::standard(tr(if item.kind == Kind::Time {
                                "Give…"
                            } else {
                                "Allow…"
                            }))
                            .on_press_maybe(message(AnswerMessage::Open)),
                        ),
                ),
            false,
            f32::INFINITY,
        ))
    }

    /// The dialog open is about more time: the choices keep the child's
    /// time it opened with
    pub(super) fn answering_time(&self) -> bool {
        self.answering.dialog.is_some()
            && self
                .answering
                .target
                .as_ref()
                .is_some_and(|target| target.item.kind == Kind::Time)
    }

    /// "Allow…": for today, or for good. "Give…": how much time
    pub(super) fn answer_dialog(&self) -> Option<Element<'_, Message>> {
        let always = self.answering.dialog?;
        let target = self.answering.target.as_ref()?;
        if target.item.kind == Kind::Time {
            return Some(self.give_dialog(target));
        }
        let what = self.item_label(&target.item);
        let name = &target.name;
        let removed_there = |text: &'static str| {
            let computer = target.remote.as_ref().map_or("", |r| r.computer.as_str());
            tr(text)
                .replace("{name}", name)
                .replace("{computer}", computer)
        };
        let no_room = self.no_room_for(target);
        let mut captions = match (target.item.kind, &target.remote) {
            (Kind::Site, None) => [
                tr("Until midnight. Tomorrow, the site is blocked again.").to_owned(),
                tr("The site joins {name}’s allowed sites. You can remove it on their page, Internet tab.")
                    .replace("{name}", name),
            ],
            (Kind::Site, Some(_)) => [
                tr("Until midnight. Tomorrow, the site is blocked again.").to_owned(),
                removed_there("The site joins {name}’s allowed sites. A parent can remove it on “{computer}”."),
            ],
            (_, None) => [
                fill(
                    tr("Until midnight. Tomorrow, the app is closed to {} again."),
                    name,
                ),
                tr("The app joins {name}’s allowed apps. You can remove it on their page, Apps tab.")
                    .replace("{name}", name),
            ],
            (_, Some(_)) => [
                fill(
                    tr("Until midnight. Tomorrow, the app is closed to {} again."),
                    name,
                ),
                removed_there("The app joins {name}’s allowed apps. A parent can remove it on “{computer}”."),
            ],
        };
        if no_room {
            captions[1] = parental_site_lists::at_most();
        }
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
        let age = self.age_of(&target.item).map(|age| {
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
            style::button_at_work(tr("Allow"))
        } else {
            widget::button::suggested(tr("Allow"))
                .on_press_maybe(
                    (!(always && no_room)).then_some(Message::Answer(AnswerMessage::Allow)),
                )
                .into()
        };
        let mut dialog = widget::dialog().title(
            tr("Allow {what} for {name}?")
                .replace("{what}", &what)
                .replace("{name}", name),
        );
        if let Some(remote) = &target.remote {
            dialog = dialog.body(fill(tr("On “{}”."), &remote.computer));
        }
        Some(
            dialog
                .control(control)
                .primary_action(allow)
                .secondary_action(self.cancel_answer())
                .into(),
        )
    }

    /// "Give…": the choices of More time, from what the child asked for,
    /// with the child's time as its computer last said it
    fn give_dialog(&self, target: &Target) -> Element<'_, Message> {
        let (choices, status) = self.more_time_choices();
        let status = match (&target.remote, status) {
            (Some(remote), Some(status)) => Some(format!(
                "{} {status}",
                fill(tr("On “{}”."), &remote.computer)
            )),
            (Some(remote), None) => Some(fill(tr("On “{}”."), &remote.computer)),
            (None, status) => status,
        };
        let give: Element<'_, Message> = if self.answering.busy {
            style::button_at_work(self.give_label())
        } else {
            widget::button::suggested(self.give_label())
                .on_press(Message::Answer(AnswerMessage::Allow))
                .into()
        };
        let mut dialog = widget::dialog()
            .title(fill(tr("More time for {}"), &target.name))
            .control(choices)
            .primary_action(give)
            .secondary_action(self.cancel_answer());
        if let Some(status) = status {
            dialog = dialog.body(status);
        }
        dialog.into()
    }

    /// Greyed while the answer is being written
    fn cancel_answer(&self) -> Element<'_, Message> {
        let closes = Message::Answer(AnswerMessage::Close);
        widget::button::standard(tr("Cancel"))
            .on_press_maybe((!self.answering.busy).then_some(closes))
            .into()
    }

    /// Opens the dialog of the oldest request. For time, from the amount
    /// asked for
    fn open_answer(&mut self) {
        let Some((target, child)) = self
            .waiting()
            .first()
            .map(|pending| (pending.target.clone(), pending.child.map(ChildTime::of)))
        else {
            return;
        };
        if let Some(time) = target.item.as_time() {
            (self.no_limit, self.extra, self.keep_bedtime) = match time {
                Time::Day => (true, 30, true),
                Time::Minutes(minutes, late) => (
                    false,
                    if EXTRA_CHOICES.contains(&minutes) {
                        minutes
                    } else {
                        30
                    },
                    !late,
                ),
            };
            self.child = match &target.remote {
                Some(_) => child,
                None => ChildTime::read(&target.user),
            };
            // An amount chosen instead: as from the child's page
            if self.no_limit {
                self.keep_bedtime = !self.child.as_ref().is_some_and(ChildTime::in_bedtime);
            }
        }
        self.answering.target = Some(target);
        self.answering.dialog = Some(false);
    }

    /// Gives an answer with the helper (a parent's password)
    pub(super) fn give_answer(&mut self, target: Target, word: &'static str) -> Task<Message> {
        self.answering.busy = true;
        self.card = None;
        let mut args = vec![HELPER.to_owned()];
        let name = target.item.line();
        match (&target.remote, word) {
            (Some(remote), "undo") => {
                args.extend(["answer-remote-undo".to_owned(), remote.id.clone()]);
            }
            (Some(remote), _) => {
                args.extend([
                    "answer-remote".to_owned(),
                    remote.link.clone(),
                    remote.id.clone(),
                    target.user.clone(),
                ]);
                args.extend(target.item.args());
                args.push(word.to_owned());
            }
            (None, _) => {
                args.extend(["answer".to_owned(), target.user.clone()]);
                args.extend(target.item.args());
                args.push(word.to_owned());
            }
        }
        Task::perform(failure::run("pkexec", args, Some(name)), move |result| {
            cosmic::Action::App(Message::Answer(AnswerMessage::Done(
                Box::new(target.clone()),
                word,
                result,
            )))
        })
    }

    /// The request leaves the card at once (back if the parent cancels)
    fn hide(&mut self, target: &Target) {
        match &target.remote {
            None => {
                if let Some(account) = self.accounts.iter_mut().find(|a| a.user == target.user) {
                    account
                        .requests
                        .waiting
                        .retain(|asked| !asked.item.same_request(&target.item));
                }
            }
            Some(remote) => {
                for list in self.linked.lists.iter_mut().filter(|l| l.id == remote.link) {
                    for child in list.children.iter_mut() {
                        child.requests.waiting.retain(|asked| asked.id != remote.id);
                    }
                }
            }
        }
    }

    pub(super) fn answer_update(&mut self, message: AnswerMessage) -> Task<Message> {
        match message {
            AnswerMessage::Refuse => {
                let Some(target) = self
                    .waiting()
                    .first()
                    .map(|pending| pending.target.clone())
                    .filter(|_| !self.answering.busy)
                else {
                    return Task::none();
                };
                self.hide(&target);
                return self.give_answer(target, "no");
            }
            AnswerMessage::Open => self.open_answer(),
            AnswerMessage::Always(always) => {
                if self.answering.dialog.is_some() && !self.answering.busy {
                    self.answering.dialog = Some(always);
                }
            }
            AnswerMessage::Close => {
                if !self.answering.busy {
                    self.answering.dialog = None;
                    self.answering.target = None;
                }
            }
            AnswerMessage::Allow => {
                let (Some(always), Some(mut target)) =
                    (self.answering.dialog, self.answering.target.clone())
                else {
                    return Task::none();
                };
                if self.answering.busy || (always && self.no_room_for(&target)) {
                    return Task::none();
                }
                if target.item.kind == Kind::Time {
                    target.item = Item::time(chosen(self.no_limit, self.extra, self.keep_bedtime));
                    return self.give_answer(target, "today");
                }
                return self.give_answer(target, if always { "always" } else { "today" });
            }
            AnswerMessage::Done(target, word, result) => {
                return self.answered(*target, word, result);
            }
            AnswerMessage::Undo(id, target) => {
                self.toasts.remove(id);
                return self.give_answer(*target, "undo");
            }
        }
        Task::none()
    }

    /// An answer given (or not): a toast, Undo after "Refuse", the files
    /// read again
    fn answered(&mut self, target: Target, word: &'static str, result: Outcome) -> Task<Message> {
        self.answering.busy = false;
        // After an answer, the files again: on another adult's account, the
        // helper hands them over anew (Always changed the rules too)
        let refresh = if matches!(result, Some(Ok(()))) {
            self.reload()
        } else {
            self.refresh()
        };
        let what = self.item_label(&target.item);
        let name = target.name.clone();
        let toast = match (result, word) {
            (Some(Ok(())), "no") => {
                let text = tr("Request refused: {what} for {name}.")
                    .replace("{what}", &parental_site_lists::in_a_toast(&what))
                    .replace("{name}", &name);
                let target = Box::new(target);
                self.toasts
                    .with_undo(widget::toaster::Toast::new(text), move |id| {
                        Message::Answer(AnswerMessage::Undo(id, target.clone()))
                    })
            }
            (Some(Ok(())), "today" | "always") => {
                self.answering.dialog = None;
                self.answering.target = None;
                // (answered: the next request takes its place)
                self.hide(&target);
                let text = if target.item.kind == Kind::Time {
                    fill(tr("More time given to {}."), &name)
                } else {
                    tr(if word == "today" {
                        "{what} allowed for {name} until midnight."
                    } else {
                        "{what} allowed for {name}."
                    })
                    .replace("{what}", &what)
                    .replace("{name}", &name)
                };
                widget::toaster::Toast::new(text)
            }
            (Some(Err(failure)), _) => {
                self.answering.dialog = None;
                self.answering.target = None;
                self.failed(
                    tr("A child’s request"),
                    failure,
                    Retry::Answer(Box::new(target), word),
                );
                return refresh;
            }
            _ => return refresh,
        };
        let toast = self.toasts.push(toast).map(cosmic::Action::App);
        Task::batch([refresh, toast])
    }
}

/// Every text of the requests on the parent's side, for the translation
/// check
pub(super) const TEXTS: &[&str] = &[
    "{name} asks for {what}",
    "Site",
    "App",
    "Screen time",
    "Past bedtime",
    "Give…",
    "The site joins {name}’s allowed sites. A parent can remove it on “{computer}”.",
    "The app joins {name}’s allowed apps. A parent can remove it on “{computer}”.",
    "On “{}”.",
    "More time for {}",
    "More time given to {}.",
    // More time, as a request names it (parental_agent_asks.rs)
    "a day without a limit",
    "{} more",
    "{} more, past bedtime",
    "Today at {}",
    "Yesterday at {}",
    "then {} more request",
    "then {} more requests",
    "Refuse",
    "Allow…",
    "Until midnight. Tomorrow, the site is blocked again.",
    "The site joins {name}’s allowed sites. You can remove it on their page, Internet tab.",
    "Until midnight. Tomorrow, the app is closed to {} again.",
    "The app joins {name}’s allowed apps. You can remove it on their page, Apps tab.",
    "Today",
    "Always",
    "Age suggested by the app store (Flathub): {}.",
    "Allow",
    "Cancel",
    "Allow {what} for {name}?",
    "Request refused: {what} for {name}.",
    "Undo (Ctrl + Z)",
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
    "{name} allowed it until midnight.",
    "You can open {}",
    "A parent allowed it.",
    "{name} allowed it.",
    "A parent said no to {}",
    "{name} gave you {what}",
    "A parent gave you {}",
    "For today only.",
    "On “{}”. It waits for your answer in Parental controls.",
    "It waits for your answer in Parental controls.",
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
        // Asked at 17:59:50, read at 18:00:45: still 17:59
        let later = Now {
            unix: now.unix + 45,
            ..now.clone()
        };
        assert_eq!(asked_when(at(0) - 10, &later), "Today at 17:59");
        assert_eq!(asked_when(at(0) + 10, &later), "Today at 18:00");
    }
}
