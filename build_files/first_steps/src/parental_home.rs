// Parental controls: the first page. The children, each with today's screen
// time, and adding one. The family check-up. The parents and their parental
// code. The other adults' accounts, to set limits on.

use super::*;
use crate::i18n::tr_n;
use parental_checkup::names;

impl App {
    pub(super) fn home<'a>(&'a self) -> Element<'a, Message> {
        let space_s = theme::spacing().space_s;
        let space_m = theme::spacing().space_m;
        let mut content = widget::column::with_capacity(5).spacing(space_m);
        // Until the accounts are read: the header only, so that the rows
        // come together (the children's would push the others down)
        if !self.accounts_read {
            return self.first_frame(Vec::new(), None, content.into());
        }

        // A child's account: no administrator rights, and rules (a standard
        // account without rules may be an adult's: it is in "Other accounts")
        let children: Vec<&Account> = self
            .accounts
            .iter()
            .filter(|a| !a.admin && a.rules.is_some())
            .collect();
        // No child yet: a sentence says what the app is for, and adding one
        // comes first. The check-up after it
        let first_run = children.is_empty();
        // One place at the top, always as high: a child's request first,
        // else the check-up. Its points to check wait in the header then.
        // (A computer without children shows those of a linked computer.)
        let mut checkup_button = None;
        match self.request_card() {
            Some(request) => {
                content = content.push(request);
                if !first_run {
                    checkup_button = self.checkup_button();
                }
            }
            None if !first_run => content = content.push(self.checkup_status()),
            None => {}
        }
        // The children's rows are buttons as wide as the card, their light
        // following its corners: they bring their own padding
        let mut list = widget::list_column().list_item_padding(0);
        for (n, account) in children.into_iter().enumerate() {
            list = list.add(self.child_row(account, n == 0));
        }
        let list = list
            .list_item_padding([theme::spacing().space_xxs, space_m])
            .add(
                settings::item_row(vec![
                    two_lines(
                        tr("Add a child account"),
                        tr(if first_run {
                            "Each child gets an account with their own limits."
                        } else {
                            "With their own files, and limits ready from the start."
                        })
                        .to_owned(),
                    ),
                    widget::button::suggested(tr("Add…"))
                        .on_press(Message::ShowAdd)
                        .into(),
                ])
                .spacing(space_s),
            );
        content = content.push(settings::section::with_column(list).title(tr("Child accounts")));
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
        let under = first_run.then(|| {
            style::dim_caption(tr("Each child’s screen time, bedtime, websites and apps."))
                .wrapping(Wrapping::Word)
                .into()
        });
        self.first_frame(under.into_iter().collect(), checkup_button, content.into())
    }

    /// The first page around its content: the app's header, with the "?" of
    /// its guide after its button
    pub(super) fn first_frame<'a>(
        &'a self,
        under: Vec<Element<'a, Message>>,
        action: Option<Element<'a, Message>>,
        content: Element<'a, Message>,
    ) -> Element<'a, Message> {
        style::page_frame(None, self.first_header(under, action), content)
    }

    /// The first page's title and what stands under it, the help button at
    /// its right
    pub(super) fn first_header<'a>(
        &'a self,
        under: Vec<Element<'a, Message>>,
        action: Option<Element<'a, Message>>,
    ) -> Element<'a, Message> {
        let guide = Message::Checkup(CheckupMessage::OpenGuide("docs/parental/"));
        let help = style::with_help(action, tr("Help on this app"), guide);
        let title = tr(self.first_title()).to_owned();
        style::page_header_with(app_icon(), title, under, Some(help))
    }

    /// A child's row: today's screen time, a bar, the state of the rules.
    /// It opens the child's page
    fn child_row<'a>(&self, account: &'a Account, first: bool) -> Element<'a, Message> {
        let (caption, gauge, over) = today(account, self.now.as_ref());
        // Past the limit with only a warning: "· 25 min over" after the
        // time, and the bar, in yellow
        let mut line = widget::row::with_capacity(2).push(style::dim_caption(caption.clone()));
        if let Some(over) = &over {
            line = line.push(over_word(format!(" · {over}")));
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
                bar = bar.bar_color(style::over_color(&theme::active()));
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
                avatar(account, 56),
                lines.into(),
                widget::icon::from_name("go-next-symbolic").size(16).into(),
            ])
            .spacing(theme::spacing().space_s),
        )
        .class(style::card_row(if first {
            let [top_left, top_right, ..] = theme::active().cosmic().radius_s();
            [top_left, top_right, 0.0, 0.0]
        } else {
            [0.0; 4]
        }))
        .padding([theme::spacing().space_xxs, theme::spacing().space_m])
        .width(Length::Fill)
        .name(account.name.clone())
        .description(caption)
        .on_press(Message::Open(account.user.clone()))
        .into()
    }

    /// The parents (the administrators), named in the title, and their
    /// parental code: it gives more time in a child's session without
    /// their password, then the computers linked to this one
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
                "Chosen. It gives more time without your password.",
                "Change…",
            )
        } else {
            ("To give more time without your password.", "Choose…")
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
            .add(self.linked_row())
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
                    .chain(self.own_apps_of(&account.user))
                    .filter(|app| rules.allowed_apps.contains(&app.id))
                    .count(),
                None => rules.allowed_apps.len(),
            };
            fill(
                tr_n("{} app allowed", "{} apps allowed", allowed as u64),
                &allowed.to_string(),
            )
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
