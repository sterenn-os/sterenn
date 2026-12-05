// Parental controls: the "more time" window, opened in a child's session by
// the warning before it closes (parental_agent.rs). A parent gives some more
// time, or no limit for the day, with their password or the parental code
// (parental_code_view.rs); the window shows when the session will close.
// The same page opens from a child's page in the parent's own account
// ("More time…"), even once the child's session has closed: there, the
// parent confirms with their own password.

use super::*;

impl App {
    /// What sterenn-parental-extend (or -extend-code) gets: the child, then
    /// the amount, or no limit today
    pub(super) fn extend_args(&self) -> Vec<String> {
        let mut args = vec![self.more_time_user()];
        if self.no_limit {
            args.push("day".to_owned());
        } else {
            args.push(self.extra.to_string());
            args.push(if self.keep_bedtime { "bedtime" } else { "late" }.to_owned());
        }
        args
    }

    /// Gives the time chosen, with a parent's password
    pub(super) fn give_with_password(&mut self) -> Task<Message> {
        self.busy = true;
        self.card = None;
        let mut args = vec![EXTEND.to_owned()];
        args.extend(self.extend_args());
        Task::perform(failure::run("pkexec", args, None), |result| {
            cosmic::Action::App(Message::Given(result))
        })
    }

    /// The child the time is for: the session's own account, or the one
    /// whose page the parent opened it from
    pub(super) fn more_time_user(&self) -> String {
        match &self.page {
            Page::MoreTime(user) => user.clone(),
            _ => user_name(),
        }
    }

    /// "More time…" on a child's page: the page, from the usual amount
    pub(super) fn open_more_time(&mut self, user: String) {
        self.extra = 30;
        self.extra_typed = None;
        self.extra_wrong = None;
        self.no_limit = false;
        self.keep_bedtime = true;
        self.child = ChildTime::read(&user);
        self.page = Page::MoreTime(user);
    }

