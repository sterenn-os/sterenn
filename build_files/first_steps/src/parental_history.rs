// Parental controls: the "History" tab of a child's page. Its screen time
// by hour of a day, or by day of a week (Monday to Sunday) or of a month,
// with arrows to go back and forth (a year is kept, parental_days.rs) and
// "Today" to come back. A click on a day of a week or a month opens it.
// Then the applications most used in that time.

use super::*;
use crate::i18n::tr_n;
use parental_rules::{Day, day_number};
use sterenn_apps::calendar::{date_of, weekday_of};
use sterenn_apps::parental_days;

/// What a bar shows: an hour, or a day
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Period {
    #[default]
    Day,
    Week,
    Month,
}

#[derive(Clone, Debug)]
pub(super) enum HistoryMessage {
    /// Day, Week or Month
    Period(segmented_button::Entity),
    /// The arrows: the period before (false) or after (true)
    Move(bool),
    /// "Today": back to the period of today
    Today,
    /// A day of a week or a month, opened (its day number)
    Open(i64),
}

/// The tab's state: what it shows, and the days read from the history
pub(super) struct History {
    periods: segmented_button::SingleSelectModel,
    /// A day of the period shown (its day number). None: today
    at: Option<i64>,
    /// The days read when the tab opened (the time used file, newer, is
    /// read again with the accounts)
    days: Vec<Day>,
    /// The codes and passwords typed, read when the tab opened
    attempts: Vec<parental_code::Attempt>,
}

impl History {
    /// Weeks rather than days (--tab history, the image build's screenshot)
    pub(super) fn show_week(&mut self) {
        let week = self
            .periods
            .iter()
            .find(|entity| self.periods.data::<Period>(*entity) == Some(&Period::Week));
        if let Some(entity) = week {
            self.periods.choose(entity);
        }
    }

    pub(super) fn new() -> History {
        History {
            periods: segmented_button::Model::builder()
                .insert(|b| b.text(tr("Day")).data(Period::Day).activate())
                .insert(|b| b.text(tr("Week")).data(Period::Week))
                .insert(|b| b.text(tr("Month")).data(Period::Month))
                .build()
                .marked(),
            at: None,
            days: Vec::new(),
            attempts: Vec::new(),
        }
    }

    /// A child's page opens on the tab: its days, today's day shown
    pub(super) fn load(&mut self, account: &Account) {
        self.days = parental_days::all_days(&account.user, &account.usage);
        self.attempts = parental_code::load();
        self.at = None;
    }

    fn period(&self) -> Period {
        self.periods
            .active_data::<Period>()
            .copied()
            .unwrap_or_default()
    }
}

/// The first and last days of the period that holds `day`
fn range(period: Period, day: i64) -> (i64, i64) {
    match period {
        Period::Day => (day, day),
        Period::Week => {
            let monday = day - i64::from(weekday_of(day)) + 1;
            (monday, monday + 6)
        }
        Period::Month => {
            let (_, _, d) = date_of(day);
            let first = day - i64::from(d) + 1;
            let (_, _, last) = date_of(first + 31);
            // The 1st of the next month, a day back
            let next = first + 31 - i64::from(last) + 1;
            (first, next - 1)
        }
    }
}

/// "Jan" ... "Dec" (1 to 12), translated: for a week over two months
fn month_short(month: u32) -> &'static str {
    // ("May" is short already, and the same text as the full name)
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    MONTHS
        .get(month.saturating_sub(1) as usize)
        .map_or("", |name| tr(name))
}

/// "Mon" ... "Sun" (1 to 7), translated
pub(super) fn weekday_short(weekday: u32) -> &'static str {
    const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    DAYS.get(weekday.saturating_sub(1) as usize)
        .map_or("", |name| tr(name))
}

/// A Wayland app id as a name: its last part, capitalized
/// (org.kde.krita: Krita)
fn pretty_id(id: &str) -> String {
    let last = id.rsplit('.').next().unwrap_or(id);
    let mut chars = last.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// "January" ... "December" (1 to 12), translated
fn month_name(month: u32) -> &'static str {
    sterenn_apps::calendar::MONTHS
        .get(month.saturating_sub(1) as usize)
        .map_or("", |name| tr(name))
}

