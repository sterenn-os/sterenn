// Parental controls: the applications a child may use. Their section on
// the child's page, the page that lists them to tick (with the age each
// suggests, parental_ages.rs), and what its buttons do.

use super::*;
use crate::i18n::tr_n;

/// The applications installed, every launcher and their suggested ages,
/// read in the background
pub(super) fn load_apps() -> Task<Message> {
    Task::perform(
        async {
            tokio::task::spawn_blocking(|| {
                let lang = i18n::locale();
                let apps = parental_apps::installed(&lang);
                let mut own = parental_apps::own_flatpaks(&apps);
                for (_, app) in &mut own {
                    tr("Installed for this child only").clone_into(&mut app.comment);
                }
                let mut ages = parental_ages::ages(&apps);
                let own_list: Vec<parental_apps::App> =
                    own.iter().map(|(_, app)| app.clone()).collect();
                ages.extend(parental_ages::ages(&own_list));
                (apps, parental_apps::launchers(&lang), ages, own)
            })
            .await
            .unwrap_or_default()
        },
        |(apps, launchers, ages, own)| {
            cosmic::Action::App(Message::AppsLoaded(apps, launchers, ages, own))
        },
    )
}

impl App {
    pub(super) fn apps_loaded(
        &mut self,
        apps: Vec<parental_apps::App>,
        launchers: Vec<parental_apps::App>,
        ages: BTreeMap<String, u8>,
        own: Vec<(String, parental_apps::App)>,
    ) {
        self.apps = Some(apps);
        self.launchers = launchers;
        self.ages = ages;
        self.own_apps = own;
    }

