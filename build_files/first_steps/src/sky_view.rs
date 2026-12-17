// Tonight's sky: the window's look (sky.rs). Tonight's page with the chart
// and the three things to look for; the notebook; a sight's dialog; the
// settings.

use crate::sky_chart::{self, Chart};
use crate::sky_data::towns;
use crate::sky_sights::{Kind, Sight, Tab};
use crate::sky_tonight::{self, Seen, Towards};
use crate::{App, Message, Page, i18n::fill, i18n::tr, style};
use cosmic::iced::core::text::Wrapping;
use cosmic::iced::widget::canvas;
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, settings, text};
use cosmic::{Apply, Element, cosmic_theme, theme};

pub const TEXTS: &[&str] = &[
    // Said by the screen reader on the chosen tab (style::Tabs)
    "{}, current choice",
    "Notebook",
    "Settings…",
    "Help on this app",
    "Earlier",
    "Later",
    "To see tonight",
    "I saw it",
    "Seen tonight. It is in your notebook.",
    "The constellation of your wallpaper.",
    "In the north",
    "In the north-east",
    "In the east",
    "In the south-east",
    "In the south",
    "In the south-west",
    "In the west",
    "In the north-west",
    "High overhead",
    "{place}, all evening.",
    "{place}, until {}.",
    "{place}, from {}.",
    "The sky stays too light tonight to see the stars.",
    "Observation notebook",
    "{seen} of {total} seen from {place}.",
    "Note a sight on an evening when it is in the sky.",
    "Moon and planets",
    "Stars",
    "Constellations",
    "Special sights",
    "The constellation of this edition",
    "Seen",
    "Not seen yet",
    "Tonight",
    "In your notebook",
    "Not seen yet.",
    "Seen tonight.",
    "Seen on {}.",
    "Remove",
    "Close",
    "Back in the evening sky around {}.",
    "Back in the evening sky in a few days.",
    "Back in the evening sky later this month.",
    "Not in the evening sky from {}.",
    "Settings",
    "The sky is computed for a town, found from the computer’s time zone. The place stays on this computer: nothing is sent.",
    "A town",
    "No town of that name in the list.",
    "Tell me on special evenings",
    "A notification for shooting stars or the Moon next to a planet.",
];

/// The town's field, which Settings… gives the keyboard to
pub const TOWN: &str = "sky-town";

const NOTEBOOK_SVG: &[u8] = include_bytes!("../sky/notebook.svg");
const METEOR_SVG: &[u8] = include_bytes!("../sky/meteor.svg");
const PLANET_SVG: &[u8] = include_bytes!("../sky/planet.svg");

pub fn tab_name(tab: Tab) -> &'static str {
    match tab {
        Tab::MoonAndPlanets => tr("Moon and planets"),
        Tab::Stars => tr("Stars"),
        Tab::Constellations => tr("Constellations"),
        Tab::Special => tr("Special sights"),
    }
}

fn svg_symbol<'a>(bytes: &'static [u8], size: u16) -> Element<'a, Message> {
    widget::icon::from_svg_bytes(bytes)
        .symbolic(true)
        .apply(widget::icon)
        .size(size)
        .into()
}

/// A sight's symbol at the start of its row
fn symbol_of<'a>(app: &App, sight: &Sight) -> Element<'a, Message> {
    match sight.kind {
        Kind::Shower(..) => svg_symbol(METEOR_SVG, 24),
        Kind::Planet(_) => svg_symbol(PLANET_SVG, 24),
        Kind::Moon(_) | Kind::Earthshine | Kind::MoonNearPlanet => {
            style::symbol("weather-clear-night-symbolic", 24).into()
        }
        _ if app.edition == Some(sight.id) => style::symbol("starred-symbolic", 24).into(),
        _ => style::symbol("non-starred-symbolic", 24).into(),
    }
}

fn two_lines<'a>(first: impl Into<String>, caption: String) -> Element<'a, Message> {
    widget::column::with_capacity(2)
        .spacing(2)
        .push(style::row_title(first.into()))
        .push(style::dim_caption(caption).wrapping(Wrapping::Word))
        .width(Length::Fill)
        .into()
}

