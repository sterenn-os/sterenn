// Capsule of the day: the window's look (capsule.rs). The capsule's page
// (its picture, title, two sentences and credit, and Set as wallpaper), the
// album, and the settings.

use crate::{
    App, Message, PER_PAGE, Page, capsule_data, date_words,
    i18n::{tr, tr_n},
    style,
};
use cosmic::iced::core::text::Wrapping;
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, settings, text};
use cosmic::{Apply, Element, cosmic_theme, theme};

pub const TEXTS: &[&str] = &[
    // Said by the screen reader on the album's tile shown (style::chosen_name)
    "{}, current choice",
    "My album",
    "Settings…",
    "Help on this app",
    "{date}. A picture of space each day you sign in.",
    "{date}. Capsule {n} of {total}.",
    "{date}. Your album is complete.",
    "A picture of space each day you sign in.",
    "This is your wallpaper.",
    "{count} capsule out of {total}. A new one each day you sign in.",
    "{count} capsules out of {total}. A new one each day you sign in.",
    "{total} capsules. Your album is complete.",
    "More recent capsules",
    "Earlier capsules",
    "Settings",
    "Tell me when a new capsule is there",
    "One notification, the first time you sign in that day.",
    "About the pictures",
    "They come from NASA and from ESA (the Hubble and Webb telescopes). Each one shows its credit. Sterenn OS cut them to the shape of the screen.",
    "ESA’s pictures are shared under the Creative Commons Attribution 4.0 license (CC BY 4.0). NASA and ESA have no part in Sterenn OS.",
    "Close",
];

/// The picture shown, and the album's small copies (their files are twice
/// these sizes)
const PICTURE: (u16, u16) = (640, 360);
const TILE: (u16, u16) = (135, 90);

/// A page: its way up, its header, its content, in a column of 640 px that
/// scrolls if the window is made smaller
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

/// A sentence that starts with a day's name: "lundi" opens it as "Lundi"
fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// Under the title: the day the capsule arrived, and where it stands
fn caption(app: &App) -> String {
    caption_of(&app.days, app.shown, capsule_data::all().len())
}

/// The caption of capsule `shown` among the days they arrived, `total` in all
fn caption_of(days: &[String], shown: usize, total: usize) -> String {
    let text = if shown + 1 < days.len().max(1) {
        tr("{date}. Capsule {n} of {total}.")
    } else if days.len() >= total {
        tr("{date}. Your album is complete.")
    } else {
        tr("{date}. A picture of space each day you sign in.")
    };
    match days.get(shown).and_then(|day| date_words(day)) {
        Some(date) => capitalized(
            &text
                .replace("{date}", &date)
                .replace("{n}", &(shown + 1).to_string())
                .replace("{total}", &total.to_string()),
        ),
        // (no date read from the clock: the capsule, not recorded)
        None => tr("A picture of space each day you sign in.").to_owned(),
    }
}

pub fn capsule(app: &App) -> Element<'_, Message> {
    let cosmic_theme::Spacing {
        space_xxs,
        space_xs,
        space_s,
        ..
    } = theme::spacing();
    let capsule = app.capsule();
    let picture = widget::image(widget::image::Handle::from_path(capsule.picture()))
        .width(PICTURE.0)
        .height(PICTURE.1)
        .border_radius(theme::active().cosmic().corner_radii.radius_s);
    // Set as wallpaper, or the tick once it is: the row keeps its height
    let set: Element<'_, Message> = if app.is_wallpaper() {
        widget::row::with_capacity(2)
            .spacing(4)
            .align_y(Alignment::Center)
            .push(style::done_tick())
            .push(style::dim_caption(tr("This is your wallpaper.")))
            .into()
    } else {
        widget::button::standard(tr("Set as wallpaper"))
            .on_press(Message::Wallpaper)
            .into()
    };
    let title = widget::row::with_capacity(2)
        .spacing(space_s)
        .align_y(Alignment::Center)
        .height(32)
        .push(style::row_title(tr(capsule.title)).width(Length::Fill))
        .push(set);
    // (tight: three lines of German under a two-line caption still fit
    // the smallest screen without a scroll bar)
    let words = widget::column::with_capacity(2)
        .spacing(space_xs)
        .push(title)
        .push(
            widget::column::with_capacity(2)
                .spacing(space_xxs)
                .push(text::body(tr(capsule.text)).wrapping(Wrapping::Word))
                .push(style::dim_caption(capsule.credit_line()).wrapping(Wrapping::Word)),
        );
    let actions = widget::row::with_capacity(3)
        .spacing(space_xs)
        .push(widget::button::standard(tr("My album")).on_press(Message::Page(Page::Album)))
        .push(widget::button::standard(tr("Settings…")).on_press(Message::Settings))
        .push(style::help_button(tr("Help on this app"), Message::Help));
    let header = style::page_header_with(
        style::icon_disc("camera-photo-symbolic", 44),
        tr("Capsule of the day"),
        vec![
            style::dim_caption(caption(app))
                .wrapping(Wrapping::Word)
                .into(),
        ],
        Some(actions.into()),
    );
    // An older one, opened from the album, goes back to it
    let up = app
        .older()
        .then(|| style::up_link(tr("My album"), Some(Message::Page(Page::Album))));
    frame(
        up,
        header,
        widget::column::with_capacity(2)
            .spacing(space_xs)
            .push(picture)
            .push(words)
            .into(),
    )
}