/// "January {year}" ... "December {year}" (1 to 12), translated: a month
/// alone, as a heading, which some languages name differently than in a
/// date (Polish: grudzień 2026, but 14 grudnia)
fn month_alone(month: u32) -> &'static str {
    const MONTHS: [&str; 12] = [
        "January {year}",
        "February {year}",
        "March {year}",
        "April {year}",
        "May {year}",
        "June {year}",
        "July {year}",
        "August {year}",
        "September {year}",
        "October {year}",
        "November {year}",
        "December {year}",
    ];
    MONTHS
        .get(month.saturating_sub(1) as usize)
        .map_or("", |name| tr(name))
}

/// A day of the month, as said in a date: the 1st is "1er" in French
fn day_text(day: u32) -> String {
    if day == 1 {
        tr("1").to_owned()
    } else {
        day.to_string()
    }
}

/// A day as at the start of a sentence: "Today", "Yesterday", "Sat,
/// December 5"
pub(super) fn day_label(day: i64, today: i64) -> String {
    period_label(Period::Day, (day, day), today)
}

/// The period's name, between the arrows (short: 25 letters at most, in
/// every language, with "Today" and the arrows beside it)
fn period_label(period: Period, (first, last): (i64, i64), today: i64) -> String {
    let (year, month, day) = date_of(first);
    let label = match period {
        Period::Day if first == today => tr("Today").to_owned(),
        Period::Day if first == today - 1 => tr("Yesterday").to_owned(),
        Period::Day => tr("{weekday}, {month} {day}")
            .replace("{weekday}", weekday_short(weekday_of(first)))
            .replace("{month}", month_name(month))
            .replace("{day}", &day_text(day)),
        Period::Week if (first..=last).contains(&today) => tr("This week").to_owned(),
        Period::Week => {
            let (_, last_month, last_day) = date_of(last);
            if last_month == month {
                tr("{month} {first} – {last}")
                    .replace("{month}", month_name(month))
                    .replace("{first}", &day_text(day))
                    .replace("{last}", &last_day.to_string())
            } else {
                tr("{first_month} {first} – {last_month} {last}")
                    .replace("{first_month}", month_short(month))
                    .replace("{first}", &day_text(day))
                    .replace("{last_month}", month_short(last_month))
                    .replace("{last}", &day_text(last_day))
            }
        }
        Period::Month => month_alone(month).replace("{year}", &year.to_string()),
    };
    // "du 23 au 29 novembre" starts a line: "Du 23..."
    let mut chars = label.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// The four applications in front the longest (a minute at least), and
/// the rest of the screen time: whole minutes, as shown, so that the times
/// shown add up to the screen time shown (five rows at most: the tab fits
/// without scrolling)
pub(super) fn time_by_app(
    total: u64,
    apps: std::collections::BTreeMap<&str, u64>,
) -> (Vec<(&str, u64)>, u64) {
    let mut apps: Vec<(&str, u64)> = apps.into_iter().filter(|(_, s)| *s >= 60).collect();
    apps.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    apps.truncate(4);
    let shown: u64 = apps.iter().map(|(_, secs)| secs / 60).sum();
    let rest = (total / 60).saturating_sub(shown) * 60;
    (apps, rest)
}

/// "18:00", "18 h", or "6 PM"
fn hour_label(hour: u32) -> String {
    if hours::twelve_hours() {
        hours::clock(hour * 60).replace(":00", "")
    } else {
        fill(tr("{}:00"), &hour.to_string())
    }
}

/// The hours under a day's 24 bars: every six hours, each in the room of
/// three bars ("18:00" is wider than one), the first from the left edge
fn hour_labels<'a>() -> Element<'a, Message> {
    let mut labels = widget::row::with_capacity(8);
    for (bars, hour) in [
        (2, Some(0)),
        (3, None),
        (3, Some(6)),
        (3, None),
        (3, Some(12)),
        (3, None),
        (3, Some(18)),
        (4, None),
    ] {
        let label = hour.map(hour_label).unwrap_or_default();
        let label = widget::container(style::caption(label).wrapping(Wrapping::None))
            .width(Length::FillPortion(bars));
        labels = labels.push(if hour == Some(0) {
            label
        } else {
            label.align_x(Alignment::Center)
        });
    }
    labels.into()
}

/// The color of a bar
#[derive(Clone, Copy)]
enum Fill {
    Accent,
    Faint,
    /// The time past the limit with only a warning
    Over,
}

/// A rounded bar (its top or its bottom only, as part of a bar)
fn bar<'a>(width: f32, height: f32, fill: Fill, corners: [bool; 2]) -> Element<'a, Message> {
    let round = |on: bool| if on { 3.0 } else { 0.0 };
    let radius = [
        round(corners[0]),
        round(corners[0]),
        round(corners[1]),
        round(corners[1]),
    ];
    widget::container(widget::space::horizontal().width(Length::Fixed(0.0)))
        .width(Length::Fixed(width))
        .height(Length::Fixed(height))
        .class(theme::Container::custom(move |theme| {
            let cosmic = theme.cosmic();
            let color = match fill {
                Fill::Accent => cosmic.accent_color(),
                Fill::Over => style::over_color(theme),
                Fill::Faint => {
                    let mut color = cosmic.on_bg_color();
                    color.alpha = 0.15;
                    color
                }
            };
            cosmic::iced::widget::container::Style {
                background: Some(cosmic::iced::Color::from(color).into()),
                border: cosmic::iced::Border {
                    radius: radius.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        }))
        .into()
}

/// A caption for time past the limit (bold for a bar's value)
fn over_caption<'a>(caption: String, bold: bool) -> Element<'a, Message> {
    let style = |theme: &cosmic::Theme| cosmic::iced::widget::text::Style {
        color: Some(style::over_color(theme).into()),
        ..Default::default()
    };
    if bold {
        style::caption_heading(caption)
    } else {
        style::caption(caption)
    }
    .wrapping(Wrapping::None)
    .class(theme::Text::Custom(style))
    .into()
}

/// One bar of the chart
struct Slot {
    seconds: u64,
    /// Of that time, what went past the limit with only a warning
    over: u64,
    label: String,
    /// The day to open on a click (a day of a week or a month, until today)
    open: Option<i64>,
    /// Today, in bold
    today: bool,
}

/// Room for the bars, and above them for their value
const HEIGHT: f32 = 64.0;
const VALUE: f32 = 16.0;

impl App {
    pub(super) fn history_update(&mut self, message: HistoryMessage) -> Task<Message> {
        let today = Now::read().and_then(|now| day_number(&now.date));
        let period = self.history.period();
        match message {
            HistoryMessage::Period(entity) => self.history.periods.choose(entity),
            HistoryMessage::Move(later) => {
                if let Some(today) = today {
                    let (first, last) = range(period, self.history.at.unwrap_or(today));
                    let at = if later { last + 1 } else { first - 1 };
                    self.history.at = (at < today).then_some(at.min(today));
                }
            }
            HistoryMessage::Today => self.history.at = None,
            HistoryMessage::Open(day) => {
                self.history.periods.choose_first();
                self.history.at = today.filter(|today| day < *today).map(|_| day);
            }
        }
        Task::none()
    }

    /// The tab: the period's controls, its chart, then its applications
    pub(super) fn history<'a>(&'a self, account: &Account, rules: &Rules) -> Element<'a, Message> {
        let cosmic_theme::Spacing {
            space_xxs,
            space_xs,
            space_s,
            ..
        } = theme::spacing();
        let Some((now, today)) = self
            .now
            .as_ref()
            .and_then(|now| day_number(&now.date).map(|today| (now, today)))
        else {
            return widget::column::with_capacity(0).into();
        };
        // The days read from the history, the time used file's over them
        let days: std::collections::BTreeMap<i64, &Day> = self
            .history
            .days
            .iter()
            .chain(&account.usage.history)
            .chain([&account.usage.today])
            .filter_map(|day| Some((day_number(&day.date)?, day)))
            .filter(|(number, _)| *number <= today)
            .collect();
        let first_known = days.keys().next().copied().unwrap_or(today).min(today);
        let period = self.history.period();
        let at = self.history.at.unwrap_or(today).clamp(first_known, today);
        let (first, last) = range(period, at);
        // (whole minutes, as shown: the days add up to the total)
        let minutes = |seconds: u64| seconds / 60 * 60;
        let seconds = |number: i64| days.get(&number).map_or(0, |day| minutes(day.seconds));
        let over = |number: i64| {
            days.get(&number)
                .map_or(0, |day| minutes(day.over.min(day.seconds)))
        };

        // The bars: the hours of a day, or the days of a week or a month
        let slots: Vec<Slot> = match period {
            Period::Day => {
                let hours = days.get(&first).map(|day| day.hours.clone());
                (0..24u32)
                    .map(|hour| Slot {
                        over: 0,
                        seconds: hours
                            .as_ref()
                            .and_then(|hours| hours.get(hour as usize).copied())
                            .unwrap_or(0),
                        label: String::new(),
                        open: None,
                        today: false,
                    })
                    .collect()
            }
            Period::Week | Period::Month => (first..=last)
                .map(|number| {
                    let (_, _, day) = date_of(number);
                    let label = match period {
                        Period::Week => format!("{} {day}", weekday_short(weekday_of(number))),
                        // The 1st, 8th, 15th, 22nd and 29th
                        _ if day % 7 == 1 => day.to_string(),
                        _ => String::new(),
                    };
                    Slot {
                        seconds: seconds(number),
                        over: over(number),
                        label,
                        open: (number <= today).then_some(number),
                        today: number == today,
                    }
                })
                .collect(),
        };
        let most = slots.iter().map(|slot| slot.seconds).max().unwrap_or(0);
        let highest = most.max(60) as f32;
        let bar_width = match slots.len() {
            24 => 14.0,
            7 => 34.0,
            _ => 11.0,
        };
        let values = period == Period::Week;
        let mut bars = widget::row::with_capacity(slots.len())
            .align_y(Alignment::End)
            .height(Length::Fixed(HEIGHT + if values { VALUE } else { 0.0 }));
        let mut labels = widget::row::with_capacity(slots.len());
        for slot in &slots {
            let mut column = widget::column::with_capacity(2)
                .spacing(2)
                .align_x(Alignment::Center)
                .width(Length::Fill);
            if values && slot.seconds >= 60 {
                // (on one line: "1 Std. 40 Min." just fits its column)
                column = column.push(if slot.over >= 60 {
                    over_caption(duration(slot.seconds), true)
                } else {
                    if slot.today {
                        style::caption_heading(duration(slot.seconds))
                    } else {
                        style::caption(duration(slot.seconds))
                    }
                    .wrapping(Wrapping::None)
                    .into()
                });
            }
            let height = (slot.seconds as f32 / highest * HEIGHT).max(4.0);
            // The time past the limit on top, in yellow
            let over_height = (slot.over as f32 / highest * HEIGHT).min(height);
            column = if over_height >= 1.0 {
                column.push(
                    widget::column::with_capacity(2)
                        .push(bar(bar_width, over_height, Fill::Over, [true, false]))
                        .push_maybe((height - over_height >= 1.0).then(|| {
                            bar(bar_width, height - over_height, Fill::Accent, [false, true])
                        }))
                        .apply(widget::container)
                        .clip(true),
                )
            } else {
                let fill = if slot.seconds > 0 {
                    Fill::Accent
                } else {
                    Fill::Faint
                };
                column.push(bar(bar_width, height, fill, [true, true]))
            };
            bars = bars.push(match slot.open {
                // The whole column opens the day (the bar alone is small)
                Some(day) => Element::from(
                    widget::button::custom(
                        widget::container(column)
                            .align_bottom(Length::Fill)
                            .width(Length::Fill),
                    )
                    .name(format!("{}, {}", slot.label, duration(slot.seconds)))
                    .padding(0)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .class(theme::Button::MenuItem)
                    .on_press(Message::History(HistoryMessage::Open(day))),
                ),
                None => column.into(),
            });
            // (on one line, wider than its bar if need be: "12 h")
            labels = labels.push(
                widget::container(
                    if slot.today {
                        style::caption_heading(slot.label.clone())
                    } else {
                        style::caption(slot.label.clone())
                    }
                    .wrapping(Wrapping::None),
                )
                .center_x(Length::Fill),
            );
        }

        let labels = if period == Period::Day {
            hour_labels()
        } else {
            labels.into()
        };

        // Under the chart: the total, and a day's limit or the average,
        // then the time past the limit with only a warning
        let total: u64 = (first..=last).map(seconds).sum();
        let over_days = (first..=last).filter(|day| over(*day) >= 60).count();
        let over_total: u64 = (first..=last).map(over).sum();
        let over_text = match (period, over_days) {
            (_, 0) => None,
            (Period::Day, _) => Some(fill(tr("{} over"), &duration(over_total))),
            _ => Some(
                tr_n(
                    "{days} day over the limit, {time} in all",
                    "{days} days over the limit, {time} in all",
                    over_days as u64,
                )
                .replace("{days}", &over_days.to_string())
                .replace("{time}", &duration(over_total)),
            ),
        };
        let summary = match period {
            Period::Day => {
                let allowed = (first == today)
                    .then(|| {
                        let used = account.usage.used_today(now);
                        parental_rules::verdict(rules, used, &account.extra, now).allowed_today
                    })
                    .flatten();
                match allowed {
                    Some(allowed) => tr("Total: {used} of {allowed}")
                        .replace("{used}", &duration(total))
                        .replace("{allowed}", &duration(allowed)),
                    None => fill(tr("Total: {}"), &duration(total)),
                }
            }
            _ => {
                // The average of the days the computer was used
                let used = (first..=last).filter(|day| seconds(*day) > 0).count();
                format!(
                    "{} · {}",
                    fill(tr("Total: {}"), &duration(total)),
                    fill(
                        tr("Average: {} a day"),
                        &duration(total / used.max(1) as u64)
                    )
                )
            }
        };
        let mut chart = widget::column::with_capacity(4)
            .spacing(space_xxs)
            // (the section has room around it already)
            .padding([0, space_xxs])
            .push(bars)
            .push(labels);
        // A day counted before the hours were
        if period == Period::Day
            && total > 0
            && days.get(&first).is_some_and(|d| d.hours.is_empty())
        {
            chart = chart.push(
                widget::container(style::dim_caption(tr("No detail by hour for this day.")))
                    .center_x(Length::Fill),
            );
        }
        let summary = widget::row::with_capacity(2)
            .push(style::dim_caption(summary))
            .push_maybe(over_text.map(|over| over_caption(format!(" · {over}"), false)));
        chart = chart.push(widget::container(summary).center_x(Length::Fill));

        // The controls: Day, Week, Month, "Today", the arrows and the period
        let message = |m: HistoryMessage| Message::History(m);
        let arrow = |icon: &'static str, name: &'static str, on: bool, later: bool| {
            let arrow = widget::button::icon(widget::icon::from_name(icon))
                .name(name)
                .on_press_maybe(on.then(|| message(HistoryMessage::Move(later))));
            sterenn_apps::tip::above(arrow, name)
        };
        let controls = widget::row::with_capacity(4)
            .spacing(space_xs)
            .align_y(Alignment::Center)
            .push(
                widget::segmented_control::horizontal(&self.history.periods)
                    .style(style::tabs())
                    .on_activate(|entity| Message::History(HistoryMessage::Period(entity)))
                    .width(Length::Shrink),
            )
            .push(widget::space::horizontal().width(Length::Fill))
            .push_maybe((last < today).then(|| {
                widget::button::standard(tr("Today")).on_press(message(HistoryMessage::Today))
            }))
            .push(
                // Close together: the arrow buttons have room around their
                // icon already, and the French row needs every pixel
                widget::row::with_capacity(3)
                    .align_y(Alignment::Center)
                    .push(arrow(
                        "go-previous-symbolic",
                        tr("Previous period"),
                        first > first_known,
                        false,
                    ))
                    // A fixed width, so that the arrows stay in place from
                    // one period to the next ("Today" comes and goes on
                    // their left). The longest label, "Del 21 al 27 de
                    // septiembre", fits
                    .push(
                        text::heading(period_label(period, (first, last), today))
                            .align_x(Alignment::Center)
                            .width(Length::Fixed(190.0)),
                    )
                    .push(arrow(
                        "go-next-symbolic",
                        tr("Next period"),
                        last < today,
                        true,
                    )),
            );

        let mut column = widget::column::with_capacity(3)
            .spacing(space_s)
            .push(controls)
            .push(settings::section().add(chart))
            .push_maybe(self.grants_section(
                account,
                &self.history.attempts,
                now,
                (first, last, today),
            ))
            .push_maybe(self.day_grants_section(account, now, (first, last, today)));
        if let Some(apps) = self.apps_used(&days, (first, last), total) {
            column = column.push(apps);
        }
        column.into()
    }

    /// Where the screen time of the period went: the applications in front
    /// the longest, then the rest, so that the times add up
    fn apps_used<'a>(
        &'a self,
        days: &std::collections::BTreeMap<i64, &Day>,
        (first, last): (i64, i64),
        total: u64,
    ) -> Option<Element<'a, Message>> {
        if total < 60 {
            return None;
        }
        let space_s = theme::spacing().space_s;
        let mut apps: std::collections::BTreeMap<&str, u64> = std::collections::BTreeMap::new();
        for day in days.range(first..=last).map(|(_, day)| day) {
            for (id, secs) in &day.apps {
                // The "more time" window is not an application the child
                // uses: its time goes with the rest
                if !parental_apps::is_own(id) {
                    *apps.entry(id.as_str()).or_default() += secs;
                }
            }
        }
        let (apps, rest) = time_by_app(total, apps);
        let row = |icon: widget::icon::Handle, name: String, secs: u64, width: f32| {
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
                // The same width for every time, so that the bars line up
                text::body(duration(secs))
                    .align_x(Alignment::End)
                    .wrapping(Wrapping::None)
                    .width(Length::Fixed(width))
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
        // No window in front (the desktop, the panel's and dock's menus,
        // the App Library), the applications in front less than a minute or
        // after the first four, the "more time" window
        if rest > 0 {
            rows.push((
                widget::icon::from_name("video-display-symbolic")
                    .size(24)
                    .handle(),
                tr("Desktop, menus and other apps").to_owned(),
                rest,
            ));
        }
        // From the longest to the shortest, the rest among them
        rows.sort_by_key(|(_, _, secs)| std::cmp::Reverse(*secs));
        // Room for the longest time on one line ("6 Std. 06 Min." in
        // German), about 7.5 pixels a character
        let width = rows
            .iter()
            .map(|(_, _, secs)| duration(*secs).chars().count())
            .max()
            .map_or(72.0, |chars| (chars as f32 * 7.5 + 8.0).max(72.0));
        let mut section = settings::section().title(tr("Most used apps"));
        for (icon, name, secs) in rows {
            section = section.add(row(icon, name, secs, width));
        }
        Some(section.into())
    }
}