fn place_words(towards: Towards) -> &'static str {
    match towards {
        Towards::North => tr("In the north"),
        Towards::NorthEast => tr("In the north-east"),
        Towards::East => tr("In the east"),
        Towards::SouthEast => tr("In the south-east"),
        Towards::South => tr("In the south"),
        Towards::SouthWest => tr("In the south-west"),
        Towards::West => tr("In the west"),
        Towards::NorthWest => tr("In the north-west"),
        Towards::Overhead => tr("High overhead"),
    }
}

/// "In the south-west, until 00:30.": where it is at its highest, and
/// when
fn where_and_when(app: &App, seen: &Seen) -> String {
    let place = place_words(sky_tonight::towards(seen.best));
    let text = if seen.from_dusk && seen.to_end {
        tr("{place}, all evening.").to_owned()
    } else if seen.from_dusk {
        fill(tr("{place}, until {}."), &app.here.clock(seen.last))
    } else {
        fill(tr("{place}, from {}."), &app.here.clock(seen.first))
    };
    text.replace("{place}", place)
}

/// A page of the window: 640 px wide, its header, then its content
fn frame<'a>(
    up: Option<Element<'a, Message>>,
    header: Element<'a, Message>,
    content: Element<'a, Message>,
) -> Element<'a, Message> {
    let cosmic_theme::Spacing {
        space_xxs,
        space_m,
        space_l,
        ..
    } = theme::spacing();
    let top = match up {
        Some(up) => style::below_up_link(up, header),
        None => widget::column::with_capacity(2)
            .push(widget::space::vertical().height(space_xxs))
            .push(header)
            .into(),
    };
    widget::column::with_capacity(4)
        .push(top)
        .push(widget::space::vertical().height(space_m))
        .push(content)
        .push(widget::space::vertical().height(space_l))
        .max_width(640.0)
        .width(640.0)
        .apply(widget::container)
        .center_x(Length::Fill)
        .apply(widget::scrollable)
        .id(widget::Id::new(sterenn_apps::page_keys::PAGE))
        .into()
}

pub fn home(app: &App) -> Element<'_, Message> {
    let cosmic_theme::Spacing {
        space_xs,
        space_s,
        space_m,
        ..
    } = theme::spacing();
    let views = widget::segmented_control::horizontal(&app.views)
        .style(style::tabs())
        .button_padding([2, 0, 2, 0])
        .on_activate(Message::View)
        .width(Length::Fill);
    let last = app.hours.len().saturating_sub(1);
    let clock = app
        .hours
        .get(app.hour)
        .map(|hour| app.here.clock(*hour))
        .unwrap_or_default();
    let hour = widget::row::with_capacity(3)
        .spacing(space_xs)
        .align_y(Alignment::Center)
        .push(
            widget::button::icon(widget::icon::from_name("go-previous-symbolic"))
                .name(tr("Earlier"))
                .on_press_maybe((app.hour > 0).then_some(Message::Hour(-1))),
        )
        .push(text::body(clock).center().width(48))
        .push(
            widget::button::icon(widget::icon::from_name("go-next-symbolic"))
                .name(tr("Later"))
                .on_press_maybe((app.hour < last).then_some(Message::Hour(1))),
        );
    let bar = widget::row::with_capacity(2)
        .spacing(space_m)
        .align_y(Alignment::Center)
        .push(views)
        .push(hour);
    let chart = canvas(Chart(&app.scene))
        .width(sky_chart::WIDTH)
        .height(sky_chart::HEIGHT);
    let mut list = settings::section().title(tr("To see tonight"));
    if app.evening.is_empty() {
        list = list.add(settings::item_row(vec![
            style::dim_caption(tr("The sky stays too light tonight to see the stars."))
                .wrapping(Wrapping::Word)
                .into(),
        ]));
    }
    for sight in &app.rows {
        list = list.add(row(app, sight));
    }
    let actions = widget::row::with_capacity(3)
        .spacing(space_xs)
        .push(widget::button::standard(tr("Notebook")).on_press(Message::Page(Page::Notebook)))
        .push(widget::button::standard(tr("Settings…")).on_press(Message::Settings))
        .push(style::help_button(tr("Help on this app"), Message::Help));
    let header = style::page_header_with(
        style::icon_disc("weather-clear-night-symbolic", 44),
        tr("Tonight’s sky"),
        vec![
            style::dim_caption(app.caption())
                .wrapping(Wrapping::Word)
                .into(),
        ],
        Some(actions.into()),
    );
    frame(
        None,
        header,
        widget::column::with_capacity(3)
            .spacing(space_s)
            .push(bar)
            .push(chart)
            .push(list)
            .into(),
    )
}

