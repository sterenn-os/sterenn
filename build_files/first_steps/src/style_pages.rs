// The frames of the apps' windows (style.rs): where a page has its title and
// its content, and the buttons that stay in sight under what scrolls.

use super::{dim_caption, icon_disc};
use cosmic::iced::core::text::Wrapping;
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, text};
use cosmic::{Apply, Element, cosmic_theme::Spacing, theme};

/// A small window's content above its buttons, both centered and at most
/// `width` wide: on a small screen or a large scale the content scrolls and
/// the buttons stay in sight below it
pub fn above_buttons<'a, M: 'static>(
    content: impl Into<Element<'a, M>>,
    buttons: impl Into<Element<'a, M>>,
    width: f32,
) -> Element<'a, M> {
    let content = widget::scrollable(at_most(width, content));
    widget::column::with_capacity(2)
        .push(content.height(Length::Fill))
        .push(at_most(width, buttons))
        .into()
}

/// `element` at most `width` wide, in the middle of the window
fn at_most<'a, M: 'a>(
    width: f32,
    element: impl Into<Element<'a, M>>,
) -> widget::Container<'a, M, cosmic::Theme> {
    widget::container(element)
        .max_width(width)
        .apply(widget::container)
        .center_x(Length::Fill)
}

/// The same, the content in the middle of the space above the buttons
/// while it fits (the window of More time and its steps): it scrolls, from
/// the top, only once it does not
pub fn centered_above_buttons<'a, M: 'static>(
    content: impl Into<Element<'a, M>>,
    buttons: impl Into<Element<'a, M>>,
    width: f32,
) -> Element<'a, M> {
    widget::column::with_capacity(2)
        .push(in_the_middle(width, content))
        .push(at_most(width, buttons))
        .into()
}

/// `content` in the middle of the room there is, as high as it is and at
/// most as high as the room: the spaces around it share what is left
fn in_the_middle<'a, M: 'static>(
    width: f32,
    content: impl Into<Element<'a, M>>,
) -> widget::Column<'a, M, cosmic::Theme> {
    widget::column::with_capacity(3)
        .push(widget::space::vertical().height(Length::Fill))
        .push(widget::scrollable(at_most(width, content)))
        .push(widget::space::vertical().height(Length::Fill))
        .height(Length::Fill)
}

/// The way up (up_link) above a page's title, apart from it: the link
/// leads out of the page, the title starts it
pub fn below_up_link<'a, M: 'a>(up: Element<'a, M>, title: Element<'a, M>) -> Element<'a, M> {
    widget::column::with_capacity(2)
        .spacing(theme::spacing().space_s)
        .push(up)
        .push(title)
        .into()
}

/// The page of a small app (Tonight's sky, Capsule of the day, Explorer's
/// missions, Parental controls): its title, under the link back up when
/// there is one, then its content, 640 px wide and centered, scrolled as one
/// page. Little room under the content, for all of it to show on a 1080p
/// screen
pub fn page_frame<'a, M: 'a>(
    up: Option<Element<'a, M>>,
    header: Element<'a, M>,
    content: Element<'a, M>,
) -> Element<'a, M> {
    let Spacing {
        space_xxs, space_m, ..
    } = theme::spacing();
    let top = match up {
        Some(up) => below_up_link(up, header),
        None => widget::column::with_capacity(2)
            .push(widget::space::vertical().height(space_xxs))
            .push(header)
            .into(),
    };
    widget::column::with_capacity(4)
        .push(top)
        .push(widget::space::vertical().height(space_m))
        .push(content)
        .push(widget::space::vertical().height(space_xxs))
        .max_width(640.0)
        .width(640.0)
        .apply(widget::container)
        .center_x(Length::Fill)
        .apply(widget::scrollable)
        .id(widget::Id::new(crate::page_keys::PAGE))
        .into()
}

/// The same, with the page's buttons always in sight under it, as in
/// `above_buttons`
pub fn page_frame_above<'a, M: 'a>(
    up: Option<Element<'a, M>>,
    header: Element<'a, M>,
    content: Element<'a, M>,
    buttons: Element<'a, M>,
) -> Element<'a, M> {
    let page = widget::container(page_frame(up, header, content));
    let space_s = theme::spacing().space_s;
    widget::column::with_capacity(2)
        .push(page.height(Length::Fill))
        .push(at_most(640.0, buttons).padding([space_s, 0]))
        .into()
}

/// The page that has one thing to say and one button: its title where every
/// page has it, then a symbol, what it says and the button, in the middle
/// of the room left
pub fn page_frame_with_one_thing<'a, M: 'static>(
    header: Element<'a, M>,
    symbol: &'static str,
    title: &'a str,
    caption: String,
    button: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let Spacing {
        space_xxs, space_m, ..
    } = theme::spacing();
    let thing = widget::column::with_capacity(4)
        .spacing(space_m)
        .align_x(Alignment::Center)
        .width(Length::Fill)
        .push(icon_disc(symbol, 72))
        .push(
            widget::column::with_capacity(2)
                .spacing(space_xxs)
                .align_x(Alignment::Center)
                .push(text::title3(title).center())
                .push(dim_caption(caption).wrapping(Wrapping::Word).center()),
        )
        .push(button);
    widget::column::with_capacity(3)
        .push(widget::space::vertical().height(space_xxs))
        .push(at_most(640.0, header))
        .push(in_the_middle(460.0, thing))
        .into()
}
