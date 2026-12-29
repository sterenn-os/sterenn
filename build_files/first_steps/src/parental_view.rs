// Parental controls: what the parent's window shows (App::view's pages and
// the widgets they are made of). The History tab is parental_history.rs, the
// applications parental_apps_page.rs and parental_school.rs, the lists of sites
// parental_site_lists.rs, the "more time" window parental_more_time.rs, the
// "Add a child account" page parental_add_view.rs.

use super::*;
use crate::i18n::tr_n;

/// The parent's window: high enough for the first page of a family of
/// three children. The child's page is in tabs so that it fits. As narrow as a third of a 1920-pixel screen: the five tabs still fit, the
/// widest being German's chosen first one
pub(super) const SIZE: (f32, f32) = (760.0, 800.0);
/// A child's small windows: the child's picture, the title, the amounts,
/// bedtime, when the session closes and the buttons (wide enough for the
/// amounts in German, "15 Min." to "Kein Limit")
pub(super) const SMALL: (f32, f32) = (480.0, 620.0);

impl App {
    /// The page around a content: the way up (App::up), its header (a
    /// picture, the title and a caption), then the content. It scrolls only
    /// when the window is made smaller than its default size
    pub(super) fn frame<'a>(
        &'a self,
        picture: Element<'a, Message>,
        title: String,
        caption: Option<String>,
        content: Element<'a, Message>,
    ) -> Element<'a, Message> {
        let caption =
            caption.map(|caption| style::dim_caption(caption).wrapping(Wrapping::Word).into());
        self.frame_with(picture, title, caption.into_iter().collect(), None, content)
    }

    /// The same, with what goes under the title, and a button at the end
    /// of the header
    pub(super) fn frame_with<'a>(
        &'a self,
        picture: Element<'a, Message>,
        title: String,
        under: Vec<Element<'a, Message>>,
        action: Option<Element<'a, Message>>,
        content: Element<'a, Message>,
    ) -> Element<'a, Message> {
        let cosmic_theme::Spacing {
            space_xxs,
            space_m,
            space_l,
            ..
        } = theme::spacing();
        let header = style::page_header_with(picture, title, under, action);
        // (the way up has its own padding, without it, the same space)
        let top = match self.up() {
            Some(up) => style::below_up_link(up, header),
            None => widget::column::with_capacity(2)
                .push(widget::space::vertical().height(space_xxs))
                .push(header)
                .into(),
        };
        widget::column::with_capacity(5)
            .push(top)
            .push(widget::space::vertical().height(space_m))
            .push(content)
            .push(widget::space::vertical().height(space_l))
            .max_width(640.0)
            .width(640.0)
            .apply(widget::container)
            .center_x(Length::Fill)
            .apply(widget::scrollable)
            .id(widget::Id::new(sterenn_apps::page_keys::PAGE))
            .into()
    }

    /// The way up, above the title (style::up_link): from a child's lists
    /// to the child's page, from the second step of "Add a child account"
    /// to the first one, from the others to the first page. Not on the
    /// first page. Off while the account is created
    fn up(&self) -> Option<Element<'_, Message>> {
        if self.locked() {
            return None;
        }
        let parent = self.page_above()?;
        let creating = self.page == Page::Add && self.add_rules && self.busy;
        Some(style::up_link(parent, (!creating).then_some(Message::Back)))
    }

    /// The name of the page one level up
    pub(super) fn page_above(&self) -> Option<String> {
        Some(match &self.page {
            Page::Apps(user) | Page::SchoolApps(user) | Page::Sites(user, _) => self
                .account(user)
                .map_or(user.clone(), |account| account.name.clone()),
            Page::Add if self.add_rules => tr("Step 1 of 2: the account").to_owned(),
            Page::Child(_) | Page::MoreTime(_) | Page::Checkup | Page::Links | Page::Add => {
                tr(self.first_title()).to_owned()
            }
            Page::Home | Page::Family => return None,
        })
    }
}

