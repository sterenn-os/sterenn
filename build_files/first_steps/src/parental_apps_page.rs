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

pub(super) fn search_id() -> widget::Id {
    widget::Id::new("apps-search")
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
        let search = crate::i18n::fold(self.search.trim());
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
                    || crate::i18n::fold(&app.name).contains(&search)
                    || crate::i18n::fold(&app.comment).contains(&search)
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

    /// The "Apps" section of a child's page
    pub(super) fn apps_section<'a>(
        &'a self,
        account: &Account,
        rules: &Rules,
    ) -> Element<'a, Message> {
        let space_s = theme::spacing().space_s;
        let mut section = settings::section().add(style::switch_row(
            settings::item_row(vec![
                two_lines(
                    tr("Apps validated by a parent"),
                    fill(tr("{} only uses the apps you ticked."), &account.name),
                ),
                widget::toggler(rules.apps_enabled)
                    .on_toggle(Message::AppsEnabled)
                    .into(),
            ])
            .spacing(space_s),
            tr("Apps validated by a parent"),
            Some(Message::AppsEnabled(!rules.apps_enabled)),
        ));
        if rules.apps_enabled {
            // How many, and what never runs (more on the applications page)
            let caption = match &self.apps {
                Some(apps) => {
                    let apps: Vec<_> = apps.iter().chain(self.own_apps_of(&account.user)).collect();
                    tr("{allowed} of {total}.")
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
                        two_lines(tr("Allowed apps"), caption),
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
        let title = fill(tr("Apps of {}"), &account.name);
        let mut content = widget::column::with_capacity(4).spacing(space_m).push(
            widget::search_input(tr("Search for an app"), self.search.clone())
                .id(search_id())
                .on_input(Message::Search)
                .on_clear(Message::Search(String::new()))
                .width(Length::Fill),
        );
        if self.apps.is_none() {
            return self.frame(avatar(account, 64), title, None, content.into());
        }
        let found = self.found_apps();
        // How many are allowed, or found, and both buttons for those
        let allowed_found = found
            .iter()
            .filter(|app| rules.allowed_apps.contains(&app.id))
            .count();
        let count = if self.search.trim().is_empty() {
            tr("{allowed} allowed out of {total}")
                .replace("{allowed}", &allowed_found.to_string())
                .replace("{total}", &found.len().to_string())
        } else if found.len() == 1 {
            tr("One app found").to_owned()
        } else {
            let n = found.len() as u64;
            fill(tr_n("{} app found", "{} apps found", n), &n.to_string())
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
                style::dim_caption(tr("Age suggested by the app store (Flathub)."))
                    .wrapping(Wrapping::Word)
                    .width(Length::Fill),
            );
        }
        // Grouped as when the list opened: a row ticked or unticked stays
        // where it is, under the parent's mouse
        let grouped = self.grouped.as_ref().unwrap_or(&rules.allowed_apps);
        // (with "Only allowed sites", a VPN reaches nothing)
        let filtered = rules.filters_web() && !rules.only_allowed;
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
                    // A terminal, and a browser whose VPN cannot be blocked
                    // while sites are: their warning, ticked or not, instead
                    // of their description
                    if app.is_terminal() {
                        two_lines_warned(
                            app.name.clone(),
                            tr("Can run commands that the rules do not check.").to_owned(),
                        )
                    } else if filtered && parental_browsers::without_rules(&app.id) {
                        two_lines_warned(
                            app.name.clone(),
                            tr("A VPN in it gets around the web filter.").to_owned(),
                        )
                    } else {
                        two_lines(app.name.clone(), app.comment.clone())
                    },
                ];
                if let Some(age) = age {
                    row.push(pill_text(format!("{age}+"), false));
                }
                // (in a row of its own: with a screen reader, the window closes
                // when the age of another app takes the place of a box)
                let tick =
                    widget::checkbox(allowed).on_toggle(move |on| Message::Allow(id.clone(), on));
                row.push(widget::row::with_capacity(1).push(tick).into());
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
            "Apps installed later are blocked until you tick them.",
            "Downloaded programs (AppImages, executable files) and scripts do not run on this account.",
        ] {
            content = content.push(
                style::caption(tr(note))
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

    /// "Apps validated by a parent" turned on or off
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
        let terminals = self
            .allowed_terminals(&rules)
            .into_iter()
            .map(|app| app.id.clone())
            .collect();
        tick(&mut rules.allowed_apps, &terminals, false);
        self.update(Message::Rules(rules))
    }

    /// "Allow all" or "Block all": the applications the search finds, with a
    /// toast to undo it
    pub(super) fn allow_all(&mut self, on: bool) -> Task<Message> {
        let (Some(user), Some(mut rules)) = (self.shown_user(), self.shown_rules()) else {
            return Task::none();
        };
        let user = user.to_owned();
        let ids = self.found_apps().into_iter().map(|app| app.id.clone());
        let changed: BTreeSet<String> = ids
            .filter(|id| rules.allowed_apps.contains(id) != on)
            .collect();
        if changed.is_empty() {
            return Task::none();
        }
        tick(&mut rules.allowed_apps, &changed, on);
        self.grouped = Some(rules.allowed_apps.clone());
        let text = match (on, changed.len()) {
            (true, 1) => tr("One app allowed").to_owned(),
            (false, 1) => tr("One app blocked").to_owned(),
            (true, n) => fill(
                tr_n("{} app allowed", "{} apps allowed", n as u64),
                &n.to_string(),
            ),
            (false, n) => fill(
                tr_n("{} app blocked", "{} apps blocked", n as u64),
                &n.to_string(),
            ),
        };
        // (the only way back to the ticks before)
        self.change_with_undo(user, rules, text, Before::Apps(changed, on))
    }

    /// A child's new rules, with a toast to undo them
    pub(super) fn change_with_undo(
        &mut self,
        user: String,
        rules: Rules,
        text: String,
        before: Before,
    ) -> Task<Message> {
        let toast = widget::toaster::Toast::new(text);
        let toast = self.toasts.with_undo(toast, move |id| {
            Message::Undo(id, user.clone(), before.clone())
        });
        let toast = self.toasts.push(toast).map(cosmic::Action::App);
        Task::batch([toast, self.update(Message::Rules(rules))])
    }

    /// The rules of a child with what a toast's Undo brings back. None when
    /// nothing is to bring back
    fn brought_back(&self, user: &str, before: &Before) -> Option<Rules> {
        let now = self.account(user)?.rules.as_ref()?;
        let mut rules = now.clone();
        match before {
            Before::Apps(apps, on) => tick(&mut rules.allowed_apps, apps, !on),
            Before::Site(list, site) => {
                let sites = list_mut(&mut rules, *list);
                if !is_full(sites) {
                    sites.insert(site.clone());
                }
            }
        }
        (rules != *now).then_some(rules)
    }

    /// The toasts of changes that were not made, once their rules are back
    pub(super) fn close_undone(&mut self) {
        for message in self.toasts.undos() {
            if let Message::Undo(id, user, before) = message
                && self.brought_back(&user, &before).is_none()
            {
                self.toasts.remove(id);
            }
        }
    }

    /// A toast's Undo, whatever page shows by then
    pub(super) fn undo(
        &mut self,
        id: widget::ToastId,
        user: String,
        before: Before,
    ) -> Task<Message> {
        self.toasts.remove(id);
        let Some(rules) = self.brought_back(&user, &before) else {
            return Task::none();
        };
        let change = self.change(user, rules);
        if matches!(before, Before::Apps(..)) {
            self.group_apps();
        }
        change
    }
}

/// Allows these applications too, or none of them
fn tick(allowed: &mut BTreeSet<String>, apps: &BTreeSet<String>, on: bool) {
    if on {
        allowed.extend(apps.iter().cloned());
    } else {
        allowed.retain(|app| !apps.contains(app));
    }
}
