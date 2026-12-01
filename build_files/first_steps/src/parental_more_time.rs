// Parental controls: the "more time" window, opened in a child's session by
// the warning before it closes (parental_agent.rs). A parent gives some more
// time, or no limit for the day, with their password; the window shows when
// the session will close.

use super::*;

impl App {
    /// The more time typed, taken; Some: it was wrong (a toast says why)
    pub(super) fn commit_extra(&mut self) -> Option<Task<Message>> {
        let typed = self.extra_typed.take()?;
        match Field::Weekdays.parse(&typed) {
            Some(minutes) if minutes > EXTRA_MAX => {
                self.extra = EXTRA_MAX;
                Some(self.toast("At most 4 h. For more, turn on No limit today."))
            }
            Some(minutes) => {
                self.extra = minutes.max(EXTRA_MIN);
                None
            }
            None => Some(self.toast("Type a duration, for example 45 or 1:20.")),
        }
    }

    /// The child's window: a parent gives more time with their password
    pub(super) fn more_time(&self) -> Element<'_, Message> {
        let cosmic_theme::Spacing {
            space_xxs,
            space_s,
            space_m,
            ..
        } = theme::spacing();
        let user = user_name();
        let account = self.account(&user);
        let name = account.map_or(user.clone(), |account| account.name.clone());
        let picture: Element<'_, Message> = match account {
            Some(account) => avatar(account, 64),
            None => widget::icon::from_name(ICON).size(64).into(),
        };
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
                    // Same width each, the text centered
                    let class = if picked {
                        theme::Button::Suggested
                    } else {
                        theme::Button::Standard
                    };
                    row.push(
                        widget::button::custom(
                            text::body(label.clone()).center().width(Length::Fill),
                        )
                        .padding([5, 8])
                        .width(Length::Fill)
                        .class(class)
                        .name(label)
                        .on_press_maybe(on.then_some(Message::Extra(minutes))),
                    )
                },
            )
            .width(Length::Fill);
        let no_limit = settings::item_row(vec![
            two_lines(
                tr("No limit today"),
                tr("Bedtime included, until tomorrow morning").to_owned(),
            ),
            widget::toggler(self.no_limit)
                .on_toggle_maybe((!self.busy).then_some(Message::NoLimit))
                .into(),
        ])
        .spacing(space_s);
        // Only with bedtime hours: whether the more time goes past them
        let bedtime = self
            .child
            .as_ref()
            .map(|child| &child.rules)
            .filter(|rules| rules.bedtime_enabled && rules.bedtime_start != rules.bedtime_end)
            .map(|rules| {
                let start = parental_rules::clock(rules.bedtime_start);
                let caption = if self.keep_bedtime {
                    fill(tr("The session closes at {} all the same."), &start)
                } else {
                    fill(tr("Bedtime ({}) does not apply to this time."), &start)
                };
                settings::item_row(vec![
                    two_lines(tr("Keep to bedtime"), caption),
                    widget::toggler(self.keep_bedtime)
                        .on_toggle_maybe(on.then_some(Message::KeepBedtime))
                        .into(),
                ])
                .spacing(space_s)
            });
        let section = settings::section()
            .add(amount)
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
            .padding([0, space_m, space_m, space_m])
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
        column
            .push(centered(
                tr("A parent confirms with their password.").to_owned(),
            ))
            .push(
                widget::row::with_capacity(3)
                    .spacing(space_s)
                    .push(widget::space::horizontal().width(Length::Fill))
                    .push(widget::button::standard(tr("Cancel")).on_press(Message::Close))
                    .push(give),
            )
            .max_width(420.0)
            .apply(widget::container)
            .center_x(Length::Fill)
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
    pub(super) fn read() -> Option<ChildTime> {
        let user = user_name();
        let rules = Rules::load(&user)?;
        let now = Now::read()?;
        let used = Usage::load(&user).used_today(&now);
        Some(ChildTime {
            rules,
            used,
            extra: parental_rules::load_extra(&user),
            now,
        })
    }

    /// When the session closes, in minutes after midnight (None: not today)
    pub(super) fn end(&self, extra: &[parental_rules::Grant]) -> Option<(u64, u32)> {
        let remaining = parental_rules::verdict(&self.rules, self.used, extra, &self.now)
            .remaining
            .filter(|remaining| *remaining > 0)?;
        let end = (self.now.minute + remaining.div_ceil(60) as u32) % (24 * 60);
        Some((remaining, end))
    }

    /// What the window says now, and once the time is given
    pub(super) fn texts(
        &self,
        no_limit: bool,
        minutes: u32,
        keep_bedtime: bool,
    ) -> (Option<String>, Option<String>) {
        let before = self.end(&self.extra);
        let status = before
            .map(|(remaining, _)| fill(tr("The session closes in {}."), &duration(remaining)));
        let after = if no_limit {
            if self.rules.bedtime_enabled && self.rules.bedtime_start != self.rules.bedtime_end {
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
            match (self.end(&extra), before) {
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