/// The app's icon, at the size of a page header's picture
pub(super) fn app_icon<'a>() -> Element<'a, Message> {
    // As Tools' tile and header for Parental controls
    style::icon_disc("preferences-system-parental-controls-symbolic", 44)
}

/// Sterenn OS's profile pictures, to pick one for a new child account (the
/// links, such as COSMIC's default picture, are not listed twice): empty
/// places at first, then cut round in the background (Message::Faces)
pub(super) fn faces() -> (Vec<style::Picture>, Task<Message>) {
    let mut faces: Vec<PathBuf> = std::fs::read_dir(FACES)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "png"))
        .collect();
    faces.sort();
    let waiting = style::waiting_pictures(&faces);
    let task = Task::perform(
        async move {
            tokio::task::spawn_blocking(move || style::round_pictures(faces))
                .await
                .unwrap_or_default()
        },
        |faces| cosmic::Action::App(Message::Faces(faces)),
    );
    (waiting, task)
}

/// A row's text: a first line, and a caption under it
pub(super) fn two_lines<'a>(first: impl Into<String>, caption: String) -> Element<'a, Message> {
    widget::column::with_capacity(2)
        .spacing(2)
        .push(style::row_title(first.into()))
        .push(style::dim_caption(caption).wrapping(Wrapping::Word))
        .width(Length::Fill)
        .into()
}

/// The same with what asks for something to be done, in the warning color
pub(super) fn two_lines_warned<'a>(
    first: impl Into<String>,
    caption: String,
) -> Element<'a, Message> {
    widget::column::with_capacity(2)
        .spacing(2)
        .push(style::row_title(first.into()))
        .push(parental_code_view::warning_caption(caption).wrapping(Wrapping::Word))
        .width(Length::Fill)
        .into()
}

/// The sites a parent blocked, by name: "roblox.com, twitch.tv", then
/// how many more past three
fn blocked_caption(rules: &Rules) -> String {
    let names: Vec<String> = rules.blocked_sites.iter().map(|s| readable(s)).collect();
    match names.len() {
        0 => tr("None. For a site you want blocked.").to_owned(),
        1..=3 => names.join(", "),
        count => tr("{list} and {count} more")
            .replace("{list}", &names[..3].join(", "))
            .replace("{count}", &(count - 3).to_string()),
    }
}

/// What a child's exceptions to the family filter are: the sites that open
/// even if it blocks them
fn exceptions_caption(rules: &Rules) -> String {
    match rules.exception_sites.len() {
        0 => tr("None. For a site the filter blocks by mistake.").to_owned(),
        1 => tr("One site, even if the filter blocks it").to_owned(),
        count => fill(
            tr_n(
                "{} site, even if the filter blocks it",
                "{} sites, even if the filter blocks them",
                count as u64,
            ),
            &count.to_string(),
        ),
    }
}

/// What a child's allowed sites are, with "Only allowed sites": the only
/// ones it can open
fn allowed_caption(rules: &Rules, name: &str) -> String {
    match rules.allowed_sites.len() {
        0 => fill(tr("None: {} cannot open any site"), name),
        1 => fill(tr("The only site {} can open"), name),
        count => tr("The only sites {name} can open: {count}")
            .replace("{name}", name)
            .replace("{count}", &count.to_string()),
    }
}

/// "Monday" ... "Sunday" (1 to 7), translated
pub(super) fn weekday_name(weekday: u32) -> &'static str {
    const DAYS: [&str; 7] = [
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
        "Sunday",
    ];
    DAYS.get(weekday.saturating_sub(1) as usize)
        .map_or("", |name| tr(name))
}