    /// The apps installed for this child alone
    pub(super) fn own_apps_of<'a>(
        &'a self,
        user: &'a str,
    ) -> impl Iterator<Item = &'a parental_apps::App> + 'a {
        self.own_apps
            .iter()
            .filter(move |(owner, _)| owner == user)
            .map(|(_, app)| app)
    }

    /// The applications the search finds (all of them without a search),
    /// with those installed for the child alone on its list, by name
    pub(super) fn found_apps(&self) -> Vec<&parental_apps::App> {
        let search = self.search.trim().to_lowercase();
        let child = match &self.page {
            Page::Apps(user) => user.as_str(),
            _ => "",
        };
        let mut found: Vec<&parental_apps::App> = self
            .apps
            .iter()
            .flatten()
            .chain(self.own_apps_of(child))
            .filter(|app| {
                search.is_empty()
                    || app.name.to_lowercase().contains(&search)
                    || app.comment.to_lowercase().contains(&search)
            })
            .collect();
        // (the system's are in that order already)
        found.sort_by_cached_key(|app| crate::i18n::fold(&app.name));
        found
    }

    /// The applications ticked at first: those of the usual kinds, not the
    /// terminals, system tools and the like
    pub(super) fn usual_apps(&self) -> BTreeSet<String> {
        self.apps
            .iter()
            .flatten()
            .filter(|app| app.ticked_first())
            .map(|app| app.id.clone())
            .collect()
    }

    /// The terminals among the applications a child may use
    pub(super) fn allowed_terminals(&self, rules: &Rules) -> Vec<&parental_apps::App> {
        self.apps
            .iter()
            .flatten()
            .filter(|app| app.is_terminal() && rules.allowed_apps.contains(&app.id))
            .collect()
    }

    /// The "Applications" section of a child's page
    pub(super) fn apps_section<'a>(
        &'a self,
        account: &Account,
        rules: &Rules,
    ) -> Element<'a, Message> {
        let space_s = theme::spacing().space_s;
        let mut section = settings::section().add(style::switch_row(
            settings::item_row(vec![
                two_lines(
                    tr("Applications validated by a parent"),
                    fill(
                        tr("{} only uses the applications you ticked. Installing an application needs a parent’s password."),
                        &account.name,
                    ),
                ),
                widget::toggler(rules.apps_enabled)
                    .on_toggle(Message::AppsEnabled)
                    .into(),
            ])
            .spacing(space_s),
            tr("Applications validated by a parent"),
            Some(Message::AppsEnabled(!rules.apps_enabled)),
        ));
        if rules.apps_enabled {
            // How many, and what never runs (more on the applications page)
            let caption = match &self.apps {
                Some(apps) => {
                    let apps: Vec<_> = apps.iter().chain(self.own_apps_of(&account.user)).collect();
                    tr("{allowed} of {total}. Downloaded programs and scripts are blocked.")
                        .replace(
                            "{allowed}",
                            &apps
                                .iter()
                                .filter(|a| rules.allowed_apps.contains(&a.id))
                                .count()
                                .to_string(),
                        )
                        .replace("{total}", &apps.len().to_string())
                }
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
                }));
        }
        section.into()
    }

    /// The applications a child may use, to tick
    pub(super) fn apps_page(&self, user: &str) -> Element<'_, Message> {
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
        let title = fill(tr("Applications of {}"), &account.name);
        let mut content = widget::column::with_capacity(4).spacing(space_m).push(
            widget::search_input(tr("Search for an application"), self.search.clone())
                .on_input(Message::Search)
                .on_clear(Message::Search(String::new()))
                .width(Length::Fill),
        );
        if self.apps.is_none() {
            return self.frame(avatar(account, 64), title, None, content.into());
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
            let n = found.len() as u64;
            fill(
                tr_n("{} application found", "{} applications found", n),
                &n.to_string(),
            )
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
                .push(widget::button::standard(tr("Allow all")).on_press_maybe(
                    (allowed_found < found.len()).then_some(Message::AllowAll(true)),
                ))
                .push(
                    widget::button::standard(tr("Block all"))
                        .on_press_maybe((allowed_found > 0).then_some(Message::AllowAll(false))),
                ),
        );
        // Where the ages come from, before the first one is seen
        if self
            .ages
            .values()
            .any(|age| *age >= parental_ages::SHOWN_FROM)
        {
            content = content.push(
                style::dim_caption(tr(
                    "Age suggested by the app store (Flathub), from what each application declares. It describes its content, not what it lets the child open.",
                ))
                .wrapping(Wrapping::Word)
                .width(Length::Fill),
            );
        }
        // Grouped as when the list opened: a row ticked or unticked stays
        // where it is, under the parent's mouse
        let grouped = self.grouped.as_ref().unwrap_or(&rules.allowed_apps);
        for (heading, group) in [(tr("Allowed"), true), (tr("Blocked"), false)] {
            let mut section = settings::section().title(heading);
            let mut any = false;
            for app in found.iter().filter(|a| grouped.contains(&a.id) == group) {
                any = true;
                let allowed = rules.allowed_apps.contains(&app.id);
                let icon = if app.icon.starts_with('/') {
                    widget::icon::from_path(app.icon.clone().into())
                } else {
                    widget::icon::from_name(app.icon.clone()).size(32).handle()
                };
                let id = app.id.clone();
                let age = self
                    .ages
                    .get(&app.id)
                    .filter(|age| **age >= parental_ages::SHOWN_FROM);
                let mut row = vec![
                    widget::icon(icon).size(32).into(),
                    // A terminal: its warning, ticked or not, instead of its
                    // description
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
                ];
                if let Some(age) = age {
                    row.push(pill_text(format!("{age}+"), false));
                }
                row.push(
                    widget::checkbox(allowed)
                        .on_toggle(move |on| Message::Allow(id.clone(), on))
                        .into(),
                );
                section = section.add(style::switch_row(
                    settings::item_row(row).spacing(space_s),
                    app.name.clone(),
                    Some(Message::Allow(app.id.clone(), !allowed)),
                ));
            }
            if any {
                content = content.push(section);
            }
        }
        for note in [
            "Applications installed later are blocked until you tick them.",
            "Downloaded programs (AppImages, executable files) and scripts do not run on this account.",
        ] {
            content = content.push(
                text::caption(tr(note))
                    .align_x(Alignment::Center)
                    .width(Length::Fill),
            );
        }
        self.frame(avatar(account, 64), title, None, content.into())
    }

    /// The list's groups made again: when it opens, and after Allow all,
    /// Block all and Undo
    pub(super) fn group_apps(&mut self) {
        self.grouped = self.shown_rules().map(|rules| rules.allowed_apps);
    }

    /// "Applications validated by a parent" turned on or off
    pub(super) fn apps_enabled(&mut self, on: bool) -> Task<Message> {
        let Some(mut rules) = self.shown_rules() else {
            return Task::none();
        };
        rules.apps_enabled = on;
        // The first time: the usual applications ticked
        if on && rules.allowed_apps.is_empty() {
            rules.allowed_apps = self.usual_apps();
        }
        self.update(Message::Rules(rules))
    }

    /// An application ticked or unticked
    pub(super) fn allow(&mut self, id: String, on: bool) -> Task<Message> {
        let Some(mut rules) = self.shown_rules() else {
            return Task::none();
        };
        if on {
            rules.allowed_apps.insert(id);
        } else {
            rules.allowed_apps.remove(&id);
        }
        self.update(Message::Rules(rules))
    }

    /// "Block it": the terminals allowed, unticked
    pub(super) fn block_terminals(&mut self) -> Task<Message> {
        let Some(mut rules) = self.shown_rules() else {
            return Task::none();
        };
        let terminals: Vec<String> = self
            .allowed_terminals(&rules)
            .into_iter()
            .map(|app| app.id.clone())
            .collect();
        for id in terminals {
            rules.allowed_apps.remove(&id);
        }
        self.update(Message::Rules(rules))
    }

    /// "Allow all" or "Block all": the applications the search finds, with a
    /// toast to undo it
    pub(super) fn allow_all(&mut self, on: bool) -> Task<Message> {
        let Some(mut rules) = self.shown_rules() else {
            return Task::none();
        };
        let before = rules.allowed_apps.clone();
        let ids: Vec<String> = self
            .found_apps()
            .into_iter()
            .map(|app| app.id.clone())
            .collect();
        for id in ids {
            if on {
                rules.allowed_apps.insert(id);
            } else {
                rules.allowed_apps.remove(&id);
            }
        }
        let changed = before.symmetric_difference(&rules.allowed_apps).count();
        if changed == 0 {
            return Task::none();
        }
        self.grouped = Some(rules.allowed_apps.clone());
        let text = match (on, changed) {
            (true, 1) => tr("One application allowed").to_owned(),
            (false, 1) => tr("One application blocked").to_owned(),
            (true, n) => fill(
                tr_n(
                    "{} application allowed",
                    "{} applications allowed",
                    n as u64,
                ),
                &n.to_string(),
            ),
            (false, n) => fill(
                tr_n(
                    "{} application blocked",
                    "{} applications blocked",
                    n as u64,
                ),
                &n.to_string(),
            ),
        };
        let toast = self
            .toasts
            .push(
                // The only way back to the ticks before: 15 seconds, not 5
                widget::toaster::Toast::new(text)
                    .action(tr("Undo").to_owned(), move |id| {
                        Message::Undo(id, before.clone())
                    })
                    .duration(widget::toaster::Duration::Long),
            )
            .map(cosmic::Action::App);
        Task::batch([toast, self.update(Message::Rules(rules))])
    }

    /// A toast's Undo: the allowed applications as they were
    pub(super) fn undo(&mut self, id: widget::ToastId, allowed: BTreeSet<String>) -> Task<Message> {
        self.toasts.remove(id);
        let Some(mut rules) = self.shown_rules() else {
            return Task::none();
        };
        rules.allowed_apps = allowed;
        self.grouped = Some(rules.allowed_apps.clone());
        self.update(Message::Rules(rules))
    }
}
