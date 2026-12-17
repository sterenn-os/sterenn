// Explorer's missions: the window's look (missions.rs). The home page with
// the constellation and its missions, a mission's page with its steps, the
// dialog of a star lit. The figure is a picture (SVG): a canvas in a dialog
// showed an older drawing.

use super::data::{Constellation, Step};
use super::{Message, Missions, Page};
use crate::i18n::{fill, tr, tr_n};
use crate::style;
use cosmic::iced::core::text::Wrapping;
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, settings, svg, text};
use cosmic::{Apply, Element, cosmic_theme, theme};

/// The night of the release wallpapers, darker at the top (as Tonight's
/// sky's figures)
const NIGHT: [(f32, &str); 3] = [(0.0, "#080f2a"), (0.7, "#101d48"), (1.0, "#1b2f68")];
/// The figure's lines, and the stars' light
const LINE: &str = "#9ec4ff";
const STAR: &str = "#fffcf2";
/// A star not lit yet: the night's color, ringed
const UNLIT: &str = "#0c163a";

/// The figure, its stars lit or not (in the missions' order); the last
/// star, the edition's, with its rays once lit
pub fn figure(constellation: &Constellation, lit: &[bool], width: f32, height: f32) -> svg::Handle {
    let stars = constellation.stars;
    let (mut left, mut right, mut bottom, mut top) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    for (x, y, _) in stars {
        left = left.min(*x);
        right = right.max(*x);
        bottom = bottom.min(*y);
        top = top.max(*y);
    }
    let margin = 28.0;
    let scale = ((width - 2.0 * margin) / (right - left).max(1e-6))
        .min((height - 2.0 * margin) / (top - bottom).max(1e-6));
    let place = |at: usize| {
        let (x, y, _) = stars[at];
        (
            width / 2.0 + (x - (left + right) / 2.0) * scale,
            height / 2.0 - (y - (top + bottom) / 2.0) * scale,
        )
    };
    let alight = |at: usize| lit.get(at).copied().unwrap_or(false);
    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}"><defs><linearGradient id="night" x1="0" y1="0" x2="0" y2="1">"#
    );
    for (at, color) in NIGHT {
        svg.push_str(&format!(r#"<stop offset="{at}" stop-color="{color}"/>"#));
    }
    svg.push_str(&format!(
        r#"</linearGradient></defs><rect width="{width}" height="{height}" rx="8" fill="url(#night)"/>"#
    ));
    for (a, b) in constellation.lines {
        let ((x1, y1), (x2, y2)) = (place(*a), place(*b));
        let (stroke, opacity) = if alight(*a) && alight(*b) {
            (1.4, 0.9)
        } else {
            (1.0, 0.24)
        };
        svg.push_str(&format!(
            r#"<line x1="{x1:.1}" y1="{y1:.1}" x2="{x2:.1}" y2="{y2:.1}" stroke="{LINE}" stroke-opacity="{opacity}" stroke-width="{stroke}" stroke-linecap="round"/>"#
        ));
    }
    let last = stars.len().saturating_sub(1);
    for (at, (_, _, magnitude)) in stars.iter().enumerate() {
        let (x, y) = place(at);
        if !alight(at) {
            svg.push_str(&format!(
                r#"<circle cx="{x:.1}" cy="{y:.1}" r="4.5" fill="{UNLIT}" stroke="{LINE}" stroke-opacity="0.5" stroke-width="1.2"/>"#
            ));
            continue;
        }
        let r = (4.6 - 0.45 * magnitude).max(2.6);
        if at == last {
            let reach = 16.0;
            svg.push_str(&format!(
                r##"<path d="M{:.1} {y:.1}H{:.1}M{x:.1} {:.1}V{:.1}" stroke="#ffffff" stroke-opacity="0.55" stroke-width="1"/>"##,
                x - reach,
                x + reach,
                y - reach,
                y + reach
            ));
        }
        for (grow, opacity) in [(2.4, 0.10), (1.6, 0.14), (1.0, 1.0)] {
            svg.push_str(&format!(
                r#"<circle cx="{x:.1}" cy="{y:.1}" r="{:.2}" fill="{STAR}" fill-opacity="{opacity}"/>"#,
                r * grow
            ));
        }
    }
    svg.push_str("</svg>");
    svg::Handle::from_memory(svg.into_bytes())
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

fn two_lines<'a>(title: impl Into<String>, caption: String) -> Element<'a, Message> {
    widget::column::with_capacity(2)
        .spacing(2)
        .push(style::row_title(title.into()))
        .push(style::dim_caption(caption).wrapping(Wrapping::Word))
        .width(Length::Fill)
        .into()
}

/// "3 stars out of 7"
fn count(app: &Missions) -> String {
    let total = app.constellation.missions.len().to_string();
    let done = app.done_count();
    tr_n(
        "{done} star out of {total}",
        "{done} stars out of {total}",
        done as u64,
    )
    .replace("{done}", &done.to_string())
    .replace("{total}", &total)
}

/// The missions, the constellation they light, and the way on
pub fn home(app: &Missions) -> Element<'_, Message> {
    let cosmic_theme::Spacing {
        space_xxs, space_s, ..
    } = theme::spacing();
    let constellation = app.constellation;
    let complete = app.done_count() == constellation.missions.len();
    let figure = widget::column::with_capacity(4)
        .spacing(space_xxs)
        .align_x(Alignment::Center)
        .push(svg(app.figure.0.clone()).width(216).height(300))
        .push(widget::space::vertical().height(space_xxs))
        .push(style::row_title(tr(constellation.figure.name)))
        .push(style::dim_caption(count(app)))
        .apply(widget::container)
        .padding(space_s)
        .class(theme::Container::Card);
    let next = app.next();
    let mut list = settings::section();
    for (at, (_, title)) in constellation.figure.missions.iter().enumerate() {
        let done = app.is_done(at);
        let blocked = app.blocked[at];
        let caption = match blocked {
            Some(name) => fill(tr("Ask a parent to allow {} for this mission."), tr(name)),
            None if done => tr("Completed").to_owned(),
            None if next == Some(at) => tr("Next mission").to_owned(),
            None => tr(constellation.missions[at].reason).to_owned(),
        };
        let mark: Element<'_, Message> = if done {
            style::done_icon(24)
        } else {
            style::symbol("non-starred-symbolic", 24).into()
        };
        let words: Element<'_, Message> = if blocked.is_some() {
            widget::column::with_capacity(2)
                .spacing(2)
                .push(style::dim_title(tr(title)))
                .push(style::dim_caption(caption.clone()).wrapping(Wrapping::Word))
                .width(Length::Fill)
                .into()
        } else {
            two_lines(tr(title), caption.clone())
        };
        let mut items = vec![mark, words];
        if blocked.is_none() {
            items.push(style::symbol("go-next-symbolic", 16).into());
        }
        list = list.add(
            widget::button::custom(settings::item_row(items).spacing(space_s))
                .class(style::list_row_style())
                .padding(0)
                .width(Length::Fill)
                .name(tr(title))
                .description(caption)
                .on_press_maybe(
                    blocked
                        .is_none()
                        .then_some(Message::Page(Page::Mission(at))),
                ),
        );
    }
    let action: Option<Element<'_, Message>> = if complete {
        app.sky.then(|| {
            widget::button::suggested(tr("See it tonight"))
                .on_press(Message::Sky)
                .into()
        })
    } else {
        next.map(|_| {
            widget::button::suggested(tr("Continue"))
                .on_press(Message::Continue)
                .into()
        })
    };
    let header = style::page_header_with(
        style::icon_disc("starred-symbolic", 44),
        tr("Explorer’s missions"),
        vec![
            style::dim_caption(tr(if complete {
                constellation.complete
            } else {
                constellation.about
            }))
            .wrapping(Wrapping::Word)
            .into(),
        ],
        Some(style::with_help(
            action,
            tr("Help on this app"),
            Message::Help,
        )),
    );
    frame(
        None,
        header,
        widget::row::with_capacity(2)
            .spacing(space_s)
            .push(figure)
            .push(list)
            .into(),
    )
}

