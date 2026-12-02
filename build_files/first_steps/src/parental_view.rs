// Parental controls: what the parent's window shows (App::view's pages and
// the widgets they are made of). The History tab is parental_history.rs, the
// lists of sites parental_site_lists.rs, the "more time" window
// parental_more_time.rs.

use super::*;

/// The page around a content: its header (a picture, the title and a
/// caption), then the content; it scrolls only when the window is made
/// smaller than its default size. "Back" is in the header bar.
pub(super) fn frame<'a>(
    picture: Element<'a, Message>,
    title: String,
    caption: Option<String>,
    content: Element<'a, Message>,
) -> Element<'a, Message> {
    frame_with(picture, title, caption, None, content)
}

/// The same, with a button at the end of the header
pub(super) fn frame_with<'a>(
    picture: Element<'a, Message>,
    title: String,
    caption: Option<String>,
    action: Option<Element<'a, Message>>,
    content: Element<'a, Message>,
) -> Element<'a, Message> {
    let cosmic_theme::Spacing {
        space_xxs,
        space_s,
        space_m,
        space_l,
        ..
    } = theme::spacing();
    let header = widget::row::with_capacity(2)
        .spacing(space_s)
        .align_y(Alignment::Center)
        .push(style::page_header(picture, title, caption))
        .push_maybe(action);
    widget::column::with_capacity(5)
        .push(widget::space::vertical().height(space_xxs))
        .push(header)
        .push(widget::space::vertical().height(space_m))
        .push(content)
        .push(widget::space::vertical().height(space_l))
        .max_width(640.0)
        .width(640.0)
        .apply(widget::container)
        .center_x(Length::Fill)
        .apply(widget::scrollable)
        .into()
}

/// The app's icon, at the size of a page header's picture
pub(super) fn app_icon<'a>() -> Element<'a, Message> {
    widget::icon::from_name(ICON).size(44).into()
}

/// Sterenn OS's profile pictures, to pick one for a new child account, cut
/// as rounded squares (the links, such as COSMIC's default picture, are not listed
/// twice)
pub(super) fn faces() -> Vec<(PathBuf, widget::image::Handle)> {
    let mut faces: Vec<PathBuf> = std::fs::read_dir(FACES)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "png"))
        .collect();
    faces.sort();
    faces
        .into_iter()
        .filter_map(|face| {
            let handle = style::rounded_picture(&face, 72)?;
            Some((face, handle))
        })
        .collect()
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
    tr("{weekdays} a day ({weekend} at the weekend), no computer from {start} to {end}, unsuitable websites blocked, only the usual applications. Everything can be changed afterwards.")
        .replace("{weekdays}", &duration(u64::from(rules.weekdays) * 60))
        .replace("{weekend}", &duration(u64::from(rules.weekend) * 60))
        .replace("{start}", &parental_rules::clock(rules.bedtime_start))
        .replace("{end}", &parental_rules::clock(rules.bedtime_end))
}

/// The Family folder that the accounts share (family_folder.rs): whether
/// the child may add and change files there, or only open them. A change
/// counts from the child's next login.
fn family_section<'a>(account: &Account, rules: &Rules) -> Element<'a, Message> {
    settings::section()
        .add(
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
        )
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

/// Today's screen time of an account, as a caption and a gauge (0 to 1)
pub(super) fn today(account: &Account) -> (String, Option<f32>) {
    let Some(rules) = &account.rules else {
        return (tr("No limits").to_owned(), None);
    };
    let Some(now) = Now::read() else {
        return (String::new(), None);
    };
    let used = account.usage.used_today(&now);
    let verdict = parental_rules::verdict(rules, used, &account.extra, &now);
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
        ),
        None if rules.bedtime_enabled || rules.web_filter => {
            (fill(tr("Today: {}"), &duration(used)), None)
        }
        None => (tr("No limits").to_owned(), None),
    }
}

