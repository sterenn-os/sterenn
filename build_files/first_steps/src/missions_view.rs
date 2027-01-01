// Explorer's missions: the window's look (missions.rs). The home page with
// the constellation and its missions, a mission's page with its steps, the
// dialog of a star lit. The figure is a picture (SVG): a canvas in a dialog
// showed an older drawing.

use super::data::{Constellation, Step};
use super::{Lit, Message, Missions, Page};
use crate::figures::{along, line, places};
use crate::i18n::{fill, tr, tr_n};
use crate::motion::{glides, part, slows, springs, swells};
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

/// When the wave of light of a complete figure starts, how long each star
/// takes in it, and how long after the one before it (seconds)
const WAVE: f32 = 1.25;
const EACH: f32 = 0.42;
const NEXT: f32 = 0.12;

/// How long the last star of `lit` to light up takes: longer when it
/// completes the figure
pub fn lasts(lit: &[bool]) -> f32 {
    if lit.iter().all(|lit| *lit) {
        WAVE + NEXT * lit.len().saturating_sub(1) as f32 + EACH
    } else {
        1.36
    }
}

fn light(svg: &mut String, (x, y): (f32, f32), r: f32, opacity: f32) {
    svg.push_str(&format!(
        r#"<circle cx="{x:.1}" cy="{y:.1}" r="{r:.2}" fill="{STAR}" fill-opacity="{opacity:.2}"/>"#
    ));
}

