// Parental controls: "When screen time is up", in a child's Screen time
// tab: what happens once the screen time is used up. The session closes, or it
// stays open with only the applications and the sites picked for school, or
// it stays open and the child is only told (for teenagers); bedtime closes
// it all the same. The service applies it (parental_daemon.rs), the child is
// told (parental_agent.rs). The applications for school are picked on a page
// of their own, among those the child may use; the sites are a list of sites
// (parental_site_lists.rs).

use super::*;

/// The choices once the screen time is used up, in their order
pub(super) const LIMIT_ENDS: [(LimitEnd, &str); 3] = [
    (LimitEnd::Close, "Close the session"),
    (LimitEnd::School, "Applications for school"),
    (LimitEnd::Warn, "Only warn"),
];

/// What happens with each choice once the screen time is used up
fn limit_end_caption(end: LimitEnd) -> &'static str {
    match end {
        LimitEnd::Close => "The session closes. A parent can give more time.",
        LimitEnd::School => {
            "To finish homework: the session stays open, with these applications only. At bedtime, it closes all the same."
        }
        LimitEnd::Warn => {
            "The session stays open with only a warning, and the time over the limit shows in the history. At bedtime, it closes all the same."
        }
    }
}

impl App {
    /// The "When screen time is up" section (its row names it: no title)
    pub(super) fn school_section<'a>(
        &'a self,
        account: &Account,
        rules: &Rules,
    ) -> Element<'a, Message> {
        let space_s = theme::spacing().space_s;
        let end = rules.limit_end();
        let selected = LIMIT_ENDS
            .iter()
            .position(|(choice, _)| *choice == end)
            .unwrap_or(0);
        // What the choice does, under the choices: in a place as high as the
        // longest of the three, so that the choices and the rows under them
        // stay put when another is picked
        let captions = LIMIT_ENDS
            .iter()
            .map(|(choice, _)| {
                style::dim_caption(tr(limit_end_caption(*choice)))
                    .wrapping(Wrapping::Word)
                    .width(Length::Fill)
                    .into()
            })
            .collect();
        // Joined buttons rather than a list that opens: each is reached with
        // the keyboard. The caption of the choice goes under them, as high as
        // the longest one (style::one_of), so that they never move.
        let cosmic_theme::Spacing {
            space_xxs,
            space_xs,
            ..
        } = theme::spacing();
        let mut section = settings::section().add(
            widget::column::with_capacity(5)
                .push(style::row_title(tr("When screen time is up")))
                .push(widget::space::vertical().height(space_xs))
                .push(style::choices(
                    &LIMIT_ENDS.map(|(_, name)| tr(name)),
                    selected,
                    |index| Message::LimitEnd(LIMIT_ENDS[index].0),
                ))
                .push(widget::space::vertical().height(space_xxs))
                .push(style::one_of(captions, selected))
                .apply(|column| settings::item_row(vec![column.into()])),
        );
        if end == LimitEnd::School {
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
                tr("No app").to_owned()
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
                        widget::button::standard(tr("Change…"))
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
            return self.frame(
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
            return self.frame(avatar(account, 44), title, caption, content.into());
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
            let ticked = rules.school_apps.contains(&app.id);
            section = section.add(style::switch_row(
                settings::item_row(vec![
                    widget::icon(icon).size(32).into(),
                    two_lines(app.name.clone(), app.comment.clone()),
                    widget::checkbox(ticked)
                        .on_toggle(move |on| Message::SchoolApp(id.clone(), on))
                        .into(),
                ])
                .spacing(space_s),
                app.name.clone(),
                Some(Message::SchoolApp(app.id.clone(), !ticked)),
            ));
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
        self.frame(avatar(account, 44), title, caption, content.into())
    }

    /// What happens once the screen time is used up, chosen
    pub(super) fn limit_end(&mut self, end: LimitEnd) -> Task<Message> {
        let Some(mut rules) = self.shown_rules() else {
            return Task::none();
        };
        rules.set_limit_end(end);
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