/// A sight to look for: its symbol, its name, what it looks like and where,
/// and one button: Show, then I saw it; once noted, a green tick
fn row<'a>(app: &'a App, sight: &'static Sight) -> Element<'a, Message> {
    let space_s = theme::spacing().space_s;
    let name = tr(sight.name);
    let words: Element<'a, Message> = if app.noted_tonight(sight.id) {
        widget::column::with_capacity(2)
            .spacing(2)
            .push(style::row_title(name))
            .push(
                widget::row::with_capacity(2)
                    .spacing(4)
                    .align_y(Alignment::Center)
                    .push(style::done_tick())
                    .push(
                        style::dim_caption(tr("Seen tonight. It is in your notebook."))
                            .wrapping(Wrapping::Word),
                    ),
            )
            .width(Length::Fill)
            .into()
    } else {
        let look = if app.edition == Some(sight.id) {
            tr("The constellation of your wallpaper.")
        } else {
            tr(sight.look)
        };
        let place = sky_tonight::seen(sight, &app.evening).map(|seen| where_and_when(app, &seen));
        let caption: Vec<&str> = [look, place.as_deref().unwrap_or_default()]
            .into_iter()
            .filter(|words| !words.is_empty())
            .collect();
        two_lines(name, caption.join(" "))
    };
    let shown = app.shown.is_some_and(|shown| shown.id == sight.id);
    let button: Element<'a, Message> = if shown && !app.noted_tonight(sight.id) {
        widget::button::suggested(tr("I saw it"))
            .on_press(Message::Saw(sight.id))
            .into()
    } else {
        widget::button::standard(tr("Show"))
            .on_press(Message::Show(sight.id))
            .into()
    };
    settings::item_row(vec![symbol_of(app, sight), words, button])
        .spacing(space_s)
        .into()
}

/// A hollow ring: not seen yet
fn ring<'a>() -> Element<'a, Message> {
    widget::container(widget::space::horizontal().width(0))
        .width(16)
        .height(16)
        .class(theme::Container::custom(|theme| {
            let on: cosmic::iced::Color = theme.current_container().component.on.into();
            cosmic::iced::widget::container::Style {
                border: cosmic::iced::Border {
                    color: cosmic::iced::Color { a: 0.45, ..on },
                    width: 1.5,
                    radius: 8.0.into(),
                },
                ..Default::default()
            }
        }))
        .into()
}