/// The figure, its stars lit or not (in the missions' order). The last
/// star, the edition's, with its rays once lit. `lighting`: a star of `lit`
/// that lights up, and the seconds since it started
fn figure(
    constellation: &Constellation,
    lit: &[bool],
    lighting: Option<(usize, f32)>,
    width: f32,
    height: f32,
) -> String {
    let stars = constellation.stars;
    let margin = 28.0;
    let room = (width - 2.0 * margin, height - 2.0 * margin);
    let places = places(stars, (width, height), room);
    let alight = |at: usize| lit.get(at).copied().unwrap_or(false);
    // (without one, every star lit up long ago)
    let (new, at) = lighting.unwrap_or((stars.len(), f32::INFINITY));
    // More light for a moment: in the stars that the new one's light
    // reaches, then in each star of a complete figure
    let complete = (0..stars.len()).all(alight);
    let answer = |star: usize| {
        let joined = |(a, b): &(usize, usize)| (*a, *b) == (new, star) || (*a, *b) == (star, new);
        let mut more: f32 = 0.0;
        if alight(star) && constellation.lines.iter().any(joined) {
            more = 0.3 * swells(part(at, 1.0, 1.36));
        }
        if complete {
            let start = WAVE + NEXT * star as f32;
            more = more.max(0.5 * swells(part(at, start, start + EACH)));
        }
        more
    };
    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}"><defs><linearGradient id="night" x1="0" y1="0" x2="0" y2="1">"#
    );
    for (at, color) in NIGHT {
        svg.push_str(&format!(r#"<stop offset="{at}" stop-color="{color}"/>"#));
    }
    svg.push_str(&format!(
        r#"</linearGradient></defs><rect width="{width}" height="{height}" rx="8" fill="url(#night)"/>"#
    ));
    for &(a, b) in constellation.lines {
        let both = alight(a) && alight(b);
        // (the new star's light runs along its lines)
        let runs = if a == new || b == new {
            glides(part(at, 0.55, 1.05))
        } else {
            1.0
        };
        if !both || runs < 1.0 {
            line(&mut svg, places[a], places[b], LINE, 1.0, 0.24);
        }
        if both && runs > 0.0 {
            let (from, to) = if b == new && runs < 1.0 {
                (places[b], places[a])
            } else {
                (places[a], places[b])
            };
            let tip = along(from, to, runs);
            let more = answer(a).max(answer(b));
            line(
                &mut svg,
                from,
                tip,
                LINE,
                1.4 + 2.2 * more,
                0.9 + 0.2 * more,
            );
            if runs < 1.0 {
                light(&mut svg, tip, 5.0, 0.22);
                light(&mut svg, tip, 1.9, 1.0);
            }
        }
    }
    let last = stars.len().saturating_sub(1);
    for (star, (_, _, magnitude)) in stars.iter().enumerate() {
        let (x, y) = places[star];
        let since = match alight(star) {
            true if star == new => at,
            true => f32::INFINITY,
            false => 0.0,
        };
        // Its ring fills with a small light, then opens and goes
        let fills = part(since, 0.0, 0.3);
        let opens = slows(part(since, 0.3, 0.6));
        if opens < 1.0 {
            svg.push_str(&format!(
                r#"<circle cx="{x:.1}" cy="{y:.1}" r="{:.2}" fill="{UNLIT}" fill-opacity="{:.2}" stroke="{LINE}" stroke-opacity="{:.2}" stroke-width="1.2"/>"#,
                4.5 + 0.8 * slows(fills) + 5.0 * opens,
                1.0 - opens,
                (0.5 + 0.5 * fills) * (1.0 - opens)
            ));
        }
        if since == 0.0 {
            continue;
        }
        let r = (4.6 - 0.45 * magnitude).max(2.6);
        let lights = part(since, 0.3, 0.75);
        // A circle of light leaves it
        let spreads = part(since, 0.3, 1.0);
        let mut bloom = answer(star);
        let size = 0.5 * slows(fills) + 0.5 * springs(lights, 3.2) + bloom;
        if spreads > 0.0 && spreads < 1.0 {
            bloom = bloom.max(1.0 - spreads);
            svg.push_str(&format!(
                r#"<circle cx="{x:.1}" cy="{y:.1}" r="{:.2}" fill="none" stroke="{STAR}" stroke-opacity="{:.2}" stroke-width="{:.2}"/>"#,
                r + 26.0 * slows(spreads),
                0.75 * (1.0 - spreads).powi(2),
                0.4 + 1.4 * (1.0 - spreads)
            ));
        }
        let (reach, shine) = if star == last {
            let grows = slows(part(since, 0.3, 0.8));
            (16.0 * grows * (1.0 + 0.35 * bloom), 0.55 + 0.3 * bloom)
        } else {
            (13.0 * swells(0.9 * spreads), 0.6 * (1.0 - spreads))
        };
        if reach > 0.0 && shine > 0.0 {
            svg.push_str(&format!(
                r##"<path d="M{:.1} {y:.1}H{:.1}M{x:.1} {:.1}V{:.1}" stroke="#ffffff" stroke-opacity="{shine:.2}" stroke-width="1"/>"##,
                x - reach,
                x + reach,
                y - reach,
                y + reach
            ));
        }
        for (grow, opacity) in [(2.4, 0.10), (1.6, 0.14)] {
            let opacity = ((opacity + 0.22 * bloom) * slows(lights)).min(0.5);
            let r = r * grow * size * (1.0 + 0.9 * bloom);
            light(&mut svg, (x, y), r, opacity);
        }
        light(&mut svg, (x, y), r * size, 1.0);
    }
    svg.push_str("</svg>");
    svg
}

/// The child's figure, `height` px high
fn picture<'a>(
    app: &Missions,
    lighting: Option<(usize, f32)>,
    height: f32,
) -> svg::Svg<'a, cosmic::Theme> {
    let width = 216.0;
    let figure = figure(app.constellation, &app.lit_stars(), lighting, width, height);
    svg(svg::Handle::from_memory(figure.into_bytes()))
        .width(width)
        .height(height)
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
        .push(picture(app, None, 300.0))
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
    style::page_frame(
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
        let words = text::body(step_words(step))
            .wrapping(Wrapping::Word)
            .width(Length::Fill);
        let mut items = vec![number(n + 1), words.into()];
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
                tr("Its star shines on your sky map.").to_owned(),
            ),
        ])
    } else {
        settings::item_row(vec![
            style::symbol("non-starred-symbolic", 24).into(),
            two_lines(tr("The star is waiting"), tr(mission.waiting).to_owned()),
        ])
    };
    // The hint in its own row, the last one: nothing above it moves
    // (a key named in the hint is drawn as a key)
    let mut hint = vec![
        style::symbol("dialog-question-symbolic", 24).into(),
        widget::column::with_capacity(2)
            .spacing(2)
            .push(style::row_title(tr("Need a hint?")))
            .push(crate::tour_keys::with_keys(tr(if app.hint {
                mission.hint
            } else {
                "One more sentence to help you."
            })))
            .width(Length::Fill)
            .into(),
    ];
    if !app.hint {
        hint.push(
            widget::button::standard(tr("Show me"))
                .on_press(Message::Hint)
                .into(),
        );
    }
    // (a mission done needs none)
    let state = settings::section()
        .add(star.spacing(space_s))
        .add_maybe((!done).then(|| settings::item_row(hint).spacing(space_s)));
    let under = format!(
        "{} {}",
        fill(tr(constellation.of), &(at + 1).to_string()),
        tr(mission.reason)
    );
    style::page_frame(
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
pub fn lit_dialog<'a>(app: &'a Missions, lit: &Lit) -> Element<'a, Message> {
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
            tr(constellation.lit[lit.star])
        )
    );
    let lighting = lit.moment.map(|moment| (lit.star, moment.at()));
    let picture = picture(app, lighting, 260.0)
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
            dialog.primary_action(widget::button::standard(tr("Close")).on_press(Message::Close))
        }
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::missions::data::POLARIS;

    /// Each star, the others not lit, half of them or all lit: first as if it
    /// were not, then like them
    #[test]
    fn a_star_lights_up() {
        let count = POLARIS.stars.len();
        for star in 0..count {
            for others in [0, count / 2, count] {
                let mut lit: Vec<bool> = (0..count).map(|at| at < others).collect();
                lit[star] = false;
                let before = figure(&POLARIS, &lit, None, 216.0, 260.0);
                lit[star] = true;
                let after = figure(&POLARIS, &lit, None, 216.0, 260.0);
                let at = |seconds| figure(&POLARIS, &lit, Some((star, seconds)), 216.0, 260.0);
                assert_eq!(at(0.0), before);
                assert_eq!(at(lasts(&lit)), after);
                for instant in 1..100 {
                    let seconds = lasts(&lit) * instant as f32 / 100.0;
                    let between = at(seconds);
                    crate::figures::sound(&between);
                    assert_ne!(between, before, "{star}: {seconds}");
                    // (then the others answer, if there are)
                    assert!(seconds > 1.0 || between != after, "{star}: {seconds}");
                }
            }
        }
    }

    /// Once a star shines, those joined to it answer, and no other. In a
    /// complete figure, each one shines more in its turn
    #[test]
    fn the_others_answer() {
        let count = POLARIS.stars.len();
        let stars = places(POLARIS.stars, (216.0, 260.0), (160.0, 204.0));
        let answers = |lit: &[bool], new: usize, star: usize, seconds: f32| {
            let (x, y) = stars[star];
            let here = format!(r#"circle cx="{x:.1}" cy="{y:.1}""#);
            let around = |lighting| {
                let figure = figure(&POLARIS, lit, lighting, 216.0, 260.0);
                let parts = figure.split('<').filter(|part| part.starts_with(&here));
                parts.map(str::to_owned).collect::<Vec<_>>()
            };
            around(Some((new, seconds))) != around(None)
        };
        let mut lit = vec![true; count];
        for new in 0..count {
            for star in (0..count).filter(|star| *star != new) {
                let lines = POLARIS.lines.iter();
                let joined = lines
                    .copied()
                    .any(|(a, b)| [(a, b), (b, a)].contains(&(new, star)));
                assert_eq!(answers(&lit, new, star, 1.18), joined, "{new}, {star}");
                let turn = WAVE + NEXT * star as f32;
                assert!(!answers(&lit, new, star, 1.0), "{new}, {star}");
                assert!(answers(&lit, new, star, turn + EACH / 2.0), "{new}, {star}");
                assert!(!answers(&lit, new, star, turn + EACH), "{new}, {star}");
            }
        }
        lit[0] = false;
        assert!(lasts(&lit) < WAVE + EACH);
        let turn = WAVE + NEXT * (count - 1) as f32;
        assert!(!answers(&lit, 1, count - 1, turn + EACH / 2.0));
    }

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