/// The days whose screen time is set: "Wednesday", "Monday to Friday",
/// "Mon, Wed, Fri"
fn days_title(days: Days) -> String {
    match days {
        Days::ALL => tr("Every day of the week").to_owned(),
        Days::WEEKDAYS => tr("Monday to Friday").to_owned(),
        Days::WEEKEND => tr("Saturday and Sunday").to_owned(),
        _ => match days.list().collect::<Vec<_>>().as_slice() {
            [weekday] => weekday_name(*weekday).to_owned(),
            several => {
                let names = several
                    .iter()
                    .map(|weekday| parental_history::weekday_short(*weekday))
                    .collect::<Vec<_>>()
                    .join(", ");
                // A title: "Mer, ven, sam"
                let mut chars = names.chars();
                chars.next().map_or_else(String::new, |first| {
                    first.to_uppercase().chain(chars).collect()
                })
            }
        },
    }
}

/// The days in the middle of a sentence ("Screen time: Tuesday"): with a
/// small letter in the languages that write them so (mardi, martes...)
fn mid_sentence(title: String) -> String {
    if !i18n::rules().is_some_and(|language| language.small_days) {
        return title;
    }
    let mut chars = title.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_lowercase().chain(chars).collect()
    })
}

/// A day's tile, or the round button of several days at once: the colors
/// of a standard button, seen in the light theme too. What is picked is
/// tinted and outlined in the accent color (style::picked_ground), the
/// keyboard focus a ring around it
fn day_style(picked: bool, round: bool) -> theme::Button {
    fn style(
        (picked, round): (bool, bool),
        theme: &cosmic::Theme,
        hover: bool,
        focused: bool,
    ) -> widget::button::Style {
        let cosmic = theme.cosmic();
        let mut style = widget::button::Style::new();
        let ground: cosmic::iced::Color = if hover {
            cosmic.button.hover
        } else {
            cosmic.button.base
        }
        .into();
        style.background = Some(cosmic::iced::Background::Color(if picked {
            style::picked_ground(ground, cosmic.accent.base.into())
        } else {
            ground
        }));
        style.border_radius = if round {
            cosmic.corner_radii.radius_xl.into()
        } else {
            cosmic.corner_radii.radius_s.into()
        };
        style.text_color = Some(cosmic.button.on.into());
        if picked {
            style.border_width = 2.0;
            style.border_color = cosmic.accent.base.into();
        }
        if focused {
            style.outline_width = 2.0;
            style.outline_color = cosmic.accent.base.into();
        }
        style
    }
    theme::Button::Custom {
        active: Box::new(move |focused, theme| style((picked, round), theme, false, focused)),
        disabled: Box::new(move |theme| style((picked, round), theme, false, false)),
        hovered: Box::new(move |focused, theme| style((picked, round), theme, true, focused)),
        pressed: Box::new(move |focused, theme| style((picked, round), theme, true, focused)),
    }
}

/// A day's screen time on its tile: "2 h", "1 h 30", "45 min"
fn short_duration(minutes: u32) -> String {
    let (h, m) = (minutes / 60, minutes % 60);
    if h > 0 && m > 0 {
        tr("{h} h {m}")
            .replace("{h}", &h.to_string())
            .replace("{m}", &format!("{m:02}"))
    } else {
        duration(u64::from(minutes) * 60)
    }
}

/// The child's account: the Family folder that the accounts share
/// (family_folder.rs), whether the child may add and change files there, or
/// only open them. Whether the child may link a phone (Control Center >
/// Your phone), a change counting from the child's next login. Whether the
/// child takes part in the family board (board.rs), and the rules removed
/// once the child has grown up (parental_remove.rs)
fn account_section<'a>(account: &Account, rules: &Rules) -> Element<'a, Message> {
    let switch = |picture: Element<'a, Message>,
                  title: &'static str,
                  caption: &'static str,
                  on: bool,
                  change: fn(bool) -> Message| {
        style::switch_row(
            settings::item_row(vec![
                picture,
                two_lines(tr(title), tr(caption).replace("{name}", &account.name)),
                widget::toggler(on).on_toggle(change).into(),
            ])
            .spacing(theme::spacing().space_s),
            tr(title),
            Some(change(!on)),
        )
    };
    settings::section()
        .title(fill(tr("{}’s account"), &account.name))
        .add(switch(
            // The folder itself, as COSMIC Files shows it
            widget::icon::from_name("folder-family").size(32).into(),
            "Family folder",
            "{name} can add and change files there.",
            rules.family_folder,
            Message::FamilyFolder,
        ))
        .add(switch(
            // (Control Center's symbol for Your phone)
            style::icon_disc("smartphone-symbolic", 32),
            "Link a phone",
            "{name} can link a phone: files and a remote control.",
            rules.phone,
            Message::Phone,
        ))
        .add(switch(
            // (the family board's own symbol, in its header)
            style::icon_disc("chat-symbolic", 32),
            "Family board",
            "{name} can leave and read notes.",
            rules.board,
            Message::Board,
        ))
        .add(missions_row(account))
        .into()
}

