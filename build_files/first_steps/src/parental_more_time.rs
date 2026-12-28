// Parental controls: the "more time" window, opened in a child's session by
// the warning before it closes (parental_agent.rs). A parent gives some more
// time, or no limit for the day, with their password or the parental code
// (parental_code_view.rs). The window shows when the session will close.
// The same choices open from a child's page in the parent's own account
// ("More time…"), in a dialog over the page, even once the child's session
// has closed: there, the parent confirms with their own password.

use super::*;

impl App {
    /// What sterenn-parental-extend (or -extend-code) gets: the child, then
    /// the amount, or no limit today
    pub(super) fn extend_args(&self) -> Vec<String> {
        let mut args = vec![self.more_time_user()];
        // Or what a child asked for, allowed until midnight, or the time
        // it asked for
        if let Mode::Ask(item) = &self.mode {
            match item.as_time() {
                Some(time) => args.extend(time.extend_args()),
                None => {
                    args.push("allow".to_owned());
                    args.extend(item.args());
                }
            }
            return args;
        }
        if self.no_limit {
            args.push("day".to_owned());
        } else {
            args.push(self.extra.to_string());
            args.push(if self.keep_bedtime { "bedtime" } else { "late" }.to_owned());
        }
        args
    }

    /// The name of what the child asked for, which `extend_args` leaves to
    /// the standard input ("-")
    pub(super) fn extend_input(&self) -> String {
        match &self.mode {
            Mode::Ask(item) if item.as_time().is_none() => item.line(),
            _ => String::new(),
        }
    }

    /// Gives the time chosen, with a parent's password
    pub(super) fn give_with_password(&mut self) -> Task<Message> {
        self.busy = true;
        self.card = None;
        let mut args = vec![EXTEND.to_owned()];
        args.extend(self.extend_args());
        let input = self.extend_input();
        Task::perform(failure::run("pkexec", args, Some(input)), |result| {
            cosmic::Action::App(Message::Given(result))
        })
    }

    /// The child the time is for: the session's own account, or the one
    /// whose page the parent opened it from
    pub(super) fn more_time_user(&self) -> String {
        match &self.page {
            Page::MoreTime(user) => user.clone(),
            _ => session_user(),
        }
    }

    /// The picture of the child whose window this is: its place stays empty
    /// until the accounts are read
    pub(super) fn asker<'a>(&self, account: Option<&Account>) -> Element<'a, Message> {
        match account {
            Some(account) => avatar(account, 96),
            None if self.accounts_read => widget::icon::from_name(ICON).size(96).into(),
            None => widget::space().width(96).height(96).into(),
        }
    }

    /// A title with someone's name: an empty line until the accounts are
    /// read, as only the user name is known before
    pub(super) fn once_read(&self, title: String) -> String {
        if self.accounts_read {
            title
        } else {
            " ".to_owned()
        }
    }

    /// "More time…" on a child's page: the page, from the usual amount
    pub(super) fn open_more_time(&mut self, user: String) {
        self.extra = 30;
        self.no_limit = false;
        self.child = ChildTime::read(&user);
        // Asked at bedtime: the time is for tonight, unless the parent keeps
        // to bedtime
        self.keep_bedtime = !self.child.as_ref().is_some_and(ChildTime::in_bedtime);
        self.page = Page::MoreTime(user);
    }

    /// Given: the child's window closes. The parent's page goes back to
    /// the child's, and says so
    pub(super) fn more_time_given(&mut self) -> Task<Message> {
        if !matches!(self.mode, Mode::Parent { .. }) {
            sterenn_apps::quit();
        }
        let Page::MoreTime(user) = &self.page else {
            return Task::none();
        };
        let user = user.clone();
        let name = self
            .account(&user)
            .map_or(user.clone(), |account| account.name.clone());
        self.page = Page::Child(user);
        self.toasts
            .push(widget::toaster::Toast::new(fill(
                tr("More time given to {}."),
                &name,
            )))
            .map(cosmic::Action::App)
    }