impl App {
    pub(super) fn home(&self) -> Element<'_, Message> {
        let space_s = theme::spacing().space_s;
        let space_m = theme::spacing().space_m;
        let mut content = widget::column::with_capacity(4).spacing(space_m);
        fn framed(content: Element<'_, Message>) -> Element<'_, Message> {
            frame(
                app_icon(),
                tr("Parental controls").to_owned(),
                Some(
                    tr("Choose how long and when your children can use this computer.").to_owned(),
                ),
                content,
            )
        }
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
        let mut section = settings::section().title(tr("Child accounts"));
        for account in children {
            let (caption, gauge) = today(account);
            let mut lines = widget::column::with_capacity(3)
                .spacing(2)
                .push(style::row_title(account.name.clone()))
                .push(style::dim_caption(caption.clone()))
                .width(Length::Fill);
            if let Some(gauge) = gauge {
                lines = lines.push(widget::space::vertical().height(4)).push(
                    widget::progress_bar::determinate_linear(gauge)
                        .width(Length::Fill)
                        .girth(6),
                );
            }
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
                        widget::button::standard(tr("This is a child"))
                            .on_press(Message::Open(account.user.clone()))
                            .into(),
                    );
                }
                section = section.add(settings::item_row(row).spacing(space_s));
            }
            content = content.push(section);
        }
        content = content.push(
            style::dim_caption(tr(
                "Only a parent (an administrator account) can change these settings.",
            ))
            .align_x(Alignment::Center)
            .width(Length::Fill),
        );
        framed(content.into())
    }

    pub(super) fn child(&self, user: &str) -> Element<'_, Message> {
        let space_s = theme::spacing().space_s;
        let space_m = theme::spacing().space_m;
        let Some(account) = self.account(user) else {
            return frame(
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
        // - and + by 15 minutes, and the value itself can be typed in
        let minutes_button = |field: Field| -> Element<'_, Message> {
            let shown = match &self.editing {
                Some((editing, typed)) if *editing == field => typed.clone(),
                _ => field.show(field.get(&rules)),
            };
            stepper(
                widget::button::icon(widget::icon::from_name("list-remove-symbolic"))
                    .name(tr("Less time"))
                    .tooltip(tr("Less time"))
                    .on_press(Message::Step(field, false)),
                // A visible field, so that it shows it can be typed in
                widget::text_input("", shown)
                    .select_on_focus(true)
                    .on_input(move |typed| Message::Edit(field, typed))
                    .on_submit(|_| Message::Commit)
                    .on_unfocus(Message::Commit)
                    .width(Length::Fixed(96.0)),
                widget::button::icon(widget::icon::from_name("list-add-symbolic"))
                    .name(tr("More time"))
                    .tooltip(tr("More time"))
                    .on_press(Message::Step(field, true)),
            )
        };

        let mut screen = settings::section().title(tr("Screen time")).add(
            settings::item_row(vec![
                two_lines(
                    tr("Limit screen time"),
                    tr("Only time in front of the screen counts. Warnings 10, 5 and 1 minutes before the end.").to_owned(),
                ),
                toggle(rules.limit_enabled, |r, v| r.limit_enabled = v).into(),
            ])
            .spacing(space_s),
        );
        if rules.limit_enabled {
            screen = screen
                .add(settings::item(
                    tr("Monday to Friday"),
                    minutes_button(Field::Weekdays),
                ))
                .add(settings::item(
                    tr("Saturday and Sunday"),
                    minutes_button(Field::Weekend),
                ));
        }

        let mut bedtime = settings::section().title(tr("Bedtime")).add(
            settings::item_row(vec![
                two_lines(
                    tr("No computer at night"),
                    tr("The session closes and logging in is refused during these hours.")
                        .to_owned(),
                ),
                toggle(rules.bedtime_enabled, |r, v| r.bedtime_enabled = v).into(),
            ])
            .spacing(space_s),
        );
        if rules.bedtime_enabled {
            bedtime = bedtime
                .add(settings::item(
                    tr("From"),
                    minutes_button(Field::BedtimeStart),
                ))
                .add(settings::item(tr("To"), minutes_button(Field::BedtimeEnd)));
        }

        // The lists of sites, each on a page of its own
        let modify = |list: SiteList| {
            widget::button::standard(tr("Modify…"))
                .on_press(Message::OpenSites(account.user.clone(), list))
                .into()
        };
        let internet = settings::section().title(tr("Internet")).add(
            settings::item_row(vec![
                widget::column::with_capacity(2)
                    .spacing(2)
                    .push(
                        widget::row::with_capacity(2)
                            .spacing(space_s)
                            .align_y(Alignment::Center)
                            .push(style::row_title(tr("Block unsuitable websites")))
                            .push(
                                text::caption(tr("Recommended"))
                                    .apply(widget::container)
                                    .padding([1, 8])
                                    .class(theme::Container::custom(|theme| {
                                        let cosmic = theme.cosmic();
                                        cosmic::iced::widget::container::Style {
                                            background: Some(cosmic::iced::Color::from(cosmic.accent_color()).into()),
                                            text_color: Some(cosmic::iced::Color::from(cosmic.accent.on)),
                                            border: cosmic::iced::Border {
                                                radius: 10.0.into(),
                                                ..Default::default()
                                            },
                                            ..Default::default()
                                        }
                                    })),
                            ),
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
        )
        // The filter's exceptions, under it: only while it decides what
        // opens (with "Only allowed sites", the list does)
        .add_maybe((rules.web_filter && !rules.only_allowed).then(|| {
            settings::item_row(vec![
                two_lines(tr("Filter exceptions"), exceptions_caption(&rules)),
                modify(SiteList::Exceptions),
            ])
            .spacing(space_s)
        }))
        .add(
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
        );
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

        // One tab at a time, so that the page fits without scrolling
        let tabs = widget::segmented_control::horizontal(&self.tabs)
            .on_activate(Message::Tab)
            .width(Length::Fill);
        let mut content = widget::column::with_capacity(3).spacing(space_m).push(tabs);
        content = match self.tabs.active_data::<Tab>().copied().unwrap_or(Tab::Time) {
            Tab::Time => content.push(screen).push(bedtime),
            Tab::Apps => content
                .push(self.apps_section(account, &rules))
                .push(family_section(account, &rules)),
            Tab::Internet => content.push(internet).push(chosen),
            Tab::History => content.push(self.history(account, &rules)),
        };
        let (caption, _) = today(account);
        frame_with(
            avatar(account, 52),
            account.name.clone(),
            Some(caption),
            self.remove_button(account),
            content.into(),
        )
    }

    /// The "Applications" section of a child's page
    pub(super) fn apps_section<'a>(
        &'a self,
        account: &Account,
        rules: &Rules,
    ) -> Element<'a, Message> {
        let space_s = theme::spacing().space_s;
        let mut section = settings::section().title(tr("Applications")).add(
            settings::item_row(vec![
                two_lines(
                    tr("Applications validated by a parent"),
                    fill(
                        tr("{} only uses the applications you ticked. Installing an application needs a parent's password."),
                        &account.name,
                    ),
                ),
                widget::toggler(rules.apps_enabled)
                    .on_toggle(Message::AppsEnabled)
                    .into(),
            ])
            .spacing(space_s),
        );
        if rules.apps_enabled {
            let caption = match &self.apps {
                Some(apps) => tr("{} of {}")
                    .replacen(
                        "{}",
                        &apps
                            .iter()
                            .filter(|a| rules.allowed_apps.contains(&a.id))
                            .count()
                            .to_string(),
                        1,
                    )
                    .replacen("{}", &apps.len().to_string(), 1),
                None => String::new(),
            };
            section = section
                .add(
                    settings::item_row(vec![
                        two_lines(tr("Allowed applications"), caption),
                        widget::button::standard(tr("Choose…"))
                            .on_press(Message::OpenApps(account.user.clone()))
                            .into(),
                    ])
                    .spacing(space_s),
                )
                .add_maybe((!self.allowed_terminals(rules).is_empty()).then(|| {
                    settings::item_row(vec![
                        warning_icon(),
                        two_lines(
                            tr("A terminal is allowed"),
                            fill(
                                tr("{} can run commands in it that the rules do not check."),
                                &account.name,
                            ),
                        ),
                        widget::button::standard(tr("Block it"))
                            .on_press(Message::BlockTerminals)
                            .into(),
                    ])
                    .spacing(space_s)
                }))
                .add(settings::item_row(vec![
                    style::dim_caption(tr("Downloaded programs (AppImages, executable files) and scripts do not run on this account."))
                        .wrapping(Wrapping::Word)
                        .width(Length::Fill)
                        .into(),
                ]));
        }
        section.into()
    }

    /// The applications a child may use, to tick
    pub(super) fn apps_page(&self, user: &str) -> Element<'_, Message> {
        let space_s = theme::spacing().space_s;
        let space_m = theme::spacing().space_m;
        let Some(account) = self.account(user) else {
            return frame(
                app_icon(),
                user.to_owned(),
                None,
                widget::column::with_capacity(0).into(),
            );
        };
        let rules = account.rules.clone().unwrap_or_else(Rules::none);
        let title = fill(tr("Applications of {}"), &account.name);
        let mut content = widget::column::with_capacity(4).spacing(space_m).push(
            widget::search_input(tr("Search for an application"), self.search.clone())
                .on_input(Message::Search)
                .on_clear(Message::Search(String::new()))
                .width(Length::Fill),
        );
        if self.apps.is_none() {
            return frame(avatar(account, 52), title, None, content.into());
        }
        let found = self.found_apps();
        // How many are allowed, or found; and both buttons for those
        let allowed_found = found
            .iter()
            .filter(|app| rules.allowed_apps.contains(&app.id))
            .count();
        let count = if self.search.trim().is_empty() {
            tr("{allowed} allowed out of {total}")
                .replace("{allowed}", &allowed_found.to_string())
                .replace("{total}", &found.len().to_string())
        } else if found.len() == 1 {
            tr("One application found").to_owned()
        } else {
            fill(tr("{} applications found"), &found.len().to_string())
        };
        content = content.push(
            widget::row::with_capacity(3)
                .spacing(space_s)
                .align_y(Alignment::Center)
                .push(
                    style::dim_caption(count)
                        .wrapping(Wrapping::Word)
                        .width(Length::Fill),
                )
                .push(widget::button::text(tr("Allow all")).on_press_maybe(
                    (allowed_found < found.len()).then_some(Message::AllowAll(true)),
                ))
                .push(
                    widget::button::text(tr("Block all"))
                        .on_press_maybe((allowed_found > 0).then_some(Message::AllowAll(false))),
                ),
        );
        for (heading, allowed) in [(tr("Allowed"), true), (tr("Blocked"), false)] {
            let mut section = settings::section().title(heading);
            let mut any = false;
            for app in found
                .iter()
                .filter(|a| rules.allowed_apps.contains(&a.id) == allowed)
            {
                any = true;
                let icon = if app.icon.starts_with('/') {
                    widget::icon::from_path(app.icon.clone().into())
                } else {
                    widget::icon::from_name(app.icon.clone()).size(32).handle()
                };
                let id = app.id.clone();
                section = section.add(
                    settings::item_row(vec![
                        widget::icon(icon).size(32).into(),
                        // A terminal: its warning, ticked or not, instead
                        // of its description
                        if app.is_terminal() {
                            widget::column::with_capacity(2)
                                .spacing(2)
                                .push(style::row_title(app.name.clone()))
                                .push(warning_caption(
                                    tr("Can run commands that the rules do not check.").to_owned(),
                                ))
                                .width(Length::Fill)
                                .into()
                        } else {
                            two_lines(app.name.clone(), app.comment.clone())
                        },
                        widget::checkbox(allowed)
                            .on_toggle(move |on| Message::Allow(id.clone(), on))
                            .into(),
                    ])
                    .spacing(space_s),
                );
            }
            if any {
                content = content.push(section);
            }
        }
        content = content.push(
            text::caption(tr(
                "Applications installed later are blocked until you tick them.",
            ))
            .align_x(Alignment::Center)
            .width(Length::Fill),
        );
        frame(avatar(account, 52), title, None, content.into())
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
        // The pictures, in two rows, the one picked outlined
        let mut pictures = widget::column::with_capacity(2).spacing(8);
        for chunk in self.faces.chunks(self.faces.len().div_ceil(2).max(1)) {
            let mut row = widget::row::with_capacity(chunk.len()).spacing(8);
            for (face, handle) in chunk {
                row = row.push(
                    style::picture_button(
                        handle.clone(),
                        36,
                        self.face.as_ref() == Some(face),
                        Message::Face(face.clone()),
                    )
                    // For screen readers: "Picture: rocket"
                    .name(format!(
                        "{}: {}",
                        tr("Picture"),
                        style::image_name(face)
                    )),
                );
            }
            pictures = pictures.push(row);
        }
        let content = widget::column::with_capacity(5)
            .spacing(space_m)
            .push(
                settings::section()
                    .add(settings::item(
                        tr("Name"),
                        widget::text_input(tr("Name"), &self.name)
                            .on_input(Message::Name)
                            .width(Length::Fixed(280.0)),
                    ))
                    .add(settings::item(
                        tr("Password"),
                        widget::secure_input(
                            tr("Password"),
                            &self.password,
                            Some(Message::TogglePassword),
                            self.password_hidden,
                        )
                        .on_input(Message::Password)
                        .on_submit(|_| Message::Create)
                        .width(Length::Fixed(280.0)),
                    ))
                    .add_maybe((!self.faces.is_empty()).then(|| {
                        widget::column::with_capacity(2)
                            .spacing(space_s)
                            .push(text::body(tr("Picture")))
                            .push(pictures)
                            .padding([space_s, 0])
                    })),
            )
            .push(
                text::caption(tr("The child logs in with this name and password."))
                    .align_x(Alignment::Center)
                    .width(Length::Fill),
            )
            // What the account gets, so that a parent is not surprised that
            // an application does not open
            .push(settings::section().add(settings::item_row(vec![two_lines(
                tr("To start with"),
                starting_rules(),
            )])))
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
        frame(
            picture,
            tr("Add a child account").to_owned(),
            None,
            content.into(),
        )
    }
}
