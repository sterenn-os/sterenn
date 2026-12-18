// The first steps tour: a page in the window, between its title and its
// buttons. The layout follows cosmic-initial-setup's App::view (src/main.rs
// of its epoch-<version> tag).

use super::*;

impl<T: Tour> App<T> {
    /// The current page of a tour: title, content, where we are, and the
    /// buttons
    pub(super) fn page_view(&self) -> Element<'_, Message> {
        let cosmic_theme::Spacing {
            space_xxs,
            space_s,
            space_m,
            space_l,
            ..
        } = theme::spacing();
        let page = &self.pages[self.page_i];
        let last = self.page_i + 1 == self.pages.len();

        // Buttons, as in cosmic-initial-setup: one on the left, Back and the
        // suggested action on the right
        let close_label = if self.mode == Mode::Live {
            "Keep trying"
        } else {
            "Close"
        };
        // In the first steps tour, a clearly visible "Later" button on every
        // page but the last (where "Get started" closes it): the tour stays
        // in the app library
        let close_button = if self.mode == Mode::FirstSteps {
            if last {
                Element::from(widget::space::horizontal().width(Length::Shrink))
            } else {
                Element::from(widget::button::standard(tr("Later")).on_press(Message::Later))
            }
        } else {
            Element::from(widget::button::standard(tr(close_label)).on_press(Message::Exit))
        };
        // Between them, what installs (where the pages started it)
        let mut button_row = widget::row::with_capacity(4)
            .spacing(space_xxs)
            .align_y(Alignment::Center)
            .push(close_button)
            .push(
                self.footer_progress(&page.body)
                    .unwrap_or_else(|| widget::space::horizontal().into()),
            );
        // (a list of apps open: back to the page's kinds of apps)
        let back = match self.sub {
            Some(_) => Some(Message::Sub(None)),
            None => self.page_i.checked_sub(1).map(Message::PageOpen),
        };
        if let Some(back) = back {
            button_row = button_row.push(widget::button::standard(tr("Back")).on_press(back));
        }
        button_row = button_row.push(if !last {
            // On the apps page, Next installs what is chosen (in the
            // background: the tour goes on meanwhile)
            let label = if matches!(page.body, Body::Profiles | Body::Essentials(_))
                && self.anything_chosen()
            {
                "Install and continue"
            } else {
                "Next"
            };
            widget::button::suggested(tr(label)).on_press_maybe(self.next_message())
        } else if self.mode == Mode::Live {
            let install = widget::button::suggested(tr("Install Sterenn OS"));
            if installer().is_some() {
                install.on_press(Message::Run("Install Sterenn OS", Action::Install))
            } else {
                install
            }
        } else {
            widget::button::suggested(tr("Get started")).on_press(Message::Finish)
        });

        // (A child's first page welcomes it by its first name; a list of
        // apps open has its own title, and Back at the bottom returns to the
        // page: one way back, as on every step of the tour)
        let title: Element<'_, Message> = match (&page.body, &self.child, self.sub) {
            (Body::Profiles | Body::Essentials(_), _, Some(n)) => {
                text::title2(tr(CATEGORIES[n].title))
                    .center()
                    .width(Length::Fill)
                    .into()
            }
            (Body::ChildLook, Some(child), _) => text::title2(child.welcome())
                .center()
                .width(Length::Fill)
                .into(),
            _ => text::title2(tr(page.title))
                .center()
                .width(Length::Fill)
                .into(),
        };
        let list_open = self.sub.is_some();
        // Where we are in the tour: one dot per page, the current one in
        // the accent color
        let dots = self
            .pages
            .iter()
            .enumerate()
            .fold(
                widget::row::with_capacity(self.pages.len()).spacing(space_xxs),
                |row, (i, _)| {
                    let current = i == self.page_i;
                    row.push(
                        widget::container(widget::space::horizontal().width(Length::Fixed(0.0)))
                            .width(if current { 20 } else { 8 })
                            .height(8)
                            .class(theme::Container::custom(move |theme| {
                                let cosmic = theme.cosmic();
                                let color = if current {
                                    cosmic.accent_color()
                                } else {
                                    let mut color = cosmic.on_bg_color();
                                    color.alpha = 0.25;
                                    color
                                };
                                cosmic::iced::widget::container::Style {
                                    background: Some(cosmic::iced::Color::from(color).into()),
                                    border: cosmic::iced::Border {
                                        radius: 4.0.into(),
                                        ..Default::default()
                                    },
                                    ..Default::default()
                                }
                            })),
                    )
                },
            )
            // Where we are, in words too (read by the screen reader)
            .push(widget::space::horizontal().width(Length::Fixed(space_xxs.into())))
            .push(dim_caption(
                tr("Step {} of {}")
                    .replacen("{}", &(self.page_i + 1).to_string(), 1)
                    .replacen("{}", &self.pages.len().to_string(), 1),
            ))
            .align_y(Alignment::Center)
            .apply(widget::container)
            .center_x(Length::Fill);

        let mut content = widget::column::with_capacity(6)
            .spacing(space_m)
            .align_x(Alignment::Center);
        // (what the page says is about its kinds of apps, not one list)
        if let Some(description) = page.description.filter(|_| !list_open) {
            content = content.push(
                text::body(tr(description))
                    .align_x(Alignment::Center)
                    .width(Length::Fill),
            );
        }
        content = content.push(self.body(&page.body, space_s));
        if let Some((label, action)) = &page.button_after {
            content = content.push(action_button(label, label, action));
        }
        // (with Linux picked, the row that asks how well they know it takes
        // the room of the first page's note)
        let linux_row = matches!(page.body, Body::Origin) && self.origin == Some(Origin::Linux);
        if let Some(note) = page.note.filter(|_| !list_open && !linux_row) {
            content = content.push(
                with_keys_centered(tr(note))
                    .apply(widget::container)
                    .center_x(Length::Fill),
            );
        }
        let content = content
            .apply(widget::scrollable)
            .apply(widget::container)
            .height(Length::Fill);

        let page_view = widget::column::with_capacity(11)
            // (as much room above the title as under it: the page's text
            // keeps the height it needs in every language)
            .push(widget::space::vertical().height(space_l))
            .push(title)
            .push(widget::space::vertical().height(space_l))
            .push(content)
            .push(widget::space::vertical().height(space_s))
            .push(dots)
            .push(widget::space::vertical().height(space_s))
            .push(button_row)
            .push(widget::space::vertical().height(space_l))
            .max_width(640.0)
            .width(640.0)
            .align_x(Alignment::Center)
            .apply(widget::container)
            .center_x(Length::Fill);

        widget::toaster(&self.toasts, page_view)
    }
}

/// A button that starts a program or opens a page. `title`: the words of
/// its card when that does not work, the button's own or, when they say too
/// little ("Try", "Open"), the title of its row.
pub(super) fn action_button<'a>(
    label: &'static str,
    title: &'static str,
    action: &Action,
) -> Element<'a, Message> {
    let available = match action {
        Action::Launch(command) => in_path(command[0]),
        Action::Try(thing) => thing.program().is_none_or(in_path),
        _ => true,
    };
    // (one that opens a page on the web shows it, docs/interface.md)
    let button = match action {
        Action::OpenUri(_) => style::web_button(tr(label)),
        _ => widget::button::standard(tr(label)),
    };
    if available {
        button.on_press(Message::Run(title, action.clone()))
    } else {
        button
    }
    .into()
}