    /// The title of a card saying the child's window could not give it
    pub(super) fn give_title(&self) -> &'static str {
        tr(match &self.mode {
            Mode::Ask(item) if item.kind != parental_requests::Kind::Time => "Ask a parent",
            _ => "Ask for more time",
        })
    }

    /// Cancel: the child's window closes, the parent's page goes back. Not
    /// while the time is being given: the parent's password takes that back
    pub(super) fn more_time_close(&mut self) -> Task<Message> {
        match &self.page {
            Page::MoreTime(user) if !self.busy => self.page = Page::Child(user.clone()),
            Page::MoreTime(_) => {}
            _ => sterenn_apps::quit(),
        }
        Task::none()
    }

    /// The buttons of a child's page header: the everyday action, more
    /// time, when a limit or bedtime applies, then the ⋯ menu
    /// (parental_remove.rs)
    pub(super) fn header_actions(&self, account: &Account) -> Option<Element<'_, Message>> {
        let rules = account.rules.as_ref()?;
        let more_time = (rules.limit_enabled || rules.bedtime_enabled).then(|| {
            widget::button::standard(tr("More time…")).on_press_maybe(
                (!self.saving && !self.busy).then(|| Message::OpenMoreTime(account.user.clone())),
            )
        });
        Some(
            widget::row::with_capacity(2)
                .spacing(theme::spacing().space_xxs)
                .align_y(Alignment::Center)
                .push_maybe(more_time)
                .push(self.more_menu(account))
                .into(),
        )
    }

    /// The parent's More time, in a dialog over the child's page: the same
    /// choices, confirmed with their own password
    pub(super) fn more_time_dialog(&self) -> Option<Element<'_, Message>> {
        let (Mode::Parent { .. }, Page::MoreTime(user)) = (&self.mode, &self.page) else {
            return None;
        };
        let name = self
            .account(user)
            .map_or(user.clone(), |account| account.name.clone());
        let (choices, status) = self.more_time_choices();
        let mut dialog = widget::dialog()
            .title(fill(tr("More time for {}"), &name))
            .control(choices)
            .primary_action(self.give_button())
            .secondary_action(
                widget::button::standard(tr("Cancel"))
                    .on_press_maybe((!self.busy).then_some(Message::Close)),
            );
        if let Some(status) = status {
            dialog = dialog.body(status);
        }
        Some(dialog.into())
    }

    /// Enter, when no button or field takes it: Give, the suggested button
    /// of the amounts (not under a question, nor on the code's steps), and
    /// Create on the rules of a new child account
    pub(super) fn enter(&mut self) -> Task<Message> {
        if self.page == Page::Add && self.add_rules && self.question().is_none() {
            return self.update(Message::Create);
        }
        let choosing = match &self.mode {
            Mode::MoreTime | Mode::Ask(_) => !self.code.step && self.code.password.is_none(),
            Mode::Parent { .. } => matches!(self.page, Page::MoreTime(_)),
        };
        if choosing && !self.busy && self.question().is_none() {
            return self.update(Message::Give);
        }
        Task::none()
    }

    /// Give, saying the amount chosen. A spinner while it is given
    fn give_button(&self) -> Element<'_, Message> {
        if self.busy {
            return style::button_at_work(self.give_label());
        }
        widget::button::suggested(self.give_label())
            .on_press(Message::Give)
            .into()
    }

    /// "Give 30 min", or "Remove the limit"
    pub(super) fn give_label(&self) -> String {
        if self.no_limit {
            tr("Remove the limit").to_owned()
        } else {
            fill(tr("Give {}"), &duration(u64::from(self.extra) * 60))
        }
    }

    /// No limit goes past bedtime, whatever was chosen before
    fn keeps_bedtime(&self) -> bool {
        self.keep_bedtime && !self.no_limit
    }

    /// The child's time read again once a choice changed, not in the
    /// dialog of a request, which keeps the time it opened with (a linked
    /// computer's child is not on this one)
    pub(super) fn read_child_again(&mut self) {
        if !self.answering_time() {
            self.child = ChildTime::read(&self.more_time_user());
        }
    }

    /// The amounts, bedtime, the time the session will close and how it is
    /// confirmed, and the time now, said apart (the window's caption, the
    /// dialog's body)
    pub(super) fn more_time_choices(&self) -> (Element<'_, Message>, Option<String>) {
        let space_s = theme::spacing().space_s;
        let on = !self.no_limit && !self.busy;
        // The amounts, and no limit for the day: one choice, each as wide
        // as its words (as wide as each other, "Kein Limit" would not fit
        // next to "15 Min.", the tests check the row fits the window)
        let mut labels: Vec<String> = EXTRA_CHOICES
            .map(|minutes| duration(u64::from(minutes) * 60))
            .to_vec();
        labels.push(tr("No limit").to_owned());
        let picked = if self.no_limit {
            EXTRA_CHOICES.len()
        } else {
            EXTRA_CHOICES
                .iter()
                .position(|minutes| *minutes == self.extra)
                .unwrap_or(1)
        };
        let choices =
            widget::container(style::choices_owned(labels, picked, !self.busy, |index| {
                match EXTRA_CHOICES.get(index) {
                    Some(minutes) => Message::Extra(*minutes),
                    None => Message::NoLimit,
                }
            }))
            .center_x(Length::Fill);
        // Only with bedtime hours: whether the more time goes past them
        let bedtime = self
            .child
            .as_ref()
            .and_then(|child| {
                let start = child.rules.bedtime_tonight(child.now.weekday)?;
                Some((child, start))
            })
            .map(|(child, start)| {
                let keep = self.keeps_bedtime();
                let holds_again = child
                    .no_limit_until()
                    .is_some_and(|(_, until)| until == start);
                let start = parental_rules::clock(start);
                // (never a closing time already past)
                let caption = if keep && child.in_bedtime() {
                    fill(
                        tr("The session stays closed until {}."),
                        &parental_rules::clock(child.rules.bedtime_end),
                    )
                } else if keep || (self.no_limit && holds_again) {
                    fill(tr("The session closes at {} all the same."), &start)
                } else {
                    fill(tr("Bedtime ({}) does not apply to this time."), &start)
                };
                style::switch_row(
                    settings::item_row(vec![
                        two_lines(tr("Keep to bedtime"), caption),
                        widget::toggler(keep)
                            .on_toggle_maybe(on.then_some(Message::KeepBedtime))
                            .into(),
                    ])
                    .spacing(space_s),
                    tr("Keep to bedtime"),
                    on.then_some(Message::KeepBedtime(!self.keep_bedtime)),
                )
            });
        // Kept with no limit chosen, faded: nothing moves
        let section = bedtime.map(|bedtime| settings::section().add(bedtime));

        // Now, and once given
        let (status, after) = self
            .child
            .as_ref()
            .map(|child| child.texts(self.no_limit, self.extra, self.keep_bedtime))
            .unwrap_or_default();
        let confirm = if matches!(self.mode, Mode::Parent { .. }) {
            tr("You confirm with your password.")
        } else if self.code.exists {
            tr("A parent confirms with the parental code or their password.")
        } else {
            tr("A parent confirms with their password.")
        };
        let column = widget::column::with_capacity(4)
            .spacing(space_s)
            .push(choices)
            .push_maybe(section)
            .push_maybe(after.map(|after| text::body(after).center().width(Length::Fill)))
            .push(style::dim_caption(confirm).center().width(Length::Fill));
        (column.into(), status)
    }

    /// The child's window: a parent gives more time with the parental code
    /// or their password
    pub(super) fn more_time(&self) -> Element<'_, Message> {
        let cosmic_theme::Spacing {
            space_xxs,
            space_s,
            space_m,
            ..
        } = theme::spacing();
        let user = self.more_time_user();
        let account = self.account(&user);
        let name = account.map_or(user.clone(), |account| account.name.clone());
        let picture = self.asker(account);
        if self.code.password.is_some() {
            return self.password_step(picture, &name);
        }
        if self.code.step {
            return self.code_step(picture, &name);
        }
        let (choices, status) = self.more_time_choices();
        let column = widget::column::with_capacity(4)
            .spacing(space_s)
            .padding([0, space_m])
            .align_x(Alignment::Center)
            .push(picture)
            .push(
                widget::column::with_capacity(2)
                    .spacing(space_xxs)
                    .push(
                        text::title3(self.once_read(fill(tr("More time for {}"), &name)))
                            .center()
                            .width(Length::Fill),
                    )
                    .push_maybe(
                        status
                            .map(|status| style::dim_caption(status).center().width(Length::Fill)),
                    ),
            )
            .push(choices)
            // No parent there: the request goes to them
            .push(self.ask_time_row());
        let buttons = widget::row::with_capacity(3)
            .spacing(space_s)
            .padding([space_s, space_m, space_m, space_m])
            .push(widget::space::horizontal().width(Length::Fill))
            .push(
                widget::button::standard(tr("Cancel"))
                    .on_press_maybe((!self.busy).then_some(Message::Close)),
            )
            .push(self.give_button());
        // In the middle of the window. On a small screen or a large scale
        // the rows scroll, the buttons stay in sight below them
        style::centered_above_buttons(column, buttons, 460.0)
    }
}

