// Parental controls: what the parent's window shows (App::view's pages and
// the widgets they are made of). The History tab is parental_history.rs, the
// applications parental_apps_page.rs and parental_school.rs, the lists of sites
// parental_site_lists.rs, the "more time" window parental_more_time.rs.

use super::*;

impl App {
    /// The page around a content: the way up (App::up), its header (a
    /// picture, the title and a caption), then the content; it scrolls only
    /// when the window is made smaller than its default size
    pub(super) fn frame<'a>(
        &'a self,
        picture: Element<'a, Message>,
        title: String,
        caption: Option<String>,
        content: Element<'a, Message>,
    ) -> Element<'a, Message> {
        self.frame_with(picture, title, caption, None, content)
    }

    /// The same, with a button at the end of the header
    pub(super) fn frame_with<'a>(
        &'a self,
        picture: Element<'a, Message>,
        title: String,
        caption: Option<String>,
        action: Option<Element<'a, Message>>,
        content: Element<'a, Message>,
    ) -> Element<'a, Message> {
        let cosmic_theme::Spacing {
            space_xxs,
            space_m,
            space_l,
            ..
        } = theme::spacing();
        let caption =
            caption.map(|caption| style::dim_caption(caption).wrapping(Wrapping::Word).into());
        let header = style::page_header_with(picture, title, caption.into_iter().collect(), action);
        // (the way up has its own padding; without it, the same space)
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
    /// to the child's page, from a child's page or the check-up to the
    /// first page. Not on the first page, nor on the forms (their Cancel)
    fn up(&self) -> Option<Element<'_, Message>> {
        if self.locked() {
            return None;
        }
        let parent = match &self.page {
            Page::Apps(user) | Page::SchoolApps(user) | Page::Sites(user, _) => self
                .account(user)
                .map_or(user.clone(), |account| account.name.clone()),
            Page::Child(_) | Page::Checkup => tr(self.first_title()).to_owned(),
            _ => return None,
        };
        Some(style::up_link(parent, Some(Message::Back)))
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
pub(super) fn faces() -> (Vec<(PathBuf, widget::image::Handle)>, Task<Message>) {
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
            tokio::task::spawn_blocking(move || {
                style::round_pictures(faces, 2 * u32::from(style::PICTURE))
            })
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

/// What a child's blocked sites are: "Social networks and 2 other sites"
fn blocked_caption(rules: &Rules) -> String {
    let count = rules.blocked_sites.len();
    match (rules.block_social, count) {
        (true, 0) => tr("Social networks").to_owned(),
        (true, 1) => tr("Social networks and one other site").to_owned(),
        (true, _) => fill(tr("Social networks and {} other sites"), &count.to_string()),
        (false, 0) => tr("None").to_owned(),
        (false, 1) => tr("One site").to_owned(),
        (false, _) => fill(tr("{} sites"), &count.to_string()),
    }
}

/// What a child's exceptions to the family filter are: the sites that open
/// even if it blocks them
fn exceptions_caption(rules: &Rules) -> String {
    match rules.exception_sites.len() {
        0 => tr("None. For a site the filter blocks by mistake.").to_owned(),
        1 => tr("One site, even if the filter blocks it").to_owned(),
        count => fill(
            tr("{} sites, even if the filter blocks them"),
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

/// The rules a new child account gets, in a sentence
fn starting_rules() -> String {
    let rules = Rules::default();
    tr("{weekdays} a day ({weekend} at the weekend), no computer from {start} to {end} ({late} on Friday and Saturday), unsuitable websites blocked, only the usual applications. Everything can be changed afterwards.")
        .replace("{weekdays}", &duration(u64::from(rules.limits[0]) * 60))
        .replace("{weekend}", &duration(u64::from(rules.limits[5]) * 60))
        .replace("{start}", &parental_rules::clock(rules.bedtime_start))
        .replace("{end}", &parental_rules::clock(rules.bedtime_end))
        .replace("{late}", &parental_rules::clock(rules.bedtime_start_weekend))
}

/// "Monday" ... "Sunday" (1 to 7), translated
fn weekday_name(weekday: u32) -> &'static str {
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

/// A day's tile, or the round button of several days at once: the colors
/// of a standard button, seen in the light theme too; what is picked is
/// outlined in the accent color
fn day_style(picked: bool, round: bool) -> theme::Button {
    fn style(
        (picked, round): (bool, bool),
        theme: &cosmic::Theme,
        hover: bool,
        focused: bool,
    ) -> widget::button::Style {
        let cosmic = theme.cosmic();
        let mut style = widget::button::Style::new();
        style.background = Some(cosmic::iced::Background::Color(
            if hover {
                cosmic.button.hover
            } else {
                cosmic.button.base
            }
            .into(),
        ));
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

/// The Family folder that the accounts share (family_folder.rs): whether
/// the child may add and change files there, or only open them. A change
/// counts from the child's next login.
fn family_section<'a>(account: &Account, rules: &Rules) -> Element<'a, Message> {
    settings::section()
        .add(style::switch_row(
            settings::item_row(vec![
                widget::icon::from_name("folder-family").size(32).into(),
                two_lines(
                    tr("Family folder"),
                    tr("{name} can add and change files there. Off: {name} can only open them.")
                        .replace("{name}", &account.name),
                ),
                widget::toggler(rules.family_folder)
                    .on_toggle(Message::FamilyFolder)
                    .into(),
            ])
            .spacing(theme::spacing().space_s),
            tr("Family folder"),
            Some(Message::FamilyFolder(!rules.family_folder)),
        ))
        .into()
}

/// A warning in a row: the caption in the theme's warning color
pub(super) fn warning_caption<'a>(caption: String) -> Element<'a, Message> {
    text::caption(caption)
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
    text::caption(label)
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

/// A value between a - and a + button. A focused button's ring is drawn
/// 3 px outside it and a focused field's 2 px outside it: the gap keeps
/// each ring clear of its neighbour.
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
fn titled<'a>(title: &'a str, control: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    settings::item_row(vec![
        style::row_title(title).width(Length::Fill).into(),
        control.into(),
    ])
    .spacing(theme::spacing().space_s)
    .into()
}

/// A caption in the warning color, as wide as its text
fn warning_word<'a>(caption: String) -> Element<'a, Message> {
    text::caption(caption)
        .class(theme::Text::Custom(|theme| {
            cosmic::iced::widget::text::Style {
                color: Some(theme.cosmic().warning_color().into()),
                ..Default::default()
            }
        }))
        .into()
}

impl App {
    pub(super) fn home<'a>(&'a self) -> Element<'a, Message> {
        let space_s = theme::spacing().space_s;
        let space_m = theme::spacing().space_m;
        let mut content = widget::column::with_capacity(4).spacing(space_m);
        // The parental code in the header: the page does not grow. No
        // caption, as on the first page of Tools: a family of five fits
        // without scrolling in every language
        let framed = |content: Element<'a, Message>| {
            self.frame_with(
                app_icon(),
                tr("Parental controls").to_owned(),
                None,
                Some(self.code_button()),
                content,
            )
        };
        // Until the accounts are read: the header only, so that the rows
        // come together (the children's would push the others down)
        if !self.accounts_read {
            return framed(content.into());
        }

        // A child's account: no administrator rights, and rules (a standard
        // account without rules may be an adult's: it is in "Other accounts")
        let children: Vec<&Account> = self
            .accounts
            .iter()
            .filter(|a| !a.admin && a.rules.is_some())
            .collect();
        // What to check first, at the top, as in Tools
        content = content.push(self.checkup_status());
        let mut section = settings::section().title(tr("Child accounts"));
        for account in children {
            let (caption, gauge, over) = today(account, self.now.as_ref());
            // Past the limit with only a warning: "· 25 min over" after the
            // time, and the bar, in the warning color
            let mut line = widget::row::with_capacity(2).push(style::dim_caption(caption.clone()));
            if let Some(over) = &over {
                line = line.push(warning_word(format!(" · {over}")));
            }
            let mut lines = widget::column::with_capacity(3)
                .spacing(2)
                .push(style::row_title(account.name.clone()))
                .push(line)
                .width(Length::Fill);
            if let Some(gauge) = gauge {
                let mut bar = widget::progress_bar::determinate_linear(gauge)
                    .width(Length::Fill)
                    .girth(6);
                if over.is_some() {
                    bar = bar.bar_color(theme::active().cosmic().warning_color());
                }
                lines = lines
                    .push(widget::space::vertical().height(4))
                    .push(bar)
                    .push(widget::space::vertical().height(2));
            }
            let state = self.state_line(account);
            if let Some(state) = &state {
                lines = lines.push(style::dim_caption(state.clone()));
            }
            let caption = match over {
                Some(over) => format!("{caption} · {over}"),
                None => caption,
            };
            let caption = match state {
                Some(state) => format!("{caption}. {state}"),
                None => caption,
            };
            section = section.add(
                widget::button::custom(
                    settings::item_row(vec![
                        avatar(account, 40),
                        lines.into(),
                        widget::icon::from_name("go-next-symbolic").size(16).into(),
                    ])
                    .spacing(space_s),
                )
                .class(theme::Button::MenuItem)
                .padding(0)
                .width(Length::Fill)
                .name(account.name.clone())
                .description(caption)
                .on_press(Message::Open(account.user.clone())),
            );
        }
        section = section.add(
            settings::item_row(vec![
                two_lines(
                    tr("Add a child account"),
                    tr("An account without administrator rights, ready in one click").to_owned(),
                ),
                widget::button::suggested(tr("Add…"))
                    .on_press(Message::ShowAdd)
                    .into(),
            ])
            .spacing(space_s),
        );
        content = content.push(section);

        let others: Vec<&Account> = self
            .accounts
            .iter()
            .filter(|a| a.admin || a.rules.is_none())
            .collect();
        if !others.is_empty() {
            let mut section = settings::section().title(tr("Other accounts"));
            for account in others {
                let mut row = vec![
                    avatar(account, 40),
                    two_lines(
                        account.name.clone(),
                        tr(if account.admin {
                            "Administrator · no limits"
                        } else {
                            "Standard account · no limits"
                        })
                        .to_owned(),
                    ),
                ];
                if !account.admin {
                    // Its page: the rules are saved at the first change
                    row.push(
                        widget::button::standard(tr("Set limits"))
                            .on_press(Message::Open(account.user.clone()))
                            .into(),
                    );
                }
                section = section.add(settings::item_row(row).spacing(space_s));
            }
            content = content.push(section);
        }
        framed(content.into())
    }

    /// A child's protection at a glance: the web, the applications, tonight's
    /// bedtime ("Web filter on · 12 apps allowed · Bedtime 20:30")
    fn state_line(&self, account: &Account) -> Option<String> {
        let rules = account.rules.as_ref()?;
        if !(rules.limit_enabled
            || rules.bedtime_enabled
            || rules.filters_web()
            || rules.apps_enabled)
        {
            return None;
        }
        let mut parts = vec![if rules.only_allowed {
            tr("Only allowed sites").to_owned()
        } else if rules.web_filter {
            tr("Web filter on").to_owned()
        } else {
            tr("Web filter off").to_owned()
        }];
        parts.push(if rules.apps_enabled {
            let allowed = match &self.apps {
                Some(apps) => apps
                    .iter()
                    .filter(|app| rules.allowed_apps.contains(&app.id))
                    .count(),
                None => rules.allowed_apps.len(),
            };
            match allowed {
                1 => tr("1 app allowed").to_owned(),
                count => fill(tr("{} apps allowed"), &count.to_string()),
            }
        } else {
            tr("Every app").to_owned()
        });
        if rules.bedtime_enabled
            && let Some(now) = &self.now
        {
            parts.push(fill(
                tr("Bedtime {}"),
                &parental_rules::clock(rules.bedtime_start_on(now.weekday)),
            ));
        }
        Some(parts.join(" · "))
    }

    pub(super) fn child(&self, user: &str) -> Element<'_, Message> {
        let space_s = theme::spacing().space_s;
        let space_m = theme::spacing().space_m;
        let Some(account) = self.account(user) else {
            return self.frame(
                app_icon(),
                user.to_owned(),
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
        // - and + by 15 minutes, and the value itself can be typed in
        // (days picked with different times: an empty field that says so)
        let minutes_button = |field: Field| -> Element<'_, Message> {
            let (varies, shown) = match (&self.editing, field.shown(&rules)) {
                (Some((editing, typed)), _) if *editing == field => ("", typed.clone()),
                (_, Some(value)) => ("", field.show(value)),
                (_, None) => (tr("Varies"), String::new()),
            };
            stepper(
                widget::button::icon(widget::icon::from_name("list-remove-symbolic"))
                    .name(tr("Less time"))
                    .tooltip(tr("Less time"))
                    .on_press(Message::Step(field, false)),
                // A visible field, so that it shows it can be typed in
                style::text_field(varies, shown)
                    .select_on_focus(true)
                    .on_input(move |typed| Message::Edit(field, typed))
                    .on_submit(|_| Message::Commit)
                    .on_unfocus(Message::Commit)
                    .width(Length::Fixed(128.0)),
                widget::button::icon(widget::icon::from_name("list-add-symbolic"))
                    .name(tr("More time"))
                    .tooltip(tr("More time"))
                    .on_press(Message::Step(field, true)),
            )
        };

        // What to type instead, under a time that could not be read
        let wrong = |field: Field| {
            self.wrong
                .as_ref()
                .filter(|(child, wrong, _)| *child == user && *wrong == field)
                .map(|(_, _, instead)| instead.as_str())
        };

        let mut screen = settings::section().add(style::switch_row(
            settings::item_row(vec![
                two_lines(
                    tr("Limit screen time"),
                    tr("Only time in front of the screen counts. Warnings 10, 5 and 1 minute before the end.").to_owned(),
                ),
                toggle(rules.limit_enabled, |r, v| r.limit_enabled = v).into(),
            ])
            .spacing(space_s),
            tr("Limit screen time"),
            flip(rules.limit_enabled, |r, v| r.limit_enabled = v),
        ));
        if rules.limit_enabled {
            // The days, each with its screen time; the days picked are set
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
                .add(style::with_field_error(
                    settings::item_row(vec![
                        widget::column::with_capacity(2)
                            .spacing(theme::spacing().space_xxxs)
                            .push(style::row_title(days_title(self.days)))
                            .push(
                                widget::row::with_children(groups)
                                    .spacing(theme::spacing().space_xxs),
                            )
                            .width(Length::Fill)
                            .into(),
                        minutes_button(Field::Limit(self.days)),
                    ])
                    .spacing(space_s),
                    wrong(Field::Limit(self.days)),
                ));
        }

        // Bedtime, on a tab of its own (the tab names it)
        let mut bedtime = settings::section().add(style::switch_row(
            settings::item_row(vec![
                two_lines(
                    tr("No computer at night"),
                    tr("The session closes and logging in is refused during these hours.")
                        .to_owned(),
                ),
                toggle(rules.bedtime_enabled, |r, v| r.bedtime_enabled = v).into(),
            ])
            .spacing(space_s),
            tr("No computer at night"),
            flip(rules.bedtime_enabled, |r, v| r.bedtime_enabled = v),
        ));
        if rules.bedtime_enabled {
            let start = |title: &str, caption: &str, field: Field| {
                style::with_field_error(
                    settings::item_row(vec![
                        two_lines(title, caption.to_owned()),
                        minutes_button(field),
                    ])
                    .spacing(space_s),
                    wrong(field),
                )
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
                .add(style::with_field_error(
                    titled(
                        tr("Until the morning, at"),
                        minutes_button(Field::BedtimeEnd),
                    ),
                    wrong(Field::BedtimeEnd),
                ));
        }

        // The lists of sites, each on a page of its own
        let modify = |list: SiteList| {
            widget::button::standard(tr("Change…"))
                .on_press(Message::OpenSites(account.user.clone(), list))
                .into()
        };
        let internet = settings::section().add(style::switch_row(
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
                        style::dim_caption(tr("Adult content, gambling and malicious sites, in every browser. Safe search is forced. Uses the CleanBrowsing family filter."))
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
        // The filter's exceptions, under it: only while it decides what
        // opens (with "Only allowed sites", the list does)
        .add_maybe((rules.web_filter && !rules.only_allowed).then(|| {
            settings::item_row(vec![
                two_lines(tr("Filter exceptions"), exceptions_caption(&rules)),
                modify(SiteList::Exceptions),
            ])
            .spacing(space_s)
        }))
        .add(style::switch_row(
            settings::item_row(vec![
                two_lines(
                    tr("Only allowed sites"),
                    fill(
                        tr("For the youngest: {} only opens the sites of your list. Online games, video calls and VPNs do not work."),
                        &account.name,
                    ),
                ),
                toggle(rules.only_allowed, |r, v| r.only_allowed = v).into(),
            ])
            .spacing(space_s),
            tr("Only allowed sites"),
            flip(rules.only_allowed, |r, v| r.only_allowed = v),
        ));
        // One list, after the way Internet works: everything opens but the
        // blocked sites, or only the allowed ones (with "Only allowed sites")
        let chosen = settings::section().title(tr("Chosen sites")).add(
            if rules.only_allowed {
                settings::item_row(vec![
                    two_lines(tr("Allowed sites"), allowed_caption(&rules, &account.name)),
                    modify(SiteList::Allowed),
                ])
            } else {
                settings::item_row(vec![
                    two_lines(tr("Blocked sites"), blocked_caption(&rules)),
                    modify(SiteList::Blocked),
                ])
            }
            .spacing(space_s),
        );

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
                .push(family_section(account, &rules)),
            Tab::Internet => content.push(internet).push(chosen),
            Tab::History => content.push(self.history(account, &rules)),
        };
        let (caption, _, over) = today(account, self.now.as_ref());
        let caption = match over {
            Some(over) => format!("{caption} · {over}"),
            None => caption,
        };
        self.frame_with(
            avatar(account, 44),
            account.name.clone(),
            Some(caption),
            self.header_actions(account),
            content.into(),
        )
    }

    pub(super) fn add(&self) -> Element<'_, Message> {
        let space_s = theme::spacing().space_s;
        let space_m = theme::spacing().space_m;
        // Once the applications are read: the usual ones are ticked for the
        // new account
        let ready = !self.name.trim().is_empty()
            && !self.password.is_empty()
            && !self.busy
            && self.apps.is_some();
        let create: Element<'_, Message> = if self.busy {
            widget::progress_bar::indeterminate_circular().into()
        } else {
            widget::button::suggested(tr("Create"))
                .on_press_maybe(ready.then_some(Message::Create))
                .into()
        };
        // The pictures, in two rows centered in their row, the one picked
        // outlined
        let pictures = style::picture_rows(
            self.faces
                .iter()
                .map(|(face, handle)| {
                    style::picture_button(
                        handle.clone(),
                        style::PICTURE,
                        self.face.as_ref() == Some(face),
                        // For screen readers: "Picture: rocket"
                        format!("{}: {}", tr("Picture"), style::image_name(face)),
                        Message::Face(face.clone()),
                    )
                })
                .collect(),
            style::PICTURE_GAP,
        );
        let content = widget::column::with_capacity(5)
            .spacing(space_m)
            .push(
                settings::section()
                    .add(titled(
                        tr("Name"),
                        style::text_field(tr("Name"), &self.name)
                            .on_input(Message::Name)
                            .width(Length::Fixed(280.0)),
                    ))
                    // What the name and password are for, said where they
                    // are typed
                    .add(
                        settings::item_row(vec![
                            two_lines(
                                tr("Password"),
                                tr("The child logs in with this name and password.").to_owned(),
                            ),
                            widget::secure_input(
                                tr("Password"),
                                &self.password,
                                Some(Message::TogglePassword),
                                self.password_hidden,
                            )
                            .on_input(Message::Password)
                            .on_submit(|_| Message::Create)
                            .width(Length::Fixed(280.0))
                            .into(),
                        ])
                        .spacing(space_s),
                    )
                    .add_maybe((!self.faces.is_empty()).then(|| {
                        widget::column::with_capacity(2)
                            .spacing(space_s)
                            .push(style::row_title(tr("Picture")))
                            .push(widget::container(pictures).center_x(Length::Fill))
                            .padding([space_s, 0])
                    })),
            )
            // What the account gets, so that a parent is not surprised that
            // an application does not open
            .push(
                settings::section()
                    .add(settings::item_row(vec![two_lines(
                        tr("To start with"),
                        starting_rules(),
                    )]))
                    .add(self.kids_row()),
            )
            .push(
                widget::row::with_capacity(2)
                    .spacing(space_s)
                    .push(widget::space::horizontal().width(Length::Fill))
                    .push(widget::button::standard(tr("Cancel")).on_press(Message::Back))
                    .push(create),
            );
        let picked = self
            .faces
            .iter()
            .find(|(face, _)| self.face.as_ref() == Some(face));
        let picture: Element<'_, Message> = match picked {
            Some((_, handle)) => widget::image(handle.clone()).width(44).height(44).into(),
            None => app_icon(),
        };
        self.frame(
            picture,
            tr("Add a child account").to_owned(),
            None,
            content.into(),
        )
    }
}
