// Parental controls: "Who uses this computer?", the window that the tour's
// last page opens for a parent (sterenn-parental-controls --family). The
// adults and the children are in one list, with a button that adds each
// (an adult's account is made in COSMIC Settings), then how each person
// picks their account. A child's "Change…" opens its page, whose Back
// comes back here.

use super::*;

impl App {
    pub(super) fn family(&self) -> Element<'_, Message> {
        let cosmic_theme::Spacing {
            space_xxs,
            space_xs,
            space_s,
            space_m,
            space_l,
            ..
        } = theme::spacing();
        let centered =
            |line: &'static str| style::dim_caption(tr(line)).center().width(Length::Fill);
        let mut content = widget::column::with_capacity(5)
            .spacing(space_m)
            .push(widget::space::vertical().height(space_xs))
            .push(
                widget::column::with_capacity(2)
                    .spacing(space_xs)
                    .push(
                        text::title3(tr("Who uses this computer?"))
                            .center()
                            .width(Length::Fill),
                    )
                    .push(
                        text::body(tr(
                            "One account per person, with their own files and settings.",
                        ))
                        .center()
                        .width(Length::Fill),
                    ),
            );
        // Until the accounts are read: the title only, so that the rows
        // come together
        if self.accounts_read {
            let me = session_user();
            // The adults (the administrators first, then the standard
            // accounts without rules), then the children
            let mut adults: Vec<&Account> = self
                .accounts
                .iter()
                .filter(|a| a.admin || a.rules.is_none())
                .collect();
            adults.sort_by_key(|a| !a.admin);
            let mut section = settings::section();
            for account in adults {
                let caption = if account.user == me && account.admin {
                    tr("Administrator · this is you")
                } else if account.user == me {
                    tr("Standard account · this is you")
                } else if account.admin {
                    tr("Administrator · no limits")
                } else {
                    tr("Standard account · no limits")
                };
                section = section.add(
                    settings::item_row(vec![
                        avatar(account, 40),
                        person(account.name.clone(), "Adult", false, caption.to_owned()),
                    ])
                    .spacing(space_s),
                );
            }
            for account in self.accounts.iter().filter(|a| !a.admin) {
                let Some(rules) = &account.rules else {
                    continue;
                };
                section = section.add(
                    settings::item_row(vec![
                        avatar(account, 40),
                        person(account.name.clone(), "Child", true, rules_summary(rules)),
                        widget::button::standard(tr("Change…"))
                            .on_press(Message::Open(account.user.clone()))
                            .into(),
                    ])
                    .spacing(space_s),
                );
            }
            let buttons = widget::row::with_capacity(2)
                .spacing(space_s)
                .push(widget::button::standard(tr("Add an adult")).on_press(Message::AddAdult))
                .push(widget::button::suggested(tr("Add a child…")).on_press(Message::ShowAdd))
                .apply(widget::container)
                .center_x(Length::Fill);
            // How each person gets to their account, and the keys that
            // switch person (fast user switching)
            let keys = ["Super", tr("Ctrl"), tr("Escape")]
                .into_iter()
                .enumerate()
                .fold(
                    widget::row::with_capacity(6)
                        .spacing(3)
                        .align_y(Alignment::Center),
                    |row, (i, key)| {
                        let row = if i > 0 {
                            row.push(style::between_keys("+"))
                        } else {
                            row
                        };
                        row.push(style::keycap(key))
                    },
                );
            let switch = widget::row::with_capacity(2)
                .spacing(space_xxs)
                .align_y(Alignment::Center)
                .push(style::dim_caption(tr(
                    "Switch person without closing your session:",
                )))
                .push(keys)
                .apply(widget::container)
                .center_x(Length::Fill);
            content = content.push(section).push(buttons).push(
                widget::column::with_capacity(2)
                    .spacing(space_xxs)
                    .push(centered(
                        "Everyone picks their account on the login screen.",
                    ))
                    .push(switch),
            );
        }
        let page = content
            .push(widget::space::vertical().height(space_s))
            .max_width(640.0)
            .width(640.0)
            .apply(widget::container)
            .center_x(Length::Fill)
            .apply(widget::scrollable)
            .id(widget::Id::new(sterenn_apps::page_keys::PAGE))
            .height(Length::Fill);
        // As in a dialog: Close at the bottom, under the list's right edge
        let close = widget::row::with_capacity(2)
            .push(widget::space::horizontal().width(Length::Fill))
            .push(widget::button::standard(tr("Close")).on_press(Message::Close))
            .apply(widget::container)
            .max_width(640.0)
            .apply(widget::container)
            .center_x(Length::Fill)
            .padding([space_s, 0, space_l, 0]);
        widget::column::with_capacity(2)
            .push(page)
            .push(close)
            .into()
    }
}