/// A child's rules and time used, read in its session for the "more time"
/// window
#[derive(Clone, Debug)]
pub(super) struct ChildTime {
    rules: Rules,
    used: u64,
    extra: Vec<parental_rules::Grant>,
    now: Now,
}

impl ChildTime {
    /// A linked computer's child, as its list says
    pub(super) fn of(child: &sterenn_apps::parental_links::Child) -> ChildTime {
        ChildTime {
            rules: child.rules.clone(),
            used: child.used,
            extra: child.extra.clone(),
            now: child.now.clone(),
        }
    }

    pub(super) fn read(user: &str) -> Option<ChildTime> {
        let rules = Rules::load(user)?;
        let now = Now::read()?;
        let used = parental_rules::used_now(user, &now);
        Some(ChildTime {
            rules,
            used,
            extra: parental_rules::load_extra(user),
            now,
        })
    }

    /// It is the child's bedtime now
    pub(super) fn in_bedtime(&self) -> bool {
        self.rules.is_bedtime(self.now.weekday, self.now.minute)
    }

    /// Until when no limit lasts, None without bedtime tonight: whether that
    /// is tomorrow, and the minute. It goes past one night (night_of). When
    /// that one ends this morning, bedtime holds again tonight
    fn no_limit_until(&self) -> Option<(bool, u32)> {
        let end = self.rules.bedtime_end;
        let tonight = self.rules.bedtime_tonight(self.now.weekday)?;
        let given = parental_rules::Grant::new(self.now.unix, 0, true);
        let (_, until) = parental_rules::night_of(&self.rules, &self.now, &given)?;
        Some(if until < self.now.midnight() + 24 * 3600 {
            // (a start before the end, 00:30, is after midnight)
            (tonight < end, tonight)
        } else {
            (true, end)
        })
    }

