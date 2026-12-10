// Parental controls: "Add a child account", in two steps. First the
// account (here), then the rules it starts with (parental_add_rules.rs),
// where Create runs the helper's add-child (parental.rs).

use super::*;

impl App {
    /// The name and password typed, and the applications read (the usual
    /// ones are allowed to the new account): Next, then Create, can go
    pub(super) fn account_ready(&self) -> bool {
        !self.name.trim().is_empty()
            && !self.password.is_empty()
            && !self.busy
            && self.apps.is_some()
    }

    pub(super) fn add(&self) -> Element<'_, Message> {
        if self.add_rules {
            return self.add_rules_page();
        }
        let space_s = theme::spacing().space_s;
        let space_m = theme::spacing().space_m;
        let next = widget::button::suggested(tr("Next"))
            .on_press_maybe(self.account_ready().then_some(Message::Next));
        // The pictures, in two rows centered in their row, the one picked
        // outlined
        let pictures = style::picture_rows(
            self.faces
                .iter()
                .map(|face| {
                    let button = style::picture_button(
                        face.small.clone(),
                        style::PICTURE,
                        self.face.as_ref() == Some(&face.path),
                        // For screen readers: "Picture: rocket"
                        format!("{}: {}", tr("Picture"), style::image_name(&face.path)),
                        Message::Face(face.path.clone()),
                    );
                    (button, face.big.clone())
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
                            .id(field_id())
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
                            .on_submit(|_| Message::Next)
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
            .push(
                widget::row::with_capacity(3)
                    .spacing(space_s)
                    .align_y(Alignment::Center)
                    .push(style::dim_caption(self.missing()).width(Length::Fill))
                    .push(widget::button::standard(tr("Cancel")).on_press(Message::Back))
                    .push(next),
            );
        self.frame(
            self.picked_picture(),
            tr("Add a child account").to_owned(),
            Some(tr("Step 1 of 2: the account").to_owned()),
            content.into(),
        )
    }

    /// The picture picked for the new account, at the size of a page
    /// header's picture (the app's icon until there is one)
    pub(super) fn picked_picture(&self) -> Element<'_, Message> {
        let picked = self
            .faces
            .iter()
            .find(|face| self.face.as_ref() == Some(&face.path));
        match picked {
            Some(face) => widget::image(face.small.clone())
                .width(44)
                .height(44)
                .into(),
            None => app_icon(),
        }
    }

    /// What Next still waits for, said beside it (nothing once it can go)
    fn missing(&self) -> &'static str {
        match (self.name.trim().is_empty(), self.password.is_empty()) {
            (true, true) => tr("The name and the password are missing."),
            (true, false) => tr("The name is missing."),
            (false, true) => tr("The password is missing."),
            (false, false) => "",
        }
    }
}
