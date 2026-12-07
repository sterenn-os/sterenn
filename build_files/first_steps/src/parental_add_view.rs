// Parental controls: the "Add a child account" page. The apps for children
// it offers are parental_kids.rs; Create runs the helper's add-child (parental.rs).

use super::*;

impl App {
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