pub fn notebook(app: &App) -> Element<'_, Message> {
    let cosmic_theme::Spacing {
        space_xs, space_s, ..
    } = theme::spacing();
    let tabs = widget::segmented_control::horizontal(&app.tabs)
        .style(style::tabs())
        .button_padding([2, 0, 2, 0])
        .on_activate(Message::Tab)
        .width(Length::Fill);
    let tile = |sight: &'static Sight| -> Element<'_, Message> {
        let seen = app.notebook.contains_key(sight.id);
        let mark = if seen { style::done_icon(16) } else { ring() };
        let ours = app.edition == Some(sight.id);
        let words: Element<'_, Message> = if ours {
            widget::row::with_capacity(2)
                .spacing(6)
                .align_y(Alignment::Center)
                .push(text::body(tr(sight.name)))
                .push(style::symbol("starred-symbolic", 14))
                .into()
        } else {
            text::body(tr(sight.name)).into()
        };
        let mut said = format!(
            "{}, {}",
            tr(sight.name),
            if seen { tr("Seen") } else { tr("Not seen yet") }
        );
        if ours {
            said = format!("{said}, {}", tr("The constellation of this edition"));
        }
        widget::button::custom(
            widget::row::with_capacity(2)
                .spacing(space_xs)
                .align_y(Alignment::Center)
                .push(mark)
                .push(words)
                .apply(widget::container)
                .center_y(Length::Fill),
        )
        .class(style::tile_style(false))
        .padding([0, 12])
        .height(40)
        .width(Length::Fill)
        .name(said)
        .on_press(Message::Open(sight.id))
        .into()
    };
    let sights: Vec<&'static Sight> = app
        .reachable
        .iter()
        .filter(|sight| sight.tab == app.tab)
        .copied()
        .collect();
    let mut grid = widget::column::with_capacity(sights.len().div_ceil(3)).spacing(8);
    for line in sights.chunks(3) {
        let mut tiles = widget::row::with_capacity(3).spacing(8);
        for sight in line {
            tiles = tiles.push(tile(sight));
        }
        for _ in line.len()..3 {
            tiles = tiles.push(widget::space::horizontal().width(Length::Fill));
        }
        grid = grid.push(tiles);
    }
    let seen = app
        .reachable
        .iter()
        .filter(|sight| app.notebook.contains_key(sight.id))
        .count();
    let count = tr("{seen} of {total} seen from {place}.")
        .replace("{seen}", &seen.to_string())
        .replace("{total}", &app.reachable.len().to_string())
        .replace("{place}", &app.town);
    let caption = format!(
        "{count} {}",
        tr("Note a sight on an evening when it is in the sky.")
    );
    let header = style::page_header_with(
        disc(svg_symbol(NOTEBOOK_SVG, 22)),
        tr("Observation notebook"),
        vec![style::dim_caption(caption).wrapping(Wrapping::Word).into()],
        None,
    );
    frame(
        Some(style::up_link(
            tr("Tonight’s sky"),
            Some(Message::Page(Page::Home)),
        )),
        header,
        widget::column::with_capacity(2)
            .spacing(space_s)
            .push(tabs)
            .push(grid)
            .into(),
    )
}

/// A symbol of our own on the accent disc of the page headers
fn disc<'a>(symbol: Element<'a, Message>) -> Element<'a, Message> {
    widget::container(symbol)
        .center(44)
        .class(theme::Container::custom(|theme| {
            let cosmic = theme.cosmic();
            cosmic::iced::widget::container::Style {
                icon_color: Some(cosmic.accent.on.into()),
                background: Some(cosmic::iced::Background::Color(cosmic.accent.base.into())),
                border: cosmic::iced::Border {
                    radius: 22.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        }))
        .into()
}

/// A sight: its two sentences, its constellation drawn, where it is
/// tonight, and the notebook
pub fn sight_dialog<'a>(app: &'a App, sight: &'static Sight) -> Option<Element<'a, Message>> {
    let space_s = theme::spacing().space_s;
    let seen = sky_tonight::seen(sight, &app.evening);
    let tonight: Element<'a, Message> = match &seen {
        Some(seen) => settings::item_row(vec![
            style::symbol("weather-clear-night-symbolic", 24).into(),
            two_lines(tr("Tonight"), where_and_when(app, seen)),
            widget::button::standard(tr("Show"))
                .on_press(Message::Show(sight.id))
                .into(),
        ])
        .spacing(space_s)
        .into(),
        None => {
            let words = match app.next {
                Some(days) => app.back_in(days),
                None => fill(tr("Not in the evening sky from {}."), &app.town),
            };
            settings::item_row(vec![
                style::symbol("weather-clear-night-symbolic", 24).into(),
                two_lines(tr("Tonight"), words),
            ])
            .spacing(space_s)
            .into()
        }
    };
    let noted = app.notebook.get(sight.id);
    let in_notebook = match noted {
        None => tr("Not seen yet.").to_owned(),
        Some(date) if *date == app.tonight_key() => tr("Seen tonight.").to_owned(),
        Some(date) => fill(tr("Seen on {}."), &app.noted_on(date)),
    };
    let mut notebook_row = vec![
        svg_symbol(NOTEBOOK_SVG, 24),
        two_lines(tr("In your notebook"), in_notebook),
    ];
    if noted.is_some() {
        notebook_row.push(
            widget::button::standard(tr("Remove"))
                .on_press(Message::Remove(sight.id))
                .into(),
        );
    }
    let rows = settings::section()
        .add(tonight)
        .add(settings::item_row(notebook_row).spacing(space_s));
    let mut control = widget::column::with_capacity(2).spacing(space_s);
    if let Some(picture) = sky_chart::figure(sight, 300.0, 170.0) {
        control = control.push(
            widget::svg(widget::svg::Handle::from_memory(picture))
                .width(300)
                .height(170)
                .apply(widget::container)
                .center_x(Length::Fill),
        );
    }
    let can_note = seen.is_some() && !app.noted_tonight(sight.id);
    let dialog = widget::dialog()
        .title(tr(sight.name))
        .body(tr(sight.about))
        .control(control.push(rows));
    let dialog = if can_note {
        dialog
            .primary_action(
                widget::button::suggested(tr("I saw it")).on_press(Message::Saw(sight.id)),
            )
            .secondary_action(widget::button::standard(tr("Close")).on_press(Message::Close))
    } else {
        dialog.primary_action(widget::button::standard(tr("Close")).on_press(Message::Close))
    };
    Some(dialog.into())
}

