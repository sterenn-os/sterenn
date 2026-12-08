// The marks of Sterenn OS's apps (style.rs): a thing's state on its icon's
// corner (a site added, a thing tried, a tool that needs a look), and the
// tick of "all right" in front of a row. One look in every app
// (docs/interface.md, Marks): green is what is already there, the accent
// color stays for what one picks.

use super::{picked_ground, symbol};
use cosmic::iced::{Color, Length};
use cosmic::widget::{self, text};
use cosmic::{Apply, Element, theme};

/// What a mark on an icon says
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// Can be added: "+" on a quiet grey, so that a page of them stays calm
    Add,
    /// Being added or removed: a spinner on the same grey
    Working,
    /// Already there (added, installed, tried): a tick on the theme's green
    Done,
    /// Needs a look: "!" on the theme's warning color
    Attention,
}

/// A mark's size, the same everywhere (its symbol is 12 px)
pub const MARK: f32 = 18.0;

/// A mark, ringed with the ground it lies on so that it stands off the
/// icon: a list's or a tile's, tinted when the tile is picked
/// (`picked_ground`)
pub fn mark<'a, M: Clone + 'a>(mark: Mark, picked: bool) -> Element<'a, M> {
    let glyph: Element<'a, M> = match mark {
        Mark::Add => symbol("list-add-symbolic", 12).into(),
        Mark::Working => widget::progress_bar::indeterminate_circular()
            .size(11.0)
            .into(),
        Mark::Done => symbol("object-select-symbolic", 12).into(),
        Mark::Attention => text::caption("!")
            .size(12)
            .font(cosmic::font::bold())
            .into(),
    };
    glyph
        .apply(widget::container)
        .center(Length::Fixed(MARK))
        .class(theme::Container::custom(move |theme| {
            let cosmic = theme.cosmic();
            let component = &theme.current_container().component;
            let on: Color = component.on.into();
            let ground: Color = component.base.into();
            let ground = if picked {
                picked_ground(ground, cosmic.accent.base.into())
            } else {
                ground
            };
            let (disc, sign): (Color, Color) = match mark {
                // (the words' color, a quarter of it on the ground: the
                // "+" keeps more than 4.5:1 on it)
                Mark::Add | Mark::Working => (quiet(ground, on), on),
                Mark::Done => (cosmic.success_color().into(), cosmic.bg_color().into()),
                Mark::Attention => (cosmic.warning_color().into(), cosmic.bg_color().into()),
            };
            cosmic::iced::widget::container::Style {
                icon_color: Some(sign),
                text_color: Some(sign),
                background: Some(disc.into()),
                border: cosmic::iced::Border {
                    color: ground,
                    width: 2.0,
                    radius: (MARK / 2.0).into(),
                },
                ..Default::default()
            }
        }))
        .into()
}

/// The quiet grey of a mark to add: the ground with a quarter of the words'
/// color, opaque so that the icon does not show through
fn quiet(ground: Color, words: Color) -> Color {
    let mix = |ground: f32, words: f32| ground * 0.76 + words * 0.24;
    let mut quiet = words;
    quiet.r = mix(ground.r, words.r);
    quiet.g = mix(ground.g, words.g);
    quiet.b = mix(ground.b, words.b);
    quiet.a = 1.0;
    quiet
}

/// An icon with a mark in its square's bottom right corner
pub fn marked<'a, M: Clone + 'a>(icon: Element<'a, M>, mark: Element<'a, M>) -> Element<'a, M> {
    cosmic::iced::widget::Stack::new()
        .push(icon)
        .push(
            mark.apply(widget::container)
                .align_right(Length::Fill)
                .align_bottom(Length::Fill),
        )
        .into()
}

/// A symbol with the mark of a warning in its square's top right corner
/// (Control Center's rows): not the color alone
pub fn warned<'a, M: Clone + 'a>(icon: Element<'a, M>) -> Element<'a, M> {
    cosmic::iced::widget::Stack::new()
        .push(icon)
        .push(
            self::mark(Mark::Attention, false)
                .apply(widget::container)
                .align_right(Length::Fill)
                .align_top(Length::Fill),
        )
        .into()
}

/// "All right", "done" in front of a row: a tick in a circle, in the
/// theme's green, as big as the list's other symbols
pub fn done_icon<'a, M: 'a>(size: u16) -> Element<'a, M> {
    symbol("emblem-default-symbolic", size)
        .apply(widget::container)
        .class(theme::Container::custom(|theme| {
            cosmic::iced::widget::container::Style {
                icon_color: Some(theme.cosmic().success_color().into()),
                ..Default::default()
            }
        }))
        .into()
}

/// A tick in the theme's green before a line of words (a tile's apps
/// already there), as big as the caption
pub fn done_tick<'a, M: 'a>() -> Element<'a, M> {
    symbol("object-select-symbolic", 12)
        .apply(widget::container)
        .class(theme::Container::custom(|theme| {
            cosmic::iced::widget::container::Style {
                icon_color: Some(theme.cosmic().success_color().into()),
                ..Default::default()
            }
        }))
        .into()
}
