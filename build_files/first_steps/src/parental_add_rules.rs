// Parental controls: the second step of "Add a child account", the rules
// the new account starts with. The ready-made ones are set to change before
// Create: the screen time, the bedtime, the web filter and the applications.
// The rest is on the child's page once the account is made (the morning end
// of bedtime, each day's time, the lists of sites, school).

use super::*;

impl App {
    pub(super) fn add_rules_page(&self) -> Element<'_, Message> {
        let space_s = theme::spacing().space_s;
        let space_m = theme::spacing().space_m;
        let rules = &self.draft;
        let time = |title: &'static str, caption: String, field: Field| {
            settings::item_row(vec![
                two_lines(title, caption),
                self.time_field(NEW_CHILD, rules, field),
            ])
            .spacing(space_s)
        };
        // The whole row flips its switch, as on a child's page
        let switch = move |title: Element<'static, Message>,
                           name: &'static str,
                           caption: &'static str,
                           on: bool,
                           change: fn(&mut Rules, bool)| {
            let set = move |value: bool| {
                let mut rules = rules.clone();
                change(&mut rules, value);
                Message::Rules(rules)
            };
            style::switch_row(
                settings::item_row(vec![
                    widget::column::with_capacity(2)
                        .spacing(2)
                        .push(title)
                        .push(style::dim_caption(caption).wrapping(Wrapping::Word))
                        .width(Length::Fill)
                        .into(),
                    widget::toggler(on).on_toggle(set).into(),
                ])
                .spacing(space_s),
                name,
                Some(set(!on)),
            )
        };
        let screen = settings::section()
            .add(time(
                tr("Screen time, school days"),
                tr("A day, Monday to Friday").to_owned(),
                Field::Limit(Days::WEEKDAYS),
            ))
            .add(time(
                tr("Screen time, weekend"),
                tr("A day, Saturday and Sunday").to_owned(),
                Field::Limit(Days::WEEKEND),
            ));
        let bedtime = settings::section()
            .add(time(
                tr("Bedtime, school nights"),
                fill(
                    tr("Sunday to Thursday, until {} the next morning"),
                    &parental_rules::clock(rules.bedtime_end),
                ),
                Field::BedtimeStart,
            ))
            .add(time(
                tr("Bedtime, Friday and Saturday"),
                tr("No school the next day").to_owned(),
                Field::BedtimeStartWeekend,
            ));
        let web = switch(
            widget::row::with_capacity(2)
                .spacing(space_s)
                .align_y(Alignment::Center)
                .push(style::row_title(tr("Block unsuitable websites")))
                .push(pill("Recommended", true))
                .into(),
            tr("Block unsuitable websites"),
            tr("Adult content, gambling and malicious sites, in every browser."),
            rules.web_filter,
            |rules, on| rules.web_filter = on,
        );
        // Without a usual application found, the account starts with every
        // application, as Create always did then: nothing to choose
        let apps = (!self.usual_apps().is_empty()).then(|| {
            switch(
                style::row_title(tr("Applications validated by a parent")).into(),
                tr("Applications validated by a parent"),
                tr("Only the usual applications to start with. You tick the others afterwards."),
                rules.apps_enabled,
                |rules, on| rules.apps_enabled = on,
            )
        });
        let allowed = settings::section()
            .add(web)
            .add_maybe(apps)
            .add(self.kids_row());
        let create: Element<'_, Message> = if self.busy {
            widget::progress_bar::indeterminate_circular().into()
        } else {
            widget::button::suggested(tr("Create"))
                .on_press_maybe(self.wrong.is_none().then_some(Message::Create))
                .into()
        };
        let buttons = widget::row::with_capacity(3)
            .spacing(space_s)
            .align_y(Alignment::Center)
            .push(
                style::dim_caption(tr(
                    "Everything can be changed afterwards, on the child’s page.",
                ))
                .width(Length::Fill),
            )
            .push(
                widget::button::standard(tr("Back"))
                    .on_press_maybe((!self.busy).then_some(Message::Back)),
            )
            .push(create);
        let content = widget::column::with_capacity(4)
            .spacing(space_m)
            .push(screen)
            .push(bedtime)
            .push(allowed)
            .push(buttons);
        self.frame(
            self.picked_picture(),
            tr("Add a child account").to_owned(),
            Some(fill(
                tr("Step 2 of 2: {}’s rules, to start with"),
                self.name.trim(),
            )),
            content.into(),
        )
    }
}