    fn verdict(&self, extra: &[parental_rules::Grant]) -> parental_rules::Verdict {
        parental_rules::verdict(&self.rules, self.used, extra, &self.now)
    }

    /// When the session closes (or only the apps for school stay open), in
    /// minutes after midnight (None: not today)
    pub(super) fn end(&self, extra: &[parental_rules::Grant]) -> Option<(u64, u32)> {
        let remaining = self
            .verdict(extra)
            .remaining
            .filter(|remaining| *remaining > 0)?;
        Some((remaining, self.now.minute_in(remaining)))
    }

    /// What the window says now, and once the time is given
    pub(super) fn texts(
        &self,
        no_limit: bool,
        minutes: u32,
        keep_bedtime: bool,
    ) -> (Option<String>, Option<String>) {
        let before = self.end(&self.extra);
        let now = self.verdict(&self.extra);
        // Past the limit with only a warning: by how much
        let over = |verdict: &parental_rules::Verdict| {
            verdict.over.then(|| {
                let allowed = verdict.allowed_today.unwrap_or(self.used);
                fill(
                    tr("Screen time is over by {}."),
                    &duration(self.used.saturating_sub(allowed)),
                )
            })
        };
        let status = if now.school {
            Some(tr("Only the apps for school are open.").to_owned())
        } else if now.over {
            over(&now)
        } else if let Some(block) = &now.blocked {
            // From the parent's account, once the session has closed
            Some(
                tr(match block {
                    parental_rules::Block::Limit => "Screen time is over for today.",
                    parental_rules::Block::Bedtime => "It is bedtime.",
                })
                .to_owned(),
            )
        } else {
            before.map(|(remaining, _)| {
                let text = if now.school_next || now.warn_next {
                    tr("Screen time ends in {}.")
                } else {
                    tr("The session closes in {}.")
                };
                fill(text, &duration(remaining))
            })
        };
        let after = if no_limit {
            match self.no_limit_until() {
                Some((false, at)) => fill(
                    tr("The session will close at {}."),
                    &parental_rules::clock(at),
                ),
                Some((true, at)) => fill(
                    tr("No limit until tomorrow at {}."),
                    &parental_rules::clock(at),
                ),
                None => tr("No limit for the rest of the day.").to_owned(),
            }
        } else {
            let mut extra = self.extra.clone();
            extra.push(parental_rules::Grant::new(
                self.now.unix,
                minutes,
                !keep_bedtime,
            ));
            let then = self.verdict(&extra);
            if let Some(still) = over(&then) {
                return (status, Some(still));
            }
            match (self.end(&extra), before) {
                (Some((_, new)), _) if then.school_next || then.warn_next => fill(
                    tr("Screen time will end at {}."),
                    &parental_rules::clock(new),
                ),
                (Some((_, new)), Some((_, old))) if new != old => {
                    tr("The session will close at {new} instead of {old}.")
                        .replace("{new}", &parental_rules::clock(new))
                        .replace("{old}", &parental_rules::clock(old))
                }
                (Some((_, new)), _) => fill(
                    tr("The session will close at {}."),
                    &parental_rules::clock(new),
                ),
                (None, _) => return (status, None),
            }
        };
        (status, Some(after))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 1 h a day, 50 min used, at 17:00 on a Tuesday
    fn child(rules: Rules) -> ChildTime {
        ChildTime {
            rules,
            used: 50 * 60,
            extra: Vec::new(),
            now: Now {
                date: "2026-12-01".into(),
                minute: 17 * 60,
                weekday: 2,
                unix: 1_764_547_200 + 17 * 3600,
            },
        }
    }

    fn rules() -> Rules {
        let mut rules = Rules::none();
        rules.limit_enabled = true;
        rules.limits = [60; 7];
        rules
    }

    #[test]
    fn more_time_moves_the_end_of_the_session() {
        let child = child(rules());
        assert_eq!(child.end(&child.extra), Some((600, 17 * 60 + 10)));
        let (now, after) = child.texts(false, 15, true);
        assert_eq!(now.as_deref(), Some("The session closes in 10 min."));
        assert_eq!(
            after.as_deref(),
            Some("The session will close at 17:25 instead of 17:10.")
        );
    }

    #[test]
    fn no_limit_today_lasts_until_the_next_morning_with_a_bedtime() {
        let mut with_bedtime = rules();
        with_bedtime.bedtime_enabled = true;
        with_bedtime.bedtime_start = 21 * 60;
        with_bedtime.bedtime_start_weekend = 21 * 60;
        with_bedtime.bedtime_end = 7 * 60;
        let (_, after) = child(with_bedtime).texts(true, 0, true);
        assert_eq!(after.as_deref(), Some("No limit until tomorrow at 07:00."));
        let (_, after) = child(rules()).texts(true, 0, true);
        assert_eq!(after.as_deref(), Some("No limit for the rest of the day."));
    }

    /// What is said is what the verdict will be, whatever nights have
    /// bedtime hours and whenever it is given
    #[test]
    fn no_limit_goes_past_one_night_only() {
        const DAY: u32 = 24 * 60;
        let end = 7 * 60;
        // (a start at the end: no bedtime that night)
        let starts = [end, 21 * 60, 23 * 60 + 30, 30];
        let minutes = [0, 10, 40, 6 * 60 + 30, end, 17 * 60, 21 * 60 + 10, DAY - 1];
        let mut said = std::collections::BTreeSet::new();
        for (week, weekend) in starts.iter().flat_map(|a| starts.map(|b| (*a, b))) {
            for (weekday, minute) in (1..=7).flat_map(|day| minutes.map(|minute| (day, minute))) {
                let mut child = child(rules());
                child.rules.bedtime_enabled = true;
                child.rules.bedtime_start = week;
                child.rules.bedtime_start_weekend = weekend;
                child.rules.bedtime_end = end;
                child.now.unix += (i64::from(minute) - i64::from(child.now.minute)) * 60;
                (child.now.minute, child.now.weekday) = (minute, weekday);
                let what = format!("{week}, {weekend}, day {weekday} at {minute}");
                // Minutes from now to bedtime
                let grant = parental_rules::Grant::new(child.now.unix, 0, true);
                let verdict = child.verdict(&[grant]);
                assert_eq!(verdict.blocked, None, "{what}");
                let left = verdict.remaining.map_or(u32::MAX, |left| left as u32 / 60);
                let after = child.texts(true, 0, true).1.expect("a text");
                let at = |minute| parental_rules::clock(minute);
                let true_now = if left < DAY - minute {
                    after == format!("The session will close at {}.", at(minute + left))
                } else if left < DAY - minute + end {
                    after == format!("No limit until tomorrow at {}.", at(minute + left - DAY))
                } else if child.rules.bedtime_tonight(weekday).is_some() {
                    after == format!("No limit until tomorrow at {}.", at(end))
                } else {
                    after == "No limit for the rest of the day."
                };
                assert!(true_now, "{what}: {after} ({left} min)");
                said.insert(after);
            }
        }
        assert_eq!(said.len(), 5, "{said:?}");
    }

    #[test]
    fn with_the_apps_for_school_the_screen_time_ends_not_the_session() {
        let mut school = rules();
        school.school_enabled = true;
        let mut child = child(school);
        let (now, after) = child.texts(false, 15, true);
        assert_eq!(now.as_deref(), Some("Screen time ends in 10 min."));
        assert_eq!(after.as_deref(), Some("Screen time will end at 17:25."));
        // The time is up: the apps for school, until more time is given
        child.used = 61 * 60;
        let (now, after) = child.texts(false, 15, true);
        assert_eq!(now.as_deref(), Some("Only the apps for school are open."));
        assert_eq!(after.as_deref(), Some("Screen time will end at 17:14."));
    }

    #[test]
    fn with_only_a_warning_the_screen_time_ends_not_the_session() {
        let mut warn = rules();
        warn.warn_only = true;
        let mut child = child(warn);
        let (now, after) = child.texts(false, 15, true);
        assert_eq!(now.as_deref(), Some("Screen time ends in 10 min."));
        assert_eq!(after.as_deref(), Some("Screen time will end at 17:25."));
        // 25 min over: 15 more minutes are not enough, 30 are
        child.used = 85 * 60;
        let (now, after) = child.texts(false, 15, true);
        assert_eq!(now.as_deref(), Some("Screen time is over by 25 min."));
        assert_eq!(after.as_deref(), Some("Screen time is over by 10 min."));
        let (_, after) = child.texts(false, 30, true);
        assert_eq!(after.as_deref(), Some("Screen time will end at 17:05."));
    }
}
