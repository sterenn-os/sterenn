// Parental controls: the first page. The children, each with today's screen
// time, and adding one; the family check-up; the parents and their parental
// code; the other adults' accounts, to set limits on.

use super::*;
use parental_checkup::names;

impl App {
    pub(super) fn home<'a>(&'a self) -> Element<'a, Message> {
        let space_s = theme::spacing().space_s;
        let space_m = theme::spacing().space_m;
        let mut content = widget::column::with_capacity(5).spacing(space_m);
        // Until the accounts are read: the header only, so that the rows
        // come together (the children's would push the others down)
        if !self.accounts_read {
            return self.frame(
                app_icon(),
                tr("Parental controls").to_owned(),
                None,
                content.into(),
            );
        }

        // A child's account: no administrator rights, and rules (a standard
        // account without rules may be an adult's: it is in "Other accounts")
        let children: Vec<&Account> = self
            .accounts
            .iter()
            .filter(|a| !a.admin && a.rules.is_some())
            .collect();
        // No child yet: a sentence says what the app is for, and adding one
        // comes first; the check-up after it
        let first_run = children.is_empty();
        if !first_run {
            content = content.push(self.checkup_status());
        }
        let mut section = settings::section().title(tr("Child accounts"));
        for account in children {
            section = section.add(self.child_row(account));
        }
        section = section.add(
            settings::item_row(vec![
                two_lines(
                    tr("Add a child account"),
                    tr(if first_run {
                        "Each child has an account, with their own files and limits ready from the start."
                    } else {
                        "With their own files, and limits ready from the start"
                    })
                    .to_owned(),
                ),
                widget::button::suggested(tr("Add…"))
                    .on_press(Message::ShowAdd)
                    .into(),
            ])
            .spacing(space_s),
        );
        content = content.push(section);
        if first_run {
            content = content.push(self.checkup_status());
        }
        content = content.push(self.parents_section());

        // The adults on a standard account: limits can be set on theirs
        let others: Vec<&Account> = self
            .accounts
            .iter()
            .filter(|a| !a.admin && a.rules.is_none())
            .collect();
        if !others.is_empty() {
            let mut section = settings::section().title(tr("Other accounts"));
            for account in others {
                section = section.add(
                    settings::item_row(vec![
                        avatar(account, 40),
                        two_lines(
                            account.name.clone(),
                            tr("Standard account · no limits").to_owned(),
                        ),
                        // Its page: the rules are saved at the first change
                        widget::button::standard(tr("Set limits"))
                            .on_press(Message::Open(account.user.clone()))
                            .into(),
                    ])
                    .spacing(space_s),
                );
            }
            content = content.push(section);
        }
        self.frame(
            app_icon(),
            tr("Parental controls").to_owned(),
            first_run.then(|| {
                tr("Each child’s screen time, bedtime, websites and applications.").to_owned()
            }),
            content.into(),
        )
    }

    /// A child's row: today's screen time, a bar, the state of the rules;
    /// it opens the child's page
    fn child_row<'a>(&self, account: &'a Account) -> Element<'a, Message> {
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
        widget::button::custom(
            settings::item_row(vec![
                avatar(account, 40),
                lines.into(),
                widget::icon::from_name("go-next-symbolic").size(16).into(),
            ])
            .spacing(theme::spacing().space_s),
        )
        .class(theme::Button::MenuItem)
        .padding(0)
        .width(Length::Fill)
        .name(account.name.clone())
        .description(caption)
        .on_press(Message::Open(account.user.clone()))
        .into()
    }

    /// The parents (the administrators), named in the title, and their
    /// parental code: it gives more time in a child's session without
    /// their password
    fn parents_section(&self) -> Element<'_, Message> {
        let parents: Vec<String> = self
            .accounts
            .iter()
            .filter(|a| a.admin)
            .map(|a| a.name.clone())
            .collect();
        let mut section = settings::section();
        match parents.as_slice() {
            [] => {}
            [one] => section = section.title(fill(tr("Parent: {}"), one)),
            several => section = section.title(fill(tr("Parents: {}"), &names(several))),
        }
        let (caption, button) = if self.code.exists {
            (
                "Chosen. It gives more time on a child’s account, without your password.",
                "Change…",
            )
        } else {
            (
                "To give more time on a child’s account without typing your password there.",
                "Choose…",
            )
        };
        section
            .add(
                settings::item_row(vec![
                    two_lines(tr("Parental code"), tr(caption).to_owned()),
                    widget::button::standard(tr(button))
                        .on_press_maybe((!self.busy).then_some(Message::Code(CodeMessage::Open)))
                        .into(),
                ])
                .spacing(theme::spacing().space_s),
            )
            .into()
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
}