/// How far the child got in the explorer's missions of this edition
/// (missions.rs): what the parental service kept of it, nothing to change
fn missions_row<'a>(account: &Account) -> Element<'a, Message> {
    use sterenn_apps::missions_progress;
    let edition = sterenn_apps::edition::release_name();
    let figure = missions_progress::figure_of(edition.as_deref());
    let (done, total) = account.missions.of(figure.star);
    let last = account.missions.last().and_then(missions_progress::title);
    let caption = match (done, last) {
        (0, _) | (_, None) => tr("Not started yet.").to_owned(),
        (1, Some(last)) => tr(figure.lit[0])
            .replace("{total}", &total.to_string())
            .replace("{}", tr(last)),
        (_, Some(last)) => tr(figure.lit[1])
            .replace("{done}", &done.to_string())
            .replace("{total}", &total.to_string())
            .replace("{}", tr(last)),
    };
    settings::item_row(vec![
        style::icon_disc("starred-symbolic", 32),
        two_lines(tr("Explorer’s missions"), caption),
    ])
    .spacing(theme::spacing().space_s)
    .into()
}

/// A warning in a row: the caption in the theme's warning color
pub(super) fn warning_caption<'a>(caption: String) -> Element<'a, Message> {
    style::caption(caption)
        .wrapping(Wrapping::Word)
        .class(theme::Text::Custom(|theme| {
            cosmic::iced::widget::text::Style {
                color: Some(theme.cosmic().warning_color().into()),
                ..Default::default()
            }
        }))
        .width(Length::Fill)
        .into()
}

/// The warning symbol, in the theme's warning color
pub(super) fn warning_icon<'a>() -> Element<'a, Message> {
    style::symbol("dialog-warning-symbolic", 20)
        .apply(widget::container)
        .class(theme::Container::custom(|theme| {
            cosmic::iced::widget::container::Style {
                icon_color: Some(theme.cosmic().warning_color().into()),
                ..Default::default()
            }
        }))
        .into()
}

/// A word in a small rounded box next to a row's title: "Recommended",
/// "Child" (on the accent color), "Adult"
pub(super) fn pill<'a>(label: &'static str, accent: bool) -> Element<'a, Message> {
    pill_text(tr(label).to_owned(), accent)
}