/// The town, and the special evenings' switch. Each change applies at once.
pub fn settings_dialog(app: &App) -> Element<'_, Message> {
    let cosmic_theme::Spacing {
        space_xs, space_s, ..
    } = theme::spacing();
    // (the town shown is picked already: its row does nothing)
    let town_row = |name: String, picked: bool, at: Option<usize>| {
        let message = at.map(Message::Town);
        let pick = message
            .clone()
            .unwrap_or(Message::Search(app.search.clone()));
        style::switch_row(
            settings::item_row(vec![
                text::body(name.clone()).width(Length::Fill).into(),
                widget::radio("", true, picked.then_some(true), move |_| pick.clone()).into(),
            ])
            .spacing(space_s),
            name,
            message,
        )
    };
    let towns = towns();
    let mut found = settings::section();
    if app.search.trim().is_empty() {
        found = found.add(town_row(app.town.clone(), true, None));
    } else {
        let matches = towns.search(&app.search);
        if matches.is_empty() {
            found = found.add(settings::item_row(vec![
                style::dim_caption(tr("No town of that name in the list.")).into(),
            ]));
        }
        for (at, town) in matches.into_iter().enumerate() {
            let name = format!("{}, {}", town.name(), towns.country(town.country));
            found = found.add(town_row(name, false, Some(at)));
        }
    }
    let field: Element<'_, Message> = style::text_field(tr("A town"), app.search.as_str())
        .id(widget::Id::new(TOWN))
        .on_input(Message::Search)
        .into();
    let title = tr("Tell me on special evenings");
    let special = style::switch_row(
        settings::item_row(vec![
            two_lines(
                title,
                tr("A notification for shooting stars or the Moon next to a planet.").to_owned(),
            ),
            widget::toggler(app.settings.special)
                .on_toggle(Message::Special)
                .into(),
        ])
        .spacing(space_s),
        title,
        Some(Message::Special(!app.settings.special)),
    );
    let control = widget::column::with_capacity(4)
        .spacing(space_xs)
        .push(field)
        .push(found)
        .push(widget::space::vertical().height(4))
        .push(settings::section().add(special));
    widget::dialog()
        .title(tr("Settings"))
        .body(tr(
            "The sky is computed for a town, found from the computer’s time zone. The place stays on this computer: nothing is sent.",
        ))
        .control(control)
        .primary_action(widget::button::suggested(tr("Close")).on_press(Message::Close))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sky_sights::SIGHTS;

    #[test]
    fn every_sight_in_a_tab() {
        for tab in crate::sky_sights::TABS {
            assert!(
                SIGHTS.iter().any(|sight| sight.tab == tab),
                "{}",
                tab_name(tab)
            );
        }
    }
}