/// The capsules received, the most recent first, twelve to a page
pub fn album(app: &App) -> Element<'_, Message> {
    let cosmic_theme::Spacing {
        space_xxs,
        space_xs,
        ..
    } = theme::spacing();
    let all = capsule_data::all();
    let received = app.received();
    // Newest first: the place in this list of each capsule received
    let newest: Vec<usize> = (0..received).rev().collect();
    let first = app.turned * PER_PAGE;
    let shown = newest.get(first..).unwrap_or_default();
    let shown = &shown[..shown.len().min(PER_PAGE)];
    let mut grid = widget::column::with_capacity(3).spacing(space_xs);
    for line in shown.chunks(4) {
        let mut tiles = widget::row::with_capacity(4).spacing(space_xs);
        for &n in line {
            let capsule = &all[n];
            let tile = widget::column::with_capacity(2)
                .spacing(space_xxs)
                .push(
                    widget::image(widget::image::Handle::from_path(capsule.thumb()))
                        .width(TILE.0)
                        .height(TILE.1),
                )
                .push(
                    text::caption(tr(capsule.title))
                        .wrapping(Wrapping::Word)
                        .center()
                        .width(Length::Fill)
                        .height(34),
                );
            tiles = tiles.push(
                widget::button::custom(tile)
                    .class(style::tile_style(n == app.shown))
                    .padding(8)
                    .width(151)
                    .name(style::chosen_name(tr(capsule.title), n == app.shown))
                    .on_press(Message::Open(n)),
            );
        }
        grid = grid.push(tiles);
    }
    let total = all.len();
    let count = if app.days.len() >= total {
        tr("{total} capsules. Your album is complete.").to_owned()
    } else {
        tr_n(
            "{count} capsule out of {total}. A new one each day you sign in.",
            "{count} capsules out of {total}. A new one each day you sign in.",
            received as u64,
        )
        .replace("{count}", &received.to_string())
    }
    .replace("{total}", &total.to_string());
    // Past twelve: the pages, as the sky's hours
    let pages = app.pages();
    let pager: Option<Element<'_, Message>> = (pages > 1).then(|| {
        let at = format!("{} / {pages}", app.turned + 1);
        widget::row::with_capacity(3)
            .spacing(space_xs)
            .align_y(Alignment::Center)
            .push(
                widget::button::icon(widget::icon::from_name("go-previous-symbolic"))
                    .name(tr("More recent capsules"))
                    .on_press_maybe((app.turned > 0).then_some(Message::Turn(-1))),
            )
            .push(text::body(at).center().width(56))
            .push(
                widget::button::icon(widget::icon::from_name("go-next-symbolic"))
                    .name(tr("Earlier capsules"))
                    .on_press_maybe((app.turned + 1 < pages).then_some(Message::Turn(1))),
            )
            .into()
    });
    let header = style::page_header_with(
        style::icon_disc("emblem-photos-symbolic", 44),
        tr("My album"),
        vec![style::dim_caption(count).wrapping(Wrapping::Word).into()],
        pager,
    );
    frame(
        Some(style::up_link(
            tr("Capsule of the day"),
            Some(Message::Today),
        )),
        header,
        grid.into(),
    )
}

pub fn settings_dialog(app: &App) -> Element<'_, Message> {
    let cosmic_theme::Spacing {
        space_xxs, space_s, ..
    } = theme::spacing();
    let title = tr("Tell me when a new capsule is there");
    let tell = style::switch_row(
        settings::item_row(vec![
            widget::column::with_capacity(2)
                .spacing(2)
                .push(style::row_title(title))
                .push(
                    style::dim_caption(tr(
                        "One notification, the first time you sign in that day.",
                    ))
                    .wrapping(Wrapping::Word),
                )
                .width(Length::Fill)
                .into(),
            widget::toggler(app.tell).on_toggle(Message::Tell).into(),
        ])
        .spacing(space_s),
        title,
        Some(Message::Tell(!app.tell)),
    );
    let about = settings::section().title(tr("About the pictures")).add(
        widget::column::with_capacity(2)
            .spacing(space_xxs)
            .push(
                text::body(tr("They come from NASA and from ESA (the Hubble and Webb telescopes). Each one shows its credit. Sterenn OS cut them to the shape of the screen."))
                    .wrapping(Wrapping::Word),
            )
            .push(
                style::dim_caption(tr("ESA’s pictures are shared under the Creative Commons Attribution 4.0 license (CC BY 4.0). NASA and ESA have no part in Sterenn OS."))
                    .wrapping(Wrapping::Word),
            ),
    );
    widget::dialog()
        .title(tr("Settings"))
        .control(
            widget::column::with_capacity(2)
                .spacing(space_s)
                .push(settings::section().add(tell))
                .push(about),
        )
        .primary_action(widget::button::standard(tr("Close")).on_press(Message::Close))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captions() {
        let days: Vec<String> = ["2026-12-09", "2026-12-14"].map(String::from).to_vec();
        assert_eq!(
            caption_of(&days, 1, 60),
            "Monday, December 14. A picture of space each day you sign in."
        );
        assert_eq!(
            caption_of(&days, 0, 60),
            "Wednesday, December 9. Capsule 1 of 60."
        );
        assert_eq!(
            caption_of(&days, 1, 2),
            "Monday, December 14. Your album is complete."
        );
        // Today's capsule when the clock could not be read
        assert_eq!(
            caption_of(&[], 0, 60),
            "A picture of space each day you sign in."
        );
    }
}