/// ... or a suggested age, "12+"
pub(super) fn pill_text<'a>(label: String, accent: bool) -> Element<'a, Message> {
    style::caption(label)
        .apply(widget::container)
        .padding([1, 8])
        .class(theme::Container::custom(move |theme| {
            let cosmic = theme.cosmic();
            let (background, text) = if accent {
                (cosmic.accent_color(), cosmic.accent.on)
            } else {
                let mut background = cosmic.on_bg_color();
                background.alpha = 0.12;
                (background, cosmic.on_bg_color())
            };
            cosmic::iced::widget::container::Style {
                background: Some(cosmic::iced::Color::from(background).into()),
                text_color: Some(cosmic::iced::Color::from(text)),
                border: cosmic::iced::Border {
                    radius: 10.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        }))
        .into()
}

pub(super) fn avatar<'a>(account: &Account, size: u16) -> Element<'a, Message> {
    match &account.avatar {
        Some(handle) => widget::image(handle.clone())
            .width(size)
            .height(size)
            .into(),
        None => widget::icon::from_name("avatar-default-symbolic")
            .size(size)
            .into(),
    }
}

/// A time's - and + buttons and its field (stepper), side by side
pub(super) const STEPPER_WIDTH: f32 = 32.0 + 4.0 + 128.0 + 4.0 + 32.0;
/// The room under it, one line of caption
const ERROR_ROOM: f32 = 2.0 + 17.0;

/// Under a time's field: what to type instead of a time that could not be
/// read, in the warning color, as wide as the field and its buttons (the
/// tests check that it fits). The same room without it
fn error_room<'a>(wrong: Option<String>) -> Element<'a, Message> {
    style::caption(wrong.unwrap_or_default())
        .class(theme::Text::Custom(|theme| {
            cosmic::iced::widget::text::Style {
                color: Some(theme.cosmic().warning_color().into()),
                ..Default::default()
            }
        }))
        .wrapping(Wrapping::None)
        .center()
        .width(Length::Fixed(STEPPER_WIDTH))
        .height(Length::Fixed(ERROR_ROOM - 2.0))
        .into()
}

/// A value between a - and a + button. A focused button's ring is drawn
/// 3 px outside it and a focused field's 2 px outside it: the gap keeps
/// each ring clear of its neighbor.
pub(super) fn stepper<'a>(
    less: impl Into<Element<'a, Message>>,
    field: impl Into<Element<'a, Message>>,
    more: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    widget::row::with_capacity(3)
        .push(less)
        .push(field)
        .push(more)
        .spacing(theme::spacing().space_xxs)
        .align_y(Alignment::Center)
        .into()
}

/// Today's screen time of an account, as a caption and a gauge (0 to 1),
/// and past the limit with only a warning, by how much ("25 min over")
pub(super) fn today(account: &Account, now: Option<&Now>) -> (String, Option<f32>, Option<String>) {
    let Some(rules) = &account.rules else {
        return (tr("No limits").to_owned(), None, None);
    };
    let Some(now) = now else {
        return (String::new(), None, None);
    };
    let used = account.usage.used_today(now);
    let verdict = parental_rules::verdict(rules, used, &account.extra, now);
    match verdict.allowed_today {
        Some(allowed) => (
            tr("Today: {} of {}")
                .replacen("{}", &duration(used), 1)
                .replacen("{}", &duration(allowed), 1),
            Some(if allowed == 0 {
                1.0
            } else {
                (used as f32 / allowed as f32).min(1.0)
            }),
            verdict
                .over
                .then(|| fill(tr("{} over"), &duration(used.saturating_sub(allowed)))),
        ),
        None if rules.bedtime_enabled || rules.web_filter => {
            (fill(tr("Today: {}"), &duration(used)), None, None)
        }
        None => (tr("No limits").to_owned(), None, None),
    }
}

/// A row of a title in semibold and its control, without a caption
pub(super) fn titled<'a>(
    title: &'a str,
    control: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    settings::item_row(vec![
        style::row_title(title).width(Length::Fill).into(),
        control.into(),
    ])
    .spacing(theme::spacing().space_s)
    .into()
}

/// Time past the limit, as wide as its text (`style::over_color`)
pub(super) fn over_word<'a>(caption: String) -> Element<'a, Message> {
    style::caption(caption)
        .class(theme::Text::Custom(|theme| {
            cosmic::iced::widget::text::Style {
                color: Some(style::over_color(theme).into()),
                ..Default::default()
            }
        }))
        .into()
}

