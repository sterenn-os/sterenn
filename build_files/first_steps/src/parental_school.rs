// Parental controls: "When screen time is up", in a child's Applications
// tab. With "Keep the applications for school", the session stays open once the
// screen time is used up, with only the applications and the sites picked
// for school, until bedtime (the service applies it, parental_daemon.rs;
// the child is told, parental_agent.rs). The applications are picked on a
// page of their own, among those the child may use; the sites are a list
// of sites (parental_site_lists.rs).

use super::*;

impl App {
    /// The "When screen time is up" section
    pub(super) fn school_section<'a>(
        &'a self,
        account: &Account,
        rules: &Rules,
    ) -> Element<'a, Message> {
        let space_s = theme::spacing().space_s;
        let mut section = settings::section()
            .title(tr("When screen time is up"))
            .add(
                settings::item_row(vec![
                    two_lines(
                        tr("Keep the applications for school"),
                        tr("To finish homework: the session stays open, with these applications only. At bedtime, it closes all the same.")
                            .to_owned(),
                    ),
                    widget::toggler(rules.school_enabled)
                        .on_toggle(Message::SchoolEnabled)
                        .into(),
                ])
                .spacing(space_s),
            );
        if rules.school_enabled {
            // The applications kept, by name (those installed)
            let kept = rules.school_apps_kept();
            let names: Vec<&str> = self
                .apps
                .iter()
                .flatten()
                .filter(|app| kept.contains(&app.id))
                .map(|app| app.name.as_str())
                .collect();
            let apps = if names.is_empty() {
                tr("None").to_owned()
            } else {
                names.join(", ")
            };
            let sites = if rules.school_sites.is_empty() {
                tr("None: no site opens").to_owned()
            } else {
                rules
                    .school_sites
                    .iter()
                    .map(String::as_str)
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            section = section
                .add(
                    settings::item_row(vec![
                        two_lines(tr("Applications always allowed"), apps),
                        widget::button::standard(tr("Choose…"))
                            .on_press(Message::OpenSchoolApps(account.user.clone()))
                            .into(),
                    ])
                    .spacing(space_s),
                )
                .add(
                    settings::item_row(vec![
                        two_lines(tr("Sites always allowed"), sites),
                        widget::button::standard(tr("Modify…"))
                            .on_press(Message::OpenSites(account.user.clone(), SiteList::School))
                            .into(),
                    ])
                    .spacing(space_s),
                );
        }
        section.into()
    }

    /// The applications for school, to tick among those the child may use
    pub(super) fn school_apps_page(&self, user: &str) -> Element<'_, Message> {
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
        let title = fill(tr("Applications for school for {}"), &account.name);
        let caption = Some(
            tr("Once the screen time is used up, only these stay open, until bedtime.").to_owned(),
        );
        let mut content = widget::column::with_capacity(3).spacing(space_m).push(
            widget::search_input(tr("Search for an application"), self.search.clone())
                .on_input(Message::Search)
                .on_clear(Message::Search(String::new()))
                .width(Length::Fill),
        );
        if self.apps.is_none() {
            return frame(avatar(account, 52), title, caption, content.into());
        }
        // Among the applications the child may use at all
        let mut section = settings::section();
        let mut any = false;
        for app in self
            .found_apps()
            .into_iter()
            .filter(|app| !rules.apps_enabled || rules.allowed_apps.contains(&app.id))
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
                    two_lines(app.name.clone(), app.comment.clone()),
                    widget::checkbox(rules.school_apps.contains(&app.id))
                        .on_toggle(move |on| Message::SchoolApp(id.clone(), on))
                        .into(),
                ])
                .spacing(space_s),
            );
        }
        if !any {
            section = section.add(settings::item_row(vec![
                style::dim_caption(tr("No application found.")).into(),
            ]));
        }
        content = content.push(section);
        if rules.apps_enabled {
            content = content.push(
                text::caption(tr(
                    "Only the applications allowed to this account are listed.",
                ))
                .align_x(Alignment::Center)
                .width(Length::Fill),
            );
        }
        frame(avatar(account, 52), title, caption, content.into())
    }

    /// "Keep the applications for school" turned on or off
    pub(super) fn school_enabled(&mut self, on: bool) -> Task<Message> {
        let Some(mut rules) = self.shown_rules() else {
            return Task::none();
        };
        rules.school_enabled = on;
        self.update(Message::Rules(rules))
    }

    /// An application for school ticked or unticked
    pub(super) fn school_app(&mut self, id: String, on: bool) -> Task<Message> {
        let Some(mut rules) = self.shown_rules() else {
            return Task::none();
        };
        if on {
            rules.school_apps.insert(id);
        } else {
            rules.school_apps.remove(&id);
        }
        self.update(Message::Rules(rules))
    }
}