/// Every text of the tab, for the translation check
pub(super) const TEXTS: &[&str] = &[
    "History",
    "Day",
    "Week",
    "Month",
    "Yesterday",
    "Previous period",
    "Next period",
    "{weekday}, {month} {day}",
    "{month} {first} – {last}",
    "{first_month} {first} – {last_month} {last}",
    "January {year}",
    "February {year}",
    "March {year}",
    "April {year}",
    "May {year}",
    "June {year}",
    "July {year}",
    "August {year}",
    "September {year}",
    "October {year}",
    "November {year}",
    "December {year}",
    "{}:00",
    "Total: {}",
    "Total: {used} of {allowed}",
    "No detail by hour for this day.",
    "{days} day over the limit, {time} in all",
    "{days} days over the limit, {time} in all",
    // The 1st of a month in a date ("1er" in French)
    "1",
    "Jan",
    "Feb",
    "Mar",
    "Apr",
    "Jun",
    "Jul",
    "Aug",
    "Sep",
    "Oct",
    "Nov",
    "Dec",
];

#[cfg(test)]
mod tests {
    use super::*;

    fn day(date: &str) -> i64 {
        day_number(date).expect("a date")
    }

    #[test]
    fn periods_hold_their_days() {
        // Week: Monday to Sunday. Month: the 1st to the last day
        assert_eq!(
            range(Period::Week, day("2026-12-01")),
            (day("2026-11-30"), day("2026-12-06"))
        );
        assert_eq!(
            range(Period::Month, day("2026-11-17")),
            (day("2026-11-01"), day("2026-11-30"))
        );
        assert_eq!(
            range(Period::Month, day("2028-02-29")),
            (day("2028-02-01"), day("2028-02-29"))
        );
        assert_eq!(
            range(Period::Month, day("2026-12-31")),
            (day("2026-12-01"), day("2026-12-31"))
        );
    }

    #[test]
    fn periods_are_named() {
        let today = day("2026-12-01");
        let label = |period, at| period_label(period, range(period, at), today);
        assert_eq!(label(Period::Day, today), "Today");
        assert_eq!(label(Period::Day, today - 1), "Yesterday");
        assert_eq!(label(Period::Day, day("2026-11-25")), "Wed, November 25");
        assert_eq!(label(Period::Week, today), "This week");
        assert_eq!(label(Period::Week, day("2026-11-25")), "November 23 – 29");
        assert_eq!(label(Period::Week, today - 7), "November 23 – 29");
        assert_eq!(label(Period::Week, day("2026-11-03")), "November 2 – 8");
        assert_eq!(label(Period::Week, day("2026-10-01")), "Sep 28 – Oct 4");
        assert_eq!(label(Period::Month, today), "December 2026");
    }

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
        // At most four, the longest first, then the rest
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
            ["g", "f", "e", "d"]
        );
        assert_eq!(rest, 6 * 60);
        // Times counted for applications beyond the screen time (never
        // more than it): no negative rest
        assert_eq!(time_by_app(60, [("a", 120)].into_iter().collect()).1, 0);
    }
}