/// A person's row: the name with a badge (Adult, Child: accent), and a
/// caption
fn person<'a>(
    name: String,
    badge: &'static str,
    accent: bool,
    caption: String,
) -> Element<'a, Message> {
    widget::column::with_capacity(2)
        .spacing(2)
        .push(
            widget::row::with_capacity(2)
                .spacing(theme::spacing().space_xs)
                .align_y(Alignment::Center)
                .push(style::row_title(name))
                .push(pill(badge, accent)),
        )
        .push(style::dim_caption(caption).wrapping(Wrapping::Word))
        .width(Length::Fill)
        .into()
}

/// What a child's rules are, on one line: "2 h a day · no computer from
/// 20:30 to 07:00" (the school nights' bedtime, or Friday and Saturday's
/// when the others have none)
pub(super) fn rules_summary(rules: &Rules) -> String {
    let minutes = |minutes: u32| duration(u64::from(minutes) * 60);
    let mut parts = Vec::new();
    if rules.limit_enabled {
        let limits = rules.limits;
        let (weekdays, weekend) = (limits[0], limits[5]);
        let least = limits.iter().min().copied().unwrap_or(weekdays);
        let most = limits.iter().max().copied().unwrap_or(weekdays);
        parts.push(if least == most {
            fill(tr("{} a day"), &minutes(weekdays))
        } else if limits[..5].iter().all(|m| *m == weekdays) && limits[6] == weekend {
            fill(
                &fill(tr("{} a day, {} at the weekend"), &minutes(weekdays)),
                &minutes(weekend),
            )
        } else {
            fill(
                &fill(tr("Between {} and {} a day"), &minutes(least)),
                &minutes(most),
            )
        });
    }
    if let Some(start) = rules
        .bedtime_tonight(1)
        .or_else(|| rules.bedtime_tonight(5))
    {
        parts.push(
            tr("no computer from {start} to {end}")
                .replace("{start}", &parental_rules::clock(start))
                .replace("{end}", &parental_rules::clock(rules.bedtime_end)),
        );
    }
    if parts.is_empty() {
        return tr("No time limits").to_owned();
    }
    // "No computer…" when it comes first
    let summary = parts.join(" · ");
    let mut chars = summary.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary() {
        let mut rules = Rules::none();
        assert_eq!(rules_summary(&rules), "No time limits");
        rules.limit_enabled = true;
        rules.limits = [120; 7];
        assert_eq!(rules_summary(&rules), "2 h a day");
        rules.limits = [120, 120, 120, 120, 120, 180, 180];
        assert_eq!(rules_summary(&rules), "2 h a day, 3 h at the weekend");
        rules.limits = [90, 120, 90, 120, 90, 180, 240];
        assert_eq!(rules_summary(&rules), "Between 1 h 30 min and 4 h a day");
        rules.limits = [120; 7];
        rules.bedtime_enabled = true;
        rules.bedtime_start = 20 * 60 + 30;
        rules.bedtime_start_weekend = 22 * 60;
        rules.bedtime_end = 7 * 60;
        assert_eq!(
            rules_summary(&rules),
            "2 h a day · no computer from 20:30 to 07:00"
        );
        // No bedtime on school nights: Friday and Saturday's
        rules.limit_enabled = false;
        rules.bedtime_start = rules.bedtime_end;
        assert_eq!(rules_summary(&rules), "No computer from 22:00 to 07:00");
    }
}