/// A step's number, in a small disc
fn number<'a>(n: usize) -> Element<'a, Message> {
    text::body(n.to_string())
        .apply(widget::container)
        .center(Length::Fixed(24.0))
        .class(theme::Container::custom(|theme| {
            let mut ground = theme.cosmic().on_bg_color();
            ground.alpha = 0.12;
            cosmic::iced::widget::container::Style {
                background: Some(cosmic::iced::Color::from(ground).into()),
                border: cosmic::iced::Border {
                    radius: 12.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        }))
        .into()
}

/// A step's words, with the name of the file it is about in the child's
/// language
fn step_words(step: &Step) -> String {
    match step.file {
        Some(file) => fill(tr(step.words), tr(file)),
        None => tr(step.words).to_owned(),
    }
}

/// A mission: what to do, step by step, and what lights its star
pub fn mission(app: &Missions, at: usize) -> Element<'_, Message> {
    let cosmic_theme::Spacing {
        space_xs,
        space_s,
        space_m,
        ..
    } = theme::spacing();
    let constellation = app.constellation;
    let mission = &constellation.missions[at];
    let title = tr(constellation.figure.missions[at].1);
    let done = app.is_done(at);
    let mut steps = settings::section().title(tr("Your turn"));
    for (n, step) in mission.steps.iter().enumerate() {
        let words = step_words(step);
        let lines: Element<'_, Message> = if app.hint && mission.hint.0 == n {
            widget::column::with_capacity(2)
                .spacing(2)
                .push(text::body(words).wrapping(Wrapping::Word))
                .push(style::dim_caption(tr(mission.hint.1)).wrapping(Wrapping::Word))
                .width(Length::Fill)
                .into()
        } else {
            text::body(words)
                .wrapping(Wrapping::Word)
                .width(Length::Fill)
                .into()
        };
        let mut items = vec![number(n + 1), lines];
        if let Some((label, place)) = step.button {
            // (the page's one suggested button: where to start)
            let button = if done {
                widget::button::standard(tr(label))
            } else {
                widget::button::suggested(tr(label))
            };
            items.push(button.on_press(Message::Place(place)).into());
        }
        if !step.keys.is_empty() {
            let mut keys = widget::row::with_capacity(step.keys.len()).spacing(space_xs);
            for key in step.keys {
                keys = keys.push(style::keycap(tr(key)));
            }
            items.push(keys.into());
        }
        steps = steps.add(settings::item_row(items).spacing(space_s));
    }
    let star = if done {
        settings::item_row(vec![
            style::done_icon(24),
            two_lines(
                tr("Completed"),
                tr("Completed. Its star shines on your sky map.").to_owned(),
            ),
        ])
    } else {
        settings::item_row(vec![
            style::symbol("non-starred-symbolic", 24).into(),
            two_lines(tr("The star is waiting"), tr(mission.waiting).to_owned()),
        ])
    };
    let mut hint = vec![
        style::symbol("dialog-question-symbolic", 24).into(),
        two_lines(
            tr("Need a hint?"),
            if app.hint {
                fill(
                    tr("The hint is under step {}."),
                    &(mission.hint.0 + 1).to_string(),
                )
            } else {
                tr("One more sentence to help you.").to_owned()
            },
        ),
    ];
    if !app.hint {
        hint.push(
            widget::button::standard(tr("Show me"))
                .on_press(Message::Hint)
                .into(),
        );
    }
    let state = settings::section()
        .add(star.spacing(space_s))
        .add(settings::item_row(hint).spacing(space_s));
    let under = format!(
        "{} {}",
        fill(tr(constellation.of), &(at + 1).to_string()),
        tr(mission.reason)
    );
    frame(
        Some(style::up_link(
            tr("Explorer’s missions"),
            Some(Message::Page(Page::Home)),
        )),
        style::page_header_with(
            style::icon_disc(mission.symbol, 44),
            title,
            vec![style::dim_caption(under).wrapping(Wrapping::Word).into()],
            None,
        ),
        widget::column::with_capacity(2)
            .spacing(space_m)
            .push(steps)
            .push(state)
            .into(),
    )
}

