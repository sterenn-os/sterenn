// The first steps' opening, the first time they open by themselves: the
// release's constellation draws itself where the page's content comes, its
// star first, then a line at a time. A click or a key shows the content at
// once.

use super::*;
use crate::figures::{Star, along, line, places};
use crate::motion::{Moment, frames, glides, part, slows, springs};
use cosmic::iced::{Color, touch};
use std::collections::HashMap;
use std::time::Instant;

/// Each release's constellation, as its wallpaper shows it: its stars (x,
/// y up, magnitude), the release's first, and its lines, in the order the
/// light goes along them (branding/wallpaper/release.py --figures)
const FIGURES: &str = include_str!("../res/release-figures.json");
type Figure = (Vec<Star>, Vec<(usize, usize)>);

/// The picture, and the room the figure takes in it: the star's rays go
/// further
const SIZE: (f32, f32) = (640.0, 480.0);
const ROOM: (f32, f32) = (440.0, 330.0);
/// When (seconds from the window's first picture) the star comes, the first
/// line starts, the last one ends at the latest, and the figure fades
const STAR: f32 = 0.3;
const LINES: f32 = 0.68;
const DRAWN: f32 = 1.97;
const FADES: f32 = 2.2;
const LASTS: f32 = 2.5;
/// How long a line takes, and how long after the one before it
const LINE: f32 = 0.27;
const NEXT: f32 = 0.17;

pub(super) struct Opening {
    figure: Figure,
    inks: Inks,
    moment: Moment,
}

impl Opening {
    /// Once for an account: not after Later, when the first steps open by
    /// themselves again. None without motion or without this release's
    /// figure: the content shows from the start
    pub(super) fn new() -> Option<Self> {
        if system::tour_read(LATER_USED).is_some() {
            return None;
        }
        let mut figures: HashMap<String, Figure> = serde_json::from_str(FIGURES).ok()?;
        Some(Opening {
            figure: figures.remove(&sterenn_apps::edition::release_name()?)?,
            inks: Inks::of(&theme::active()),
            moment: Moment::new(LASTS)?,
        })
    }

    pub(super) fn goes_on(&mut self, now: Instant) -> bool {
        self.inks = Inks::of(&theme::active());
        self.moment.goes_on(now)
    }

    pub(super) fn view(&self) -> Element<'_, Message> {
        let drawing = drawing(&self.figure, self.moment.at(), &self.inks);
        widget::svg(widget::svg::Handle::from_memory(drawing.into_bytes()))
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    /// What plays it, and what ends it
    pub(super) fn subscription() -> Subscription<Message> {
        let skip = event::listen_with(|event, _, _| match event {
            Event::Keyboard(keyboard::Event::KeyPressed { .. })
            | Event::Mouse(cosmic::iced::mouse::Event::ButtonPressed(_))
            | Event::Touch(touch::Event::FingerPressed { .. }) => Some(Message::Skip),
            _ => None,
        });
        Subscription::batch([skip, frames().map(Message::Frame)])
    }
}

impl<T: Tour> App<T> {
    /// The first page's content comes, at its time or at a click or a key
    pub(super) fn end_opening(&mut self) {
        if self.opening.take().is_some() {
            double_click::content_came();
        }
    }

    /// Enter and Escape end the opening too, and do nothing else: also just
    /// after it ended by itself, for those who meant to skip it
    pub(super) fn is_for_opening(&mut self) -> bool {
        self.end_opening();
        double_click::was_for_before()
    }
}

/// The colors
struct Inks {
    line: String,
    /// The wide and faint line under each line
    soft: String,
    star: String,
    /// The four rays of the release's star
    rays: String,
    /// The light around a star, from its middle to its edge (SVG)
    halo: String,
}

