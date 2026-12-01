// Parental controls: the "Week" tab of a child's page, the screen time of
// the last seven days as bars, then the applications most used in front.

use super::*;

/// The five applications in front the longest (a minute at least), and
/// the rest of the screen time: whole minutes, as shown, so that the times
/// shown add up to the screen time shown
pub(super) fn time_by_app(
    total: u64,
    apps: std::collections::BTreeMap<&str, u64>,
) -> (Vec<(&str, u64)>, u64) {
    let mut apps: Vec<(&str, u64)> = apps.into_iter().filter(|(_, s)| *s >= 60).collect();
    apps.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    apps.truncate(5);
    let shown: u64 = apps.iter().map(|(_, secs)| secs / 60).sum();
    let rest = (total / 60).saturating_sub(shown) * 60;
    (apps, rest)
}

/// A rounded bar in the accent color (or a faint one)
fn bar<'a>(width: Length, height: f32, accent: bool) -> Element<'a, Message> {
    widget::container(widget::space::horizontal().width(Length::Fixed(0.0)))
        .width(width)
        .height(Length::Fixed(height))
        .class(theme::Container::custom(move |theme| {
            let cosmic = theme.cosmic();
            let color = if accent {
                cosmic.accent_color()
            } else {
                let mut color = cosmic.on_bg_color();
                color.alpha = 0.15;
                color
            };
            cosmic::iced::widget::container::Style {
                background: Some(cosmic::iced::Color::from(color).into()),
                border: cosmic::iced::Border {
                    radius: 4.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        }))
        .into()
}

impl App {
    /// The screen time of the last seven days, as bars (always seven: a
    /// day without use has a flat bar), then the most used applications
    pub(super) fn week<'a>(&'a self, account: &Account, rules: &Rules) -> Element<'a, Message> {
        const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
        const HEIGHT: f32 = 60.0;
        /// Room above a bar for its value
        const VALUE: f32 = 16.0;
        let space_s = theme::spacing().space_s;
        let Some(now) = Now::read() else {
            return widget::column::with_capacity(0).into();
        };
        let Some(today) = parental_rules::day_number(&now.date) else {
            return widget::column::with_capacity(0).into();
        };
        let mut known = account.usage.history.clone();
        if account.usage.today.date == now.date {
            known.push(account.usage.today.clone());
        }
        // The seven days that end today, oldest first
        let days: Vec<(u32, Option<&parental_rules::Day>)> = (0..7)
            .rev()
            .map(|back: i64| {
                let weekday = ((i64::from(now.weekday) - 1 - back).rem_euclid(7) + 1) as u32;
                let day = known
                    .iter()
                    .find(|d| parental_rules::day_number(&d.date) == Some(today - back));
                (weekday, day)
            })
            .collect();
        let seconds = |day: &Option<&parental_rules::Day>| day.map_or(0, |d| d.seconds);
        let most = days.iter().map(|(_, d)| seconds(d)).max().unwrap_or(0);
        // The limit line, when every day has the same one and a day came
        // near it (otherwise the bars would be tiny under it)
        let limit = rules
            .daily_limit(1)
            .filter(|_| rules.daily_limit(1) == rules.daily_limit(7))
            .map(|m| u64::from(m) * 60)
            .filter(|limit| most * 4 >= limit * 3);
        let highest = most.max(limit.unwrap_or(0)).max(60);
        let height_of = |secs: u64| secs as f32 / highest as f32 * HEIGHT;
        let mut bars = widget::row::with_capacity(7)
            .spacing(space_s)
            .align_y(Alignment::End)
            .height(Length::Fixed(HEIGHT + VALUE));
        let mut labels = widget::row::with_capacity(7).spacing(space_s);
        for (i, (weekday, day)) in days.iter().enumerate() {
            let used = seconds(day);
            let is_today = i == days.len() - 1;
            bars = bars.push(
                widget::column::with_capacity(2)
                    .spacing(2)
                    .align_x(Alignment::Center)
                    .width(Length::Fill)
                    .push_maybe((used >= 60).then(|| text::caption_heading(duration(used))))
                    .push(bar(Length::Fixed(26.0), height_of(used).max(3.0), used > 0)),
            );
            let label = if is_today {
                tr("Today").to_owned()
            } else {
                DAYS.get(weekday.saturating_sub(1) as usize)
                    .map_or(String::new(), |d| tr(d).to_owned())
            };
            labels = labels.push(
                widget::container(if is_today {
                    text::caption_heading(label)
                } else {
                    text::caption(label)
                })
                .center_x(Length::Fill),
            );
        }
        // The limit as a thin line across the bars, with its value
        let chart: Element<'a, Message> = match limit {
            Some(limit) => cosmic::iced::widget::stack![
                bars,
                widget::column::with_capacity(2)
                    .push(widget::space::vertical().height(Length::Fixed(
                        (HEIGHT + VALUE - height_of(limit) - 14.0).max(0.0)
                    )))
                    .push(
                        widget::container(text::caption(duration(limit)))
                            .align_x(Alignment::End)
                            .width(Length::Fill)
                            .height(Length::Fixed(14.0)),
                    )
                    .push(
                        widget::container(widget::space::horizontal())
                            .width(Length::Fill)
                            .height(Length::Fixed(1.0))
                            .class(theme::Container::custom(|theme| {
                                let mut color = theme.cosmic().on_bg_color();
                                color.alpha = 0.3;
                                cosmic::iced::widget::container::Style {
                                    background: Some(cosmic::iced::Color::from(color).into()),
                                    ..Default::default()
                                }
                            })),
                    ),
            ]
            .into(),
            None => bars.into(),
        };
        // The average of the days the computer was used
        let used: Vec<u64> = days
            .iter()
            .map(|(_, d)| seconds(d))
            .filter(|s| *s > 0)
            .collect();
        let average = used.iter().sum::<u64>() / used.len().max(1) as u64;
        let mut column = widget::column::with_capacity(2).push(
            // (the tab says "This week")
            settings::section().add(
                widget::column::with_capacity(3)
                    .spacing(theme::spacing().space_xxs)
                    .push(chart)
                    .push(labels)
                    .push(
                        widget::container(style::dim_caption(fill(
                            tr("Average: {} a day"),
                            &duration(average),
                        )))
                        .center_x(Length::Fill),
                    )
                    .padding([theme::spacing().space_xxs, space_s]),
            ),
        );
        // Where the screen time of the seven days went: the applications
        // in front the longest, then the rest, so that the times add up
        let total: u64 = days.iter().map(|(_, d)| seconds(d)).sum();
        let mut apps: std::collections::BTreeMap<&str, u64> = std::collections::BTreeMap::new();
        for (_, day) in &days {
            for (id, secs) in day.iter().flat_map(|d| d.apps.iter()) {
                // The "more time" window is not an application the child
                // uses: its time goes with the rest
                if !parental_apps::is_own(id) {
                    *apps.entry(id.as_str()).or_default() += secs;
                }
            }
        }
        let (apps, rest) = time_by_app(total, apps);
        if total >= 60 {
            let mut section = settings::section().title(tr("Most used applications"));
            let row = |icon: widget::icon::Handle, name: String, secs: u64| {
                settings::item_row(vec![
                    widget::icon(icon).size(24).into(),
                    widget::column::with_capacity(2)
                        .spacing(6)
                        .push(style::row_title(name))
                        .push(
                            // The share of the screen time
                            widget::progress_bar::determinate_linear(
                                (secs as f32 / total as f32).min(1.0),
                            )
                            .girth(6)
                            .width(Length::Fill),
                        )
                        .width(Length::Fill)
                        .into(),
                    // The same width for every time, so that the bars line
                    // up
                    text::body(duration(secs))
                        .align_x(Alignment::End)
                        .width(Length::Fixed(72.0))
                        .into(),
                ])
                .spacing(space_s)
            };
            let mut rows: Vec<(widget::icon::Handle, String, u64)> = apps
                .into_iter()
                .map(|(id, secs)| {
                    // In the applications list, or another launcher of the
                    // system (the tour, a window without a menu entry)
                    let app = self
                        .apps
                        .iter()
                        .flatten()
                        .chain(&self.launchers)
                        .find(|app| app.matches(id));
                    let icon = match app.map(|app| app.icon.as_str()) {
                        Some(icon) if icon.starts_with('/') => widget::icon::from_path(icon.into()),
                        Some(icon) if !icon.is_empty() => {
                            widget::icon::from_name(icon).size(24).handle()
                        }
                        _ => widget::icon::from_name("application-x-executable")
                            .size(24)
                            .handle(),
                    };
                    // No launcher: the last part of its id (org.kde.krita:
                    // Krita)
                    let name = app.map_or_else(|| pretty_id(id), |app| app.name.clone());
                    (icon, name, secs)
                })
                .collect();
            // No window in front (the desktop, the panel's and dock's
            // menus, the App Library), the applications in front less
            // than a minute or after the first five, the "more time" window
            if rest > 0 {
                rows.push((
                    widget::icon::from_name("video-display-symbolic")
                        .size(24)
                        .handle(),
                    tr("Desktop, menus and other applications").to_owned(),
                    rest,
                ));
            }
            // From the longest to the shortest, the rest among them
            rows.sort_by_key(|(_, _, secs)| std::cmp::Reverse(*secs));
            for (icon, name, secs) in rows {
                section = section.add(row(icon, name, secs));
            }
            column = column.push(section);
        }
        column.spacing(space_s).into()
    }
}

#[cfg(test)]
mod tests {
    use super::time_by_app;

    #[test]
    fn screen_time_by_app() {
        // 10 min on screen, two applications 1 min 50 s and 1 min 20 s,
        // one 40 s: shown 1 + 1 min, the rest 8 min (10 in all)
        let apps = [
            ("org.example.A", 110),
            ("org.example.B", 80),
            ("org.example.C", 40),
        ]
        .into_iter()
        .collect();
        assert_eq!(
            time_by_app(600, apps),
            (vec![("org.example.A", 110), ("org.example.B", 80)], 480)
        );
        // At most five, the longest first; nothing left over
        let apps = (0..7u64)
            .map(|i| {
                (
                    ["a", "b", "c", "d", "e", "f", "g"][i as usize],
                    60 * (i + 1),
                )
            })
            .collect();
        let (shown, rest) = time_by_app(28 * 60, apps);
        assert_eq!(
            shown.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
            ["g", "f", "e", "d", "c"]
        );
        assert_eq!(rest, 3 * 60);
        // Times counted for applications beyond the screen time (never
        // more than it): no negative rest
        assert_eq!(time_by_app(60, [("a", 120)].into_iter().collect()).1, 0);
    }
}