/// A star lights up: which one, what is left, the figure, and the way on
pub fn lit_dialog(app: &Missions, at: usize) -> Element<'_, Message> {
    let constellation = app.constellation;
    let total = constellation.missions.len();
    let left = total - app.done_count();
    let last_lit = app.is_done(total - 1);
    let [one, more, one_after, more_after, none] = constellation.left;
    let rest = match (left, last_lit) {
        (0, _) => tr(none).to_owned(),
        (1, false) => tr(one).to_owned(),
        (_, false) => fill(tr(more), &left.to_string()),
        (1, true) => tr(one_after).to_owned(),
        (_, true) => fill(tr(more_after), &left.to_string()),
    };
    let body = format!(
        "{} {rest}",
        fill(
            tr("Mission completed. {} now shines on your sky map."),
            tr(constellation.lit[at])
        )
    );
    let picture = svg(app.figure.1.clone())
        .width(216)
        .height(260)
        .apply(widget::container)
        .center_x(Length::Fill);
    let dialog = widget::dialog()
        .title(tr("A star lights up"))
        .body(body)
        .control(picture);
    match app.next() {
        Some(_) => dialog
            .primary_action(
                widget::button::suggested(tr("Next mission")).on_press(Message::Continue),
            )
            .secondary_action(widget::button::standard(tr("Close")).on_press(Message::Close)),
        None => {
            dialog.primary_action(widget::button::suggested(tr("Close")).on_press(Message::Close))
        }
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::missions::data::POLARIS;

    #[test]
    fn steps_name_their_file() {
        let rename = &POLARIS.missions[3].steps[1];
        assert_eq!(
            step_words(rename),
            "Click once on the file “mystery-planet”."
        );
        let trash = &POLARIS.missions[5].steps[1];
        assert_eq!(step_words(trash), "Click once on “comet” and press Delete.");
        let plain = &POLARIS.missions[0].steps[0];
        assert_eq!(step_words(plain), "Open “First steps”.");
    }
}
