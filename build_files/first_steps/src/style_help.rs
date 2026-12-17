// The "?" at the top of a window, as on Control Center's pages: it opens
// the window's part of the guide (crate::open_guide)

use cosmic::iced::Alignment;
use cosmic::widget::{self, text};
use cosmic::{Element, theme};

/// The "?" button, with its words as tooltip and name
pub fn help_button<'a, M: Clone + 'static>(label: &'static str, on_press: M) -> Element<'a, M> {
    widget::tooltip(
        widget::button::icon(super::symbol_handle("dialog-question-symbolic", 0))
            .name(label)
            .on_press(on_press),
        text::body(label),
        widget::tooltip::Position::Bottom,
    )
    .into()
}

/// A header's buttons, then the "?"
pub fn with_help<'a, M: Clone + 'static>(
    action: Option<Element<'a, M>>,
    label: &'static str,
    on_press: M,
) -> Element<'a, M> {
    widget::row::with_capacity(2)
        .spacing(theme::spacing().space_xs)
        .align_y(Alignment::Center)
        .push_maybe(action)
        .push(help_button(label, on_press))
        .into()
}
