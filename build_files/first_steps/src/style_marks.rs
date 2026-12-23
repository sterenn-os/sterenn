// The marks of Sterenn OS's apps (style.rs): a thing's state on its icon's
// corner (a site added, a browser connected, a thing tried, a tool that
// needs a look), the tiles that carry them, and the tick of "all right" in
// front of a row. One look in every app (docs/interface.md, Marks): green
// is what is already there, the accent color stays for what one picks.

use super::{dim_caption, picked_ground, row_title, symbol, tile_style};
use cosmic::iced::core::text::{Ellipsize, EllipsizeHeightLimit};
use cosmic::iced::{Alignment, Color, Length};
use cosmic::widget::{self, text};
use cosmic::{Apply, Element, cosmic_theme, theme};

/// What a mark on an icon says
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// Can be added: "+" on a quiet gray, so that a page of them stays calm
    Add,
    /// Being added or removed: a spinner on the same gray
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

/// The quiet gray of a mark to add: the ground with a quarter of the words'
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

/// A button whose work is under way: as wide as with its words, grayed, a
/// spinner in their place, so that nothing moves beside it
pub fn button_at_work<'a, M: Clone + 'static>(label: impl Into<String>) -> Element<'a, M> {
    let cosmic_theme::Spacing {
        space_l, space_s, ..
    } = theme::spacing();
    let words = text::body(label.into()).class(theme::Text::Color(Color::TRANSPARENT));
    let spinner = widget::progress_bar::indeterminate_circular()
        .size(16.0)
        .apply(widget::container)
        .center(Length::Fill);
    cosmic::iced::widget::Stack::new()
        .push(words)
        .push(spinner)
        .apply(widget::container)
        .padding([0, space_s])
        .center_y(Length::Fixed(space_l.into()))
        .apply(widget::button::custom)
        .padding(0)
        .class(theme::Button::Standard)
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

/// How far a message got with the people it was for (the family board's
/// notes sent)
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Delivery {
    /// Left for them: not shown to them yet
    Sent,
    /// Shown to them (a notification, the window), not read yet
    Received,
    Read,
}

/// Before the caption that says how far a message got: one tick, sent. Two,
/// received, both dimmed like the caption. Two in the theme's green, read
pub fn delivery_tick<'a, M: 'a>(delivery: Delivery) -> Element<'a, M> {
    let name = match delivery {
        Delivery::Sent => "object-select-symbolic",
        Delivery::Received | Delivery::Read => "sterenn-received-symbolic",
    };
    symbol(name, 16)
        .apply(widget::container)
        .class(theme::Container::custom(move |theme| {
            let cosmic = theme.cosmic();
            let color = if delivery == Delivery::Read {
                cosmic.success_color()
            } else {
                // (the dimmed caption's color: style.rs)
                let mut color = cosmic.on_bg_color();
                color.alpha = 0.72;
                color
            };
            cosmic::iced::widget::container::Style {
                icon_color: Some(color.into()),
                ..Default::default()
            }
        }))
        .into()
}

/// A thing to add or already there, as a tile of a grid (Web apps, the
/// browsers of Downloads): its icon with its mark, its name and one line
/// under it. A tile already there looks picked.
pub fn mark_tile<'a, M: Clone + 'a>(
    icon: Element<'a, M>,
    name: String,
    caption: String,
    mark: Mark,
    on_press: Option<M>,
) -> Element<'a, M> {
    let space_s = theme::spacing().space_s;
    let one_line = Ellipsize::End(EllipsizeHeightLimit::Lines(1));
    let there = mark == Mark::Done;
    widget::row::with_capacity(2)
        .spacing(space_s)
        .align_y(Alignment::Center)
        .push(marked(icon, self::mark(mark, there)))
        .push(
            widget::column::with_capacity(2)
                .spacing(2)
                .push(row_title(name.clone()).ellipsize(one_line))
                .push(dim_caption(caption.clone()).ellipsize(one_line))
                .width(Length::Fill)
                .clip(true),
        )
        .padding([0, space_s])
        .height(Length::Fill)
        .apply(widget::button::custom)
        .class(tile_style(there))
        .padding(0)
        .width(Length::Fill)
        .height(Length::Fixed(TILE))
        .name(name)
        .description(caption)
        .on_press_maybe(on_press)
        .into()
}

/// A tile's height: an icon and two lines
pub const TILE: f32 = 54.0;

/// Tiles in lines of `per_line`, 12 px apart (the gaps of Install apps'
/// tiles). The last line keeps the others' widths
pub fn tile_grid<'a, M: 'a>(tiles: Vec<Element<'a, M>>, per_line: usize) -> Element<'a, M> {
    let space_xs = theme::spacing().space_xs;
    let mut grid = widget::column::with_capacity(tiles.len().div_ceil(per_line)).spacing(space_xs);
    let mut tiles = tiles.into_iter().peekable();
    while tiles.peek().is_some() {
        let mut line = widget::row::with_capacity(per_line).spacing(space_xs);
        let mut count = 0;
        for tile in tiles.by_ref().take(per_line) {
            line = line.push(tile);
            count += 1;
        }
        for _ in count..per_line {
            line = line.push(widget::space::horizontal().width(Length::Fill));
        }
        grid = grid.push(line);
    }
    grid.into()
}