    /// Given: the child's window closes; the parent's page goes back to
    /// the child's, and says so
    pub(super) fn more_time_given(&mut self) -> Task<Message> {
        let Page::MoreTime(user) = &self.page else {
            sterenn_apps::quit();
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

    /// Cancel: the child's window closes, the parent's page goes back
    pub(super) fn more_time_close(&mut self) -> Task<Message> {
        match &self.page {
            Page::MoreTime(user) => {
                self.page = Page::Child(user.clone());
                Task::none()
            }
            _ => sterenn_apps::quit(),
        }
    }

    /// The buttons of a child's page header: more time, when a limit or
    /// bedtime applies, and "No longer a child…"
    pub(super) fn header_actions(&self, account: &Account) -> Option<Element<'_, Message>> {
        let remove = self.remove_button(account)?;
        let rules = account.rules.as_ref()?;
        let more_time = (rules.limit_enabled || rules.bedtime_enabled).then(|| {
            widget::button::standard(tr("More time…")).on_press_maybe(
                (!self.saving && !self.busy).then(|| Message::OpenMoreTime(account.user.clone())),
            )
        });
        Some(
            widget::row::with_capacity(2)
                .spacing(theme::spacing().space_xs)
                .push_maybe(more_time)
                .push(remove)
                .into(),
        )
    }

    /// The more time typed, taken; false: it was wrong (said under its
    /// field)
    pub(super) fn commit_extra(&mut self) -> bool {
        let Some(typed) = self.extra_typed.take() else {
            return true;
        };
        let wrong = match Field::Limit(Days::ALL).parse(&typed) {
            Some(minutes) if minutes > EXTRA_MAX => {
                self.extra = EXTRA_MAX;
                Some(tr("At most 4 h. For more, turn on No limit today."))
            }
            Some(minutes) => {
                self.extra = minutes.max(EXTRA_MIN);
                None
            }
            None => Some(tr("Type a duration, for example 45 or 1:20.")),
        };
        self.extra_wrong = wrong.map(str::to_owned);
        wrong.is_none()
    }

    /// The child's window: a parent gives more time with their password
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
        let picture: Element<'_, Message> = match account {
            Some(account) => avatar(account, 64),
            None => widget::icon::from_name(ICON).size(64).into(),
        };
        if self.code.password.is_some() {
            return self.password_step(picture, &name);
        }
        if self.code.step {
            return self.code_step(picture, &name);
        }
        let on = !self.no_limit && !self.busy;
        // The amount: - and +, a field to type it in, then ready-made ones
        let shown = self
            .extra_typed
            .clone()
            .unwrap_or_else(|| duration(u64::from(self.extra) * 60));
        let step = |icon: &'static str, up: bool| {
            let name = if up { tr("More time") } else { tr("Less time") };
            widget::button::icon(widget::icon::from_name(icon))
                .name(name)
                .tooltip(name)
                .on_press_maybe(on.then_some(Message::ExtraStep(up)))
        };
        let mut field = widget::text_input("", shown)
            .select_on_focus(true)
            .width(Length::Fixed(96.0));
        if on {
            field = field
                .on_input(Message::ExtraEdit)
                .on_submit(|_| Message::ExtraCommit)
                .on_unfocus(Message::ExtraCommit);
        }
        let amount = settings::item_row(vec![
            style::row_title(tr("Extra time"))
                .width(Length::Fill)
                .into(),
            stepper(
                step("list-remove-symbolic", false),
                field,
                step("list-add-symbolic", true),
            ),
        ])
        .align_y(Alignment::Center);
        let choices = EXTRA_CHOICES
            .into_iter()
            .fold(
                widget::row::with_capacity(EXTRA_CHOICES.len()).spacing(space_xxs),
                |row, minutes| {
                    let label = duration(u64::from(minutes) * 60);
                    let picked = self.extra_typed.is_none() && self.extra == minutes;
                    // Same width each, the text centered, as high as the
                    // buttons (32 pixels)
                    let class = if picked {
                        theme::Button::Suggested
                    } else {
                        theme::Button::Standard
                    };
                    row.push(
                        widget::button::custom(
                            text::body(label.clone()).center().width(Length::Fill),
                        )
                        .padding([5.5, 8.0])
                        .width(Length::Fill)
                        .class(class)
                        .name(label)
                        .on_press_maybe(on.then_some(Message::Extra(minutes))),
                    )
                },
            )
            .width(Length::Fill);
        let no_limit = style::switch_row(
            settings::item_row(vec![
                two_lines(
                    tr("No limit today"),
                    tr("Bedtime included, until tomorrow morning").to_owned(),
                ),
                widget::toggler(self.no_limit)
                    .on_toggle_maybe((!self.busy).then_some(Message::NoLimit))
                    .into(),
            ])
            .spacing(space_s),
            tr("No limit today"),
            (!self.busy).then_some(Message::NoLimit(!self.no_limit)),
        );
        // Only with bedtime hours: whether the more time goes past them
        let bedtime = self
            .child
            .as_ref()
            .and_then(|child| child.rules.bedtime_tonight(child.now.weekday))
            .map(|start| {
                let start = parental_rules::clock(start);
                let caption = if self.keep_bedtime {
                    fill(tr("The session closes at {} all the same."), &start)
                } else {
                    fill(tr("Bedtime ({}) does not apply to this time."), &start)
                };
                style::switch_row(
                    settings::item_row(vec![
                        two_lines(tr("Keep to bedtime"), caption),
                        widget::toggler(self.keep_bedtime)
                            .on_toggle_maybe(on.then_some(Message::KeepBedtime))
                            .into(),
                    ])
                    .spacing(space_s),
                    tr("Keep to bedtime"),
                    on.then_some(Message::KeepBedtime(!self.keep_bedtime)),
                )
            });
        let section = settings::section()
            .add(style::with_field_error(amount, self.extra_wrong.as_deref()))
            .add(choices)
            .add_maybe(bedtime)
            .add(no_limit);

        // Now, and once given
        let (status, after) = self
            .child
            .as_ref()
            .map(|child| child.texts(self.no_limit, self.extra, self.keep_bedtime))
            .unwrap_or_default();

        let give: Element<'_, Message> = if self.busy {
            widget::progress_bar::indeterminate_circular().into()
        } else {
            let label = if self.no_limit {
                tr("Remove the limit").to_owned()
            } else {
                fill(tr("Give {}"), &duration(u64::from(self.extra) * 60))
            };
            widget::button::suggested(label)
                .on_press(Message::Give)
                .into()
        };
        let centered = |line: String| style::dim_caption(line).center().width(Length::Fill);
        let mut column = widget::column::with_capacity(8)
            .spacing(space_s)
            .padding([0, space_m])
            .align_x(Alignment::Center)
            .push(picture)
            .push(
                widget::column::with_capacity(2)
                    .spacing(space_xxs)
                    .push(
                        text::title3(fill(tr("More time for {}"), &name))
                            .center()
                            .width(Length::Fill),
                    )
                    .push_maybe(status.map(centered)),
            )
            .push(section);
        if let Some(after) = after {
            column = column.push(text::body(after).center().width(Length::Fill));
        }
        let column = column.push(centered(
            if matches!(self.page, Page::MoreTime(_)) {
                tr("You confirm with your password.")
            } else if self.code.exists {
                tr("A parent confirms with the parental code or their password.")
            } else {
                tr("A parent confirms with their password.")
            }
            .to_owned(),
        ));
        let buttons = widget::row::with_capacity(3)
            .spacing(space_s)
            .padding([space_s, space_m, space_m, space_m])
            .push(widget::space::horizontal().width(Length::Fill))
            .push(widget::button::standard(tr("Cancel")).on_press(Message::Close))
            .push(give);
        // On a small screen or a large scale the rows scroll, the buttons
        // stay in sight below them
        fn fit<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
            widget::container(content)
                .max_width(420.0)
                .apply(widget::container)
                .center_x(Length::Fill)
                .into()
        }
        widget::column::with_capacity(2)
            .push(widget::scrollable(fit(column)).height(Length::Fill))
            .push(fit(buttons))
            .into()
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
                    parental_rules::Block::Limit => "Screen time is used up for today.",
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
            if self.rules.bedtime_tonight(self.now.weekday).is_some() {
                fill(
                    tr("No limit until tomorrow at {}."),
                    &parental_rules::clock(self.rules.bedtime_end),
                )
            } else {
                tr("No limit for the rest of the day.").to_owned()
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
