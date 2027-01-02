// The top of a page, the same in every app: its picture, its title and what
// is said under it

use cosmic::iced::core::text::Wrapping;
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, text};
use cosmic::{Element, theme};
use std::borrow::Cow;

/// The top of a page, as in COSMIC Settings: its picture (an icon in the
/// style of the dock's buttons, or a person's picture), its title and a
/// dimmed caption, on the left, so that the page's rows come right after
pub fn page_header<'a, M: 'static>(
    picture: Element<'a, M>,
    title: impl Into<Cow<'a, str>> + 'a,
    caption: Option<String>,
) -> Element<'a, M> {
    let caption =
        caption.map(|caption| super::dim_caption(caption).wrapping(Wrapping::Word).into());
    page_header_with(picture, title, caption.into_iter().collect(), None)
}

/// The same with any lines under the title, and a button at the end of
/// the header (Tools' help, a child's page action). Pictures are 44 px.
pub fn page_header_with<'a, M: 'static>(
    picture: Element<'a, M>,
    title: impl Into<Cow<'a, str>> + 'a,
    under: Vec<Element<'a, M>>,
    action: Option<Element<'a, M>>,
) -> Element<'a, M> {
    let lines = widget::column::with_capacity(1 + under.len())
        .spacing(2)
        .push(text::title3(title))
        .extend(under)
        .width(Length::Fill);
    // Top-aligned: the picture, the title and the button stay at the same
    // place on every page, however many lines the caption has
    widget::row::with_capacity(3)
        .spacing(theme::spacing().space_s)
        .align_y(Alignment::Start)
        .push(picture)
        .push(lines)
        .push_maybe(action)
        .width(Length::Fill)
        .into()
}

/// The top of a page whose card right under it says how things are (the
/// tiles): the title alone, in the middle of its picture
pub fn page_header_alone<'a, M: 'static>(
    picture: Element<'a, M>,
    title: impl Into<Cow<'a, str>> + 'a,
) -> Element<'a, M> {
    widget::row::with_capacity(2)
        .spacing(theme::spacing().space_s)
        .align_y(Alignment::Center)
        .push(picture)
        .push(text::title3(title))
        .into()
}