impl Inks {
    /// `halo`: where (0 to 1), the color, how much of it
    fn new([line, soft, star, rays]: [&str; 4], halo: &[(f32, &str, f32)]) -> Self {
        let stop = |(at, color, much): &(f32, &str, f32)| {
            format!(r#"<stop offset="{at}" stop-color="{color}" stop-opacity="{much}"/>"#)
        };
        Inks {
            line: line.to_owned(),
            soft: soft.to_owned(),
            star: star.to_owned(),
            rays: rays.to_owned(),
            halo: halo.iter().map(stop).collect(),
        }
    }

    /// Light on a dark window, the accent as ink on a light one
    fn of(theme: &cosmic::Theme) -> Self {
        let cosmic = theme.cosmic();
        if cosmic.is_dark {
            let halo = [
                (0.0, "#ffffff", 0.95),
                (0.18, "#dfeaff", 0.55),
                (0.5, "#9ec4ff", 0.16),
                (1.0, "#9ec4ff", 0.0),
            ];
            return Inks::new(["#b9d4ff", "#9ec4ff", "#ffffff", "#ffffff"], &halo);
        }
        let accent = Color::from(cosmic.accent_color());
        let mut darker = accent;
        darker.r *= 0.66;
        darker.g *= 0.66;
        darker.b *= 0.66;
        let (accent, darker) = (&accent.to_string(), &darker.to_string());
        let halo = [(0.0, 0.55), (0.3, 0.2), (1.0, 0.0)].map(|(at, much)| (at, &**accent, much));
        Inks::new([accent, accent, darker, accent], &halo)
    }
}

/// The figure, `at` seconds after the window's first picture (SVG)
fn drawing((stars, lines): &Figure, at: f32, inks: &Inks) -> String {
    let (width, height) = SIZE;
    let places = places(stars, SIZE, ROOM);
    // (more lines than the Little Bear's come closer to one another)
    let next = NEXT.min((DRAWN - LINE - LINES) / lines.len().saturating_sub(1).max(1) as f32);
    let starts = |n: usize| LINES + next * n as f32;
    // Each star with the line that reaches it
    let comes = |star: usize| match lines.iter().position(|(_, to)| *to == star) {
        _ if star == 0 => STAR,
        Some(n) => starts(n) + LINE,
        None => LINES,
    };
    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}"><defs><radialGradient id="halo">{}</radialGradient></defs><g opacity="{:.2}">"#,
        inks.halo,
        1.0 - slows(part(at, FADES, LASTS))
    );
    let halo = |svg: &mut String, (x, y): (f32, f32), r: f32, opacity: f32| {
        svg.push_str(&format!(
            r#"<circle cx="{x:.1}" cy="{y:.1}" r="{r:.2}" fill="url(#halo)" opacity="{opacity:.2}"/>"#
        ));
    };
    for (n, (from, to)) in lines.iter().enumerate() {
        let drawn = glides(part(at, starts(n), starts(n) + LINE));
        if drawn == 0.0 {
            continue;
        }
        let tip = along(places[*from], places[*to], drawn);
        line(&mut svg, places[*from], tip, &inks.soft, 4.5, 0.14);
        line(&mut svg, places[*from], tip, &inks.line, 1.5, 0.82);
        if drawn < 1.0 {
            halo(&mut svg, tip, 7.0, 1.0);
        }
    }
    for (star, (_, _, magnitude)) in stars.iter().enumerate() {
        let (x, y) = places[star];
        let comes = comes(star);
        let first = star == 0;
        // (how long it takes, its size, how far its halo goes, how bright
        // that is, and how much too large it gets for a moment)
        let (lasts, r, far, bright, over) = if first {
            (0.45, 4.8, 10.0, 0.95, 1.4)
        } else {
            (0.28, (5.0 - 0.62 * magnitude).max(2.1), 5.2, 0.6, 2.4)
        };
        let lights = part(at, comes, comes + lasts);
        if lights == 0.0 {
            continue;
        }
        let size = springs(lights, over);
        halo(
            &mut svg,
            (x, y),
            r * far * (0.55 + 0.45 * size),
            bright * slows(lights),
        );
        if first {
            let reach = 74.0 * slows(part(at, comes + 0.08, comes + 0.6));
            svg.push_str(&format!(
                r#"<path d="M{x:.1} {y:.1}m-{reach:.1} 0l{reach:.1} -1.25l{reach:.1} 1.25l-{reach:.1} 1.25zM{x:.1} {y:.1}m0 -{reach:.1}l1.25 {reach:.1}l-1.25 {reach:.1}l-1.25 -{reach:.1}z" fill="{}" opacity="0.8"/>"#,
                inks.rays
            ));
        }
        svg.push_str(&format!(
            r#"<circle cx="{x:.1}" cy="{y:.1}" r="{:.2}" fill="{}"/>"#,
            r * size,
            inks.star
        ));
    }
    svg.push_str("</g></svg>");
    svg
}

#[cfg(test)]
#[path = "tour_opening_tests.rs"]
mod tests;