impl App {
    /// A time setting of `owner`'s rules: - and + by 15 minutes, and the
    /// value itself can be typed in (days picked with different times: an
    /// empty field that says so). Under it, the room for what to type
    /// instead of a time that could not be read: the row does not grow
    /// when it shows.
    pub(super) fn time_field<'a>(
        &'a self,
        owner: &str,
        rules: &Rules,
        field: Field,
    ) -> Element<'a, Message> {
        let (varies, shown) = match (&self.editing, field.shown(rules)) {
            (Some((editing, typed)), _) if *editing == field => ("", typed.clone()),
            (_, Some(value)) => ("", field.show(value)),
            (_, None) => (tr("Varies"), String::new()),
        };
        let wrong = self
            .wrong
            .as_ref()
            .filter(|(child, wrong, _)| child == owner && *wrong == field)
            .map(|(_, _, instead)| instead.clone());
        // A visible field, so that it shows it can be typed in
        let mut typed = style::text_field(varies, shown)
            .select_on_focus(true)
            .on_input(move |typed| Message::Edit(field, typed))
            .on_submit(|_| Message::Commit)
            .on_unfocus(Message::Commit)
            .width(Length::Fixed(128.0));
        if wrong.is_some() {
            typed = typed.error("");
        }
        let step = |icon: &'static str, name: &'static str, more: bool| {
            let button = widget::button::icon(widget::icon::from_name(icon))
                .name(name)
                .on_press(Message::Step(field, more));
            sterenn_apps::tip::above(button, name)
        };
        widget::column::with_capacity(2)
            .spacing(2)
            .push(stepper(
                step("list-remove-symbolic", tr("Less time"), false),
                typed,
                step("list-add-symbolic", tr("More time"), true),
            ))
            .push(error_room(wrong))
            .into()
    }

    pub(super) fn child(&self, user: &str) -> Element<'_, Message> {
        let space_s = theme::spacing().space_s;
        let space_m = theme::spacing().space_m;
        let Some(account) = self.account(user) else {
            return self.frame(
                app_icon(),
                self.once_read(user.to_owned()),
                None,
                widget::column::with_capacity(0).into(),
            );
        };
        let rules = account.rules.clone().unwrap_or_else(Rules::none);
        let toggle = |on: bool, change: fn(&mut Rules, bool)| {
            let rules = rules.clone();
            widget::toggler(on).on_toggle(move |value| {
                let mut rules = rules.clone();
                change(&mut rules, value);
                Message::Rules(rules)
            })
        };
        // The same change from the whole row (style::switch_row)
        let flip = |on: bool, change: fn(&mut Rules, bool)| {
            let mut rules = rules.clone();
            change(&mut rules, !on);
            Some(Message::Rules(rules))
        };
        let minutes_button = |field: Field| self.time_field(user, &rules, field);

        let mut screen = settings::section().add(style::switch_row(
            settings::item_row(vec![
                two_lines(
                    tr("Limit screen time"),
                    tr("Warnings 10, 5 and 1 minute before the end.").to_owned(),
                ),
                toggle(rules.limit_enabled, |r, v| r.limit_enabled = v).into(),
            ])
            .spacing(space_s),
            tr("Limit screen time"),
            flip(rules.limit_enabled, |r, v| r.limit_enabled = v),
        ));
        if rules.limit_enabled {
            // The days, each with its screen time. The days picked are set
            // under them
            let tiles = (1..=7).map(|weekday| {
                let time = short_duration(rules.limits[weekday as usize - 1]);
                widget::column::with_capacity(2)
                    .push(style::dim_caption(parental_history::weekday_short(weekday)))
                    .push(style::row_title(time.clone()).wrapping(Wrapping::None))
                    .align_x(Alignment::Center)
                    .width(Length::Fill)
                    .apply(widget::button::custom)
                    .name(format!("{}, {time}", weekday_name(weekday)))
                    .class(day_style(self.days.has(weekday), false))
                    .padding([6, 2])
                    .width(Length::Fill)
                    .on_press(Message::Day(weekday))
                    .into()
            });
            // Several days at once, without the keyboard, as high as the
            // buttons (32 pixels)
            let groups = [
                ("School days", Days::WEEKDAYS),
                ("Weekend", Days::WEEKEND),
                ("All week", Days::ALL),
            ]
            .map(|(label, days)| {
                widget::button::custom(text::body(tr(label)).wrapping(Wrapping::None))
                    .name(tr(label))
                    .class(day_style(self.days == days, true))
                    .padding([5.5, 12.0])
                    .on_press(Message::Days(days))
                    .into()
            });
            screen = screen
                .add(settings::item_row(vec![
                    widget::row::with_children(tiles)
                        .spacing(theme::spacing().space_xxs)
                        .into(),
                ]))
                .add(
                    settings::item_row(vec![
                        widget::column::with_capacity(2)
                            .spacing(theme::spacing().space_xxxs)
                            .push(style::row_title(fill(
                                tr("Screen time: {}"),
                                &mid_sentence(days_title(self.days)),
                            )))
                            // (on two rows in a narrow window)
                            .push(
                                widget::flex_row(Vec::from(groups))
                                    .row_spacing(theme::spacing().space_xxs)
                                    .column_spacing(theme::spacing().space_xxs)
                                    .width(Length::Fill),
                            )
                            .width(Length::Fill)
                            .into(),
                        minutes_button(Field::Limit(self.days)),
                    ])
                    .spacing(space_s),
                );
        }

        // Bedtime, on a tab of its own (the tab names it)
        let mut bedtime = settings::section().add(style::switch_row(
            settings::item_row(vec![
                two_lines(
                    tr("No computer at night"),
                    tr("The session closes during these hours.").to_owned(),
                ),
                toggle(rules.bedtime_enabled, |r, v| r.bedtime_enabled = v).into(),
            ])
            .spacing(space_s),
            tr("No computer at night"),
            flip(rules.bedtime_enabled, |r, v| r.bedtime_enabled = v),
        ));
        if rules.bedtime_enabled {
            let start = |title: &str, caption: &str, field: Field| {
                settings::item_row(vec![
                    two_lines(title, caption.to_owned()),
                    minutes_button(field),
                ])
                .spacing(space_s)
            };
            bedtime = bedtime
                .add(start(
                    tr("School nights"),
                    tr("Sunday to Thursday"),
                    Field::BedtimeStart,
                ))
                .add(start(
                    tr("Friday and Saturday"),
                    tr("No school the next day"),
                    Field::BedtimeStartWeekend,
                ))
                .add(
                    settings::item_row(vec![
                        // In line with the field, above the room under it
                        widget::column::with_capacity(2)
                            .push(style::row_title(tr("Until the morning, at")))
                            .push(widget::space::vertical().height(ERROR_ROOM))
                            .width(Length::Fill)
                            .into(),
                        minutes_button(Field::BedtimeEnd),
                    ])
                    .spacing(space_s),
                );
        }

        // The lists of sites, each on a page of its own
        let modify = |list: SiteList| {
            widget::button::standard(tr("Change…"))
                .on_press(Message::OpenSites(account.user.clone(), list))
                .into()
        };
        let internet = settings::section()
            .add(style::switch_row(
                settings::item_row(vec![
                    widget::column::with_capacity(2)
                        .spacing(2)
                        .push(
                            widget::row::with_capacity(2)
                                .spacing(space_s)
                                .align_y(Alignment::Center)
                                .push(style::row_title(tr("Block unsuitable websites")))
                                .push(pill("Recommended", true)),
                        )
                        .push(
                            style::dim_caption(tr("Adult content and malicious sites."))
                                .wrapping(Wrapping::Word),
                        )
                        .width(Length::Fill)
                        .into(),
                    toggle(rules.web_filter, |r, v| r.web_filter = v).into(),
                ])
                .spacing(space_s),
                tr("Block unsuitable websites"),
                flip(rules.web_filter, |r, v| r.web_filter = v),
            ))
            // The social networks, the sites the parent blocked and the
            // filter's exceptions: only while everything else opens (with "Only
            // allowed sites", the list decides)
            .add_maybe((!rules.only_allowed).then(|| {
                style::switch_row(
                    settings::item_row(vec![
                        two_lines(
                            tr("Block social networks"),
                            tr("TikTok, Instagram, Snapchat, Discord…").to_owned(),
                        ),
                        toggle(rules.block_social, |r, v| r.block_social = v).into(),
                    ])
                    .spacing(space_s),
                    tr("Block social networks"),
                    flip(rules.block_social, |r, v| r.block_social = v),
                )
            }))
            // Without a filter, a VPN goes around nothing
            .add_maybe((rules.filters_web() && !rules.only_allowed).then(|| {
                let title = tr("Block browser VPNs");
                style::switch_row(
                    settings::item_row(vec![
                        if rules.browser_vpns {
                            two_lines_warned(
                                title,
                                tr("Off: a VPN gets around the web filter.").to_owned(),
                            )
                        } else {
                            two_lines(
                                title,
                                tr("Built-in VPN and VPN extensions. Other extensions stay allowed.")
                                    .to_owned(),
                            )
                        },
                        toggle(!rules.browser_vpns, |r, v| r.browser_vpns = !v).into(),
                    ])
                    .spacing(space_s),
                    title,
                    flip(!rules.browser_vpns, |r, v| r.browser_vpns = !v),
                )
            }))
            .add_maybe((!rules.only_allowed).then(|| {
                settings::item_row(vec![
                    two_lines(tr("Other blocked sites"), blocked_caption(&rules)),
                    modify(SiteList::Blocked),
                ])
                .spacing(space_s)
            }))
            .add_maybe((rules.web_filter && !rules.only_allowed).then(|| {
                settings::item_row(vec![
                    two_lines(tr("Filter exceptions"), exceptions_caption(&rules)),
                    modify(SiteList::Exceptions),
                ])
                .spacing(space_s)
            }))
            // What Downloads may do besides files: the videos of web pages and
            // torrents, off until a parent allows them (parental_downloads.rs)
            .add(self.downloads_row(account, &rules));
        // Only the sites of a list, with the list under it
        let youngest = settings::section()
            .title(tr("For the youngest"))
            .add(style::switch_row(
                settings::item_row(vec![
                    two_lines(
                        tr("Only allowed sites"),
                        tr("Online games and video calls do not work.").to_owned(),
                    ),
                    toggle(rules.only_allowed, |r, v| r.only_allowed = v).into(),
                ])
                .spacing(space_s),
                tr("Only allowed sites"),
                flip(rules.only_allowed, |r, v| r.only_allowed = v),
            ))
            .add_maybe(rules.only_allowed.then(|| {
                settings::item_row(vec![
                    two_lines(tr("Allowed sites"), allowed_caption(&rules, &account.name)),
                    modify(SiteList::Allowed),
                ])
                .spacing(space_s)
            }));

        // One tab at a time, so that the page fits without scrolling. Five
        // tabs: hardly any room kept on their sides, and short names (the
        // tests check each fits with the mark of the tab shown)
        let tabs = widget::segmented_control::horizontal(&self.tabs)
            .style(style::tabs())
            .button_padding([2, 0, 2, 0])
            .on_activate(Message::Tab)
            .width(Length::Fill);
        let mut content = widget::column::with_capacity(3).spacing(space_m).push(tabs);
        content = match self.tabs.active_data::<Tab>().copied().unwrap_or(Tab::Time) {
            Tab::Time => content.push(screen).push_maybe(
                rules
                    .limit_enabled
                    .then(|| self.school_section(account, &rules)),
            ),
            Tab::Bedtime => content.push(bedtime),
            Tab::Apps => content
                .push(self.apps_section(account, &rules))
                .push(account_section(account, &rules)),
            Tab::Internet => content.push(internet).push(youngest),
            Tab::History => content.push(self.history(account, &rules)),
        };
        // Past the limit with only a warning: "· 25 min over" in the
        // warning color, as on the first page
        let (caption, _, over) = today(account, self.now.as_ref());
        let under = widget::row::with_capacity(2)
            .push(style::dim_caption(caption))
            .push_maybe(over.map(|over| over_word(format!(" · {over}"))));
        self.frame_with(
            avatar(account, 64),
            account.name.clone(),
            vec![under.into()],
            self.header_actions(account),
            content.into(),
        )
    }
}
