// Tonight's sky: the chart, the sky as seen towards one point of the
// compass (or overhead), and the drawing of one constellation. Its colors
// are the night's, the wallpapers' blues, in the dark and light themes
// alike.

use crate::i18n::tr;
use crate::sky_astro::{Place, Planet, place_of, project, project_sky, vector};
use crate::sky_data::sky;
use crate::sky_sights::{Kind, SIGHTS, Sight};
use crate::sky_tonight::Snapshot;
use cosmic::iced::widget::canvas::{self, Frame, Geometry, Path, Stroke, Text, gradient};
use cosmic::iced::{Color, Pixels, Point, Rectangle, Size, mouse};

pub const WIDTH: f32 = 640.0;
pub const HEIGHT: f32 = 210.0;
/// Pixels per unit of the stereographic projection: about 73 degrees each
/// side along the horizon, 57 degrees up
const SCALE: f32 = 189.0;
/// How high the middle of the chart looks
const CENTRE_ALT: f64 = 26.0;
/// The faintest stars drawn
const FAINTEST: f64 = 4.7;

const LINE: Color = Color {
    r: 0.62,
    g: 0.77,
    b: 1.0,
    a: 1.0,
};
const WHITE: Color = Color {
    r: 1.0,
    g: 1.0,
    b: 1.0,
    a: 1.0,
};

fn rgb(r: f32, g: f32, b: f32) -> Color {
    Color { r, g, b, a: 1.0 }
}

fn with(color: Color, a: f32) -> Color {
    Color { a, ..color }
}

/// Where the chart looks
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    North,
    East,
    South,
    West,
    /// Overhead, north at the top and east on the left, as seen lying on
    /// one's back, feet to the south
    Up,
}

pub const VIEWS: [View; 5] = [View::North, View::East, View::South, View::West, View::Up];

impl View {
    fn centre(self) -> Place {
        match self {
            View::North => Place {
                alt: CENTRE_ALT,
                az: 0.0,
            },
            View::East => Place {
                alt: CENTRE_ALT,
                az: 90.0,
            },
            View::South => Place {
                alt: CENTRE_ALT,
                az: 180.0,
            },
            View::West => Place {
                alt: CENTRE_ALT,
                az: 270.0,
            },
            View::Up => Place {
                alt: 90.0,
                az: 180.0,
            },
        }
    }

    /// The view that shows a place best
    pub fn of(place: Place) -> View {
        if place.alt >= 55.0 {
            return View::Up;
        }
        [View::North, View::East, View::South, View::West]
            [((place.az + 45.0).rem_euclid(360.0) / 90.0) as usize % 4]
    }

    pub fn name(self) -> &'static str {
        match self {
            View::North => tr("North"),
            View::East => tr("East"),
            View::South => tr("South"),
            View::West => tr("West"),
            View::Up => tr("Up"),
        }
    }
}

/// The points of the compass on the horizon, as written on maps
const CARDS: [(&str, f64); 8] = [
    ("compass|N", 0.0),
    ("compass|NE", 45.0),
    ("compass|E", 90.0),
    ("compass|SE", 135.0),
    ("compass|S", 180.0),
    ("compass|SW", 225.0),
    ("compass|W", 270.0),
    ("compass|NW", 315.0),
];

pub const TEXTS: &[&str] = &[
    "North",
    "East",
    "South",
    "West",
    "Up",
    "compass|N",
    "compass|NE",
    "compass|E",
    "compass|SE",
    "compass|S",
    "compass|SW",
    "compass|W",
    "compass|NW",
    "Moon",
];

#[derive(Clone, Copy, Debug)]
enum Tint {
    Blue,
    White,
    Orange,
}

struct Dot {
    at: Point,
    r: f32,
    a: f32,
    tint: Tint,
}

struct Label {
    words: String,
    at: Point,
    bright: bool,
}

/// What the chart draws, in pixels, computed once for an hour and a view
#[derive(Default)]
pub struct Scene {
    lines: Vec<(Point, Point, bool)>,
    dots: Vec<Dot>,
    /// The horizon, left to right (none overhead)
    horizon: Vec<Point>,
    labels: Vec<Label>,
    cards: Vec<(String, Point)>,
    /// A planet: its name, where, its color, where its name starts
    planets: Vec<(String, Point, Color, Point)>,
    /// Where, the lit part, the angle towards the Sun
    moon: Option<(Point, f32, f32)>,
    /// The middle of the Moon's name
    moon_name: Point,
    ring: Option<(Point, String)>,
    radiant: Option<(Point, String)>,
}

fn tint(class: u8) -> Tint {
    match class {
        b'O' | b'B' => Tint::Blue,
        b'K' | b'M' => Tint::Orange,
        _ => Tint::White,
    }
}

fn tint_color(tint: Tint) -> Color {
    match tint {
        Tint::Blue => rgb(0.80, 0.88, 1.0),
        Tint::Orange => rgb(1.0, 0.84, 0.68),
        Tint::White => rgb(1.0, 0.99, 0.95),
    }
}

/// A star's dot: bigger and brighter by magnitude, dimmed low in the sky
fn dot(at: Point, mag: f64, alt: f64, class: u8) -> Dot {
    let mag = mag as f32;
    Dot {
        at,
        r: (3.0 - 0.52 * mag).max(0.55),
        a: (1.08 - 0.15 * mag).clamp(0.35, 1.0) * (0.45 + alt as f32 / 18.0).min(1.0),
        tint: tint(class),
    }
}

fn planet_color(planet: Planet) -> Color {
    match planet {
        Planet::Mars => rgb(1.0, 0.62, 0.45),
        Planet::Jupiter | Planet::Saturn => rgb(1.0, 0.87, 0.55),
        Planet::Mercury | Planet::Venus => rgb(1.0, 0.96, 0.84),
    }
}

pub fn planet_name(planet: Planet) -> &'static str {
    let id = match planet {
        Planet::Mercury => "mercury",
        Planet::Venus => "venus",
        Planet::Mars => "mars",
        Planet::Jupiter => "jupiter",
        Planet::Saturn => "saturn",
    };
    crate::sky_sights::by_id(id).map_or("", |sight| tr(sight.name))
}

/// A sight's figure when it has one (the constellation itself, or the one
/// a star is in)
fn figure_of(sight: Option<&Sight>) -> Option<&'static str> {
    sight.and_then(|sight| sight.figure)
}

/// The place of a sight at this moment, whether it can be seen or not
pub fn place_of_sight(sight: &Sight, at: &Snapshot) -> Option<Place> {
    let fixed = |ra: f64, dec: f64| Some(at.moment.fixed(ra, dec));
    match sight.kind {
        Kind::Moon(_) | Kind::Earthshine | Kind::MoonNearPlanet => Some(at.moon),
        Kind::Planet(planet) => Some(at.planet(planet)),
        Kind::Star(hr) => sky().star(hr).and_then(|star| fixed(star.ra, star.dec)),
        Kind::Constellation(name) => {
            let (ra, dec) = sky().figure(name)?.middle;
            fixed(ra, dec)
        }
        Kind::Cluster(ra, dec) | Kind::Faint(ra, dec, _) | Kind::Shower(_, ra, dec) => {
            fixed(ra, dec)
        }
        Kind::MilkyWay => {
            crate::sky_tonight::seen_at(sight.kind, at).or_else(|| fixed(310.36, 45.28))
        }
        // Vega
        Kind::Triangle => fixed(279.2347, 38.7837),
    }
}

pub fn scene(at: &Snapshot, view: View, shown: Option<&Sight>) -> Scene {
    let centre = view.centre();
    let (mid_x, mid_y) = (WIDTH / 2.0, HEIGHT / 2.0);
    let to_point = |place: Place| -> Option<Point> {
        let (x, y) = project(place, centre)?;
        Some(Point::new(
            mid_x + x as f32 * SCALE,
            mid_y - y as f32 * SCALE,
        ))
    };
    let inside = |point: Point, margin: f32| {
        point.x > -margin
            && point.x < WIDTH + margin
            && point.y > -margin
            && point.y < HEIGHT + margin
    };
    let mut scene = Scene::default();
    let sky = sky();
    let places: Vec<Option<(Place, Point)>> = sky
        .stars
        .iter()
        .map(|star| {
            let place = at.moment.fixed(star.ra, star.dec);
            to_point(place).map(|point| (place, point))
        })
        .collect();
    let picked = figure_of(shown);
    for figure in &sky.figures {
        let bright = picked == Some(figure.name);
        for chain in &figure.chains {
            for pair in chain.windows(2) {
                if let (Some((a, from)), Some((b, to))) = (places[pair[0]], places[pair[1]]) {
                    let near = inside(from, 200.0) && inside(to, 200.0);
                    if near && (a.alt > -10.0 || b.alt > -10.0) {
                        scene.lines.push((from, to, bright));
                    }
                }
            }
        }
    }
    for (star, place) in sky.stars.iter().zip(&places) {
        if let Some((place, point)) = place
            && star.mag <= FAINTEST
            && place.alt > 0.5
            && inside(*point, 4.0)
        {
            scene
                .dots
                .push(dot(*point, star.mag, place.alt, star.class));
        }
    }
    if view != View::Up {
        scene.horizon = (-110..=110)
            .filter_map(|step| {
                to_point(Place {
                    alt: 0.0,
                    az: centre.az + f64::from(step),
                })
            })
            .collect();
        for (card, az) in CARDS {
            if let Some(point) = to_point(Place { alt: -0.2, az })
                && inside(point, -8.0)
            {
                let point = Point::new(point.x, (point.y + 12.0).min(HEIGHT - 9.0));
                scene.cards.push((tr(card).to_owned(), point));
            }
        }
    } else {
        // The four points at the edges
        for (card, point) in [
            ("compass|N", Point::new(mid_x, 12.0)),
            ("compass|S", Point::new(mid_x, HEIGHT - 12.0)),
            ("compass|E", Point::new(14.0, mid_y)),
            ("compass|W", Point::new(WIDTH - 14.0, mid_y)),
        ] {
            scene.cards.push((tr(card).to_owned(), point));
        }
    }
    if let Some(name) = picked {
        let figure = SIGHTS.iter().find(|sight| sight.id == name);
        if let (Some(figure), Some(middle)) = (figure, sky.figure(name)) {
            let place = at.moment.fixed(middle.middle.0, middle.middle.1);
            if let Some(point) = to_point(place) {
                let words = tr(figure.name).to_owned();
                scene.labels.push(Label {
                    at: quiet_spot(&scene, &[], &words, point, 14.0).unwrap_or(point),
                    words,
                    bright: true,
                });
            }
        }
    }
    for planet in crate::sky_astro::PLANETS {
        let place = at.planet(planet);
        if let Some(point) = to_point(place).filter(|point| place.alt > -1.0 && inside(*point, 0.0))
        {
            scene.planets.push((
                planet_name(planet).to_owned(),
                point,
                planet_color(planet),
                Point::new(point.x + 11.0, point.y),
            ));
        }
    }
    if at.moon.alt > -1.0
        && let Some(point) = to_point(at.moon).filter(|point| inside(*point, 10.0))
    {
        // Towards the Sun: a point two degrees away on the way to it
        let (m, s) = (vector(at.moon), vector(at.sun));
        let dot_ms: f64 = m.iter().zip(&s).map(|(a, b)| a * b).sum();
        let way: Vec<f64> = s.iter().zip(&m).map(|(s, m)| s - dot_ms * m).collect();
        let length = way.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-9);
        let step = 2f64.to_radians();
        let toward = place_of([
            m[0] * step.cos() + way[0] / length * step.sin(),
            m[1] * step.cos() + way[1] / length * step.sin(),
            m[2] * step.cos() + way[2] / length * step.sin(),
        ]);
        let angle = to_point(toward).map_or(0.0, |sun| (sun.y - point.y).atan2(sun.x - point.x));
        scene.moon = Some((point, at.lit as f32, angle));
    }
    if let Some(sight) = shown {
        let place = place_of_sight(sight, at);
        let point = place.and_then(to_point);
        match (sight.kind, point) {
            (Kind::Shower(..), Some(point)) => {
                scene.radiant = Some((point, tr(sight.name).to_owned()))
            }
            (Kind::Constellation(_), _) | (_, None) => {}
            (
                Kind::Planet(_) | Kind::Moon(_) | Kind::Earthshine | Kind::MoonNearPlanet,
                Some(point),
            ) => {
                scene.ring = Some((point, String::new()));
            }
            (_, Some(point)) => scene.ring = Some((point, tr(sight.name).to_owned())),
        }
    }
    // Names of the notebook's constellations in view, the six highest,
    // where no other name is
    let around = |at: &Point, r: f32| {
        Rectangle::new(Point::new(at.x - r, at.y - r), Size::new(2.0 * r, 2.0 * r))
    };
    // A shower's constellation is named under its radiant, off the rays
    if let Some((at, _)) = &scene.radiant {
        let rays = around(at, 30.0);
        let below = if at.y + 42.0 < HEIGHT - 12.0 {
            42.0
        } else {
            -62.0
        };
        for label in scene.labels.iter_mut().filter(|label| label.bright) {
            if text_box(&label.words, label.at, 14.0, true).intersects(&rays) {
                label.at = Point::new(at.x, at.y + below);
            }
        }
    }
    let mut taken: Vec<Rectangle> = Vec::new();
    for label in &scene.labels {
        taken.push(text_box(&label.words, label.at, 14.0, true));
    }
    // The ring and the radiant's rays too: no name across them
    if let Some((at, label)) = &scene.ring {
        taken.push(text_box(label, Point::new(at.x + 16.0, at.y), 13.0, false));
        taken.push(around(at, 11.0));
    }
    if let Some((at, label)) = &scene.radiant {
        taken.push(text_box(label, Point::new(at.x, at.y - 42.0), 13.0, true));
        taken.push(around(at, 30.0));
    }
    // The Moon and the planets, then their names where they fit: on the
    // free side, inside the chart
    for (_, at, ..) in &scene.planets {
        taken.push(around(at, 8.0));
    }
    if let Some((at, ..)) = scene.moon {
        taken.push(around(&at, 10.0));
        let name = tr("Moon");
        let width = text_box(name, at, 13.0, true).width;
        let sides = [
            (0.0, -20.0),
            (0.0, 20.0),
            (14.0 + width / 2.0, 0.0),
            (-14.0 - width / 2.0, 0.0),
        ];
        let (dx, dy) = free_side(&taken, &sides, |dx, dy| {
            text_box(name, Point::new(at.x + dx, at.y + dy), 13.0, true)
        });
        scene.moon_name = Point::new(at.x + dx, at.y + dy);
        taken.push(text_box(name, scene.moon_name, 13.0, true));
    }
    for (name, at, _, start) in &mut scene.planets {
        let width = text_box(name, *at, 13.0, false).width;
        let sides = [
            (11.0, 0.0),
            (-11.0 - width, 0.0),
            (-width / 2.0, 18.0),
            (-width / 2.0, -18.0),
        ];
        let (dx, dy) = free_side(&taken, &sides, |dx, dy| {
            text_box(name, Point::new(at.x + dx, at.y + dy), 13.0, false)
        });
        *start = Point::new(at.x + dx, at.y + dy);
        taken.push(text_box(name, *start, 13.0, false));
    }
    let mut names: Vec<(f64, &str, Point)> = SIGHTS
        .iter()
        .filter_map(|sight| match sight.kind {
            Kind::Constellation(name) if picked != Some(name) => {
                let (ra, dec) = sky.figure(name)?.middle;
                let place = at.moment.fixed(ra, dec);
                let point = to_point(place)?;
                (place.alt > 8.0 && inside(point, -30.0)).then_some((
                    place.alt,
                    tr(sight.name),
                    point,
                ))
            }
            _ => None,
        })
        .collect();
    names.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (_, words, at) in names {
        if scene.labels.iter().filter(|label| !label.bright).count() == 6 {
            break;
        }
        let Some(at) = quiet_spot(&scene, &taken, words, at, 12.0) else {
            continue;
        };
        taken.push(text_box(words, at, 12.0, true));
        scene.labels.push(Label {
            words: words.to_owned(),
            at,
            bright: false,
        });
    }
    scene
}

/// The first of the sides where a name is inside the chart and over no
/// other, else the first inside the chart, else the first
fn free_side(
    taken: &[Rectangle],
    sides: &[(f32, f32)],
    room: impl Fn(f32, f32) -> Rectangle,
) -> (f32, f32) {
    let inside = |side: &&(f32, f32)| {
        let room = room(side.0, side.1);
        room.x >= 0.0
            && room.y >= 0.0
            && room.x + room.width <= WIDTH
            && room.y + room.height <= HEIGHT
    };
    let free = |side: &&(f32, f32)| {
        let room = room(side.0, side.1);
        !taken.iter().any(|other| other.intersects(&room))
    };
    sides
        .iter()
        .find(|side| inside(side) && free(side))
        .or_else(|| sides.iter().find(inside))
        .copied()
        .unwrap_or(sides[0])
}

/// Where a constellation's name, `size` high, covers the fewest of the
/// stars and lines drawn: around the constellation's middle, over no other
/// name. None: there is no room.
fn quiet_spot(
    scene: &Scene,
    taken: &[Rectangle],
    words: &str,
    middle: Point,
    size: f32,
) -> Option<Point> {
    const ACROSS: [f32; 5] = [0.0, -32.0, 32.0, -64.0, 64.0];
    const UP: [f32; 7] = [0.0, -14.0, 14.0, -28.0, 28.0, -42.0, 42.0];
    let mut best: Option<(f32, Point)> = None;
    for (dx, dy) in ACROSS.iter().flat_map(|x| UP.map(|y| (*x, y))) {
        let at = Point::new(middle.x + dx, middle.y + dy);
        let room = text_box(words, at, size, true);
        let inside = room.x >= 0.0
            && room.y >= 0.0
            && room.x + room.width <= WIDTH
            && room.y + room.height <= HEIGHT;
        // (on the constellation itself, the name may leave the chart as it does)
        if (!inside && (dx, dy) != (0.0, 0.0)) || taken.iter().any(|other| other.intersects(&room))
        {
            continue;
        }
        let lines = scene
            .lines
            .iter()
            .filter(|(a, b, _)| crosses(*a, *b, &room));
        let stars = scene.dots.iter().filter(|dot| {
            let reach = Size::new(2.0 * dot.r, 2.0 * dot.r);
            Rectangle::new(Point::new(dot.at.x - dot.r, dot.at.y - dot.r), reach).intersects(&room)
        });
        // A line or a star covered counts as much as going 40 px away
        let covers = lines.count() as f32 * 40.0 + stars.map(|dot| 20.0 * dot.r).sum::<f32>();
        let score = covers + dx.hypot(dy);
        if best.is_none_or(|(least, _)| score < least) {
            best = Some((score, at));
        }
    }
    best.map(|(_, at)| at)
}

/// Whether the line from `a` to `b` goes through a box
fn crosses(a: Point, b: Point, room: &Rectangle) -> bool {
    let (mut from, mut to) = (0.0_f32, 1.0_f32);
    for (start, way, low, high) in [
        (a.x, b.x - a.x, room.x, room.x + room.width),
        (a.y, b.y - a.y, room.y, room.y + room.height),
    ] {
        if way.abs() < f32::EPSILON {
            if start < low || start > high {
                return false;
            }
            continue;
        }
        let (enters, leaves) = ((low - start) / way, (high - start) / way);
        from = from.max(enters.min(leaves));
        to = to.min(enters.max(leaves));
    }
    from <= to
}

/// About where a name is written: its box
fn text_box(words: &str, at: Point, size: f32, centered: bool) -> Rectangle {
    let width = words.chars().count() as f32 * size * 0.55;
    let left = if centered { at.x - width / 2.0 } else { at.x };
    Rectangle::new(
        Point::new(left, at.y - size * 0.7),
        Size::new(width, size * 1.4),
    )
}

/// The night's blues, from the top of the chart down
const NIGHT: [(f32, [f32; 3]); 3] = [
    (0.0, [0.031, 0.059, 0.165]),
    (0.7, [0.063, 0.114, 0.282]),
    (1.0, [0.106, 0.184, 0.408]),
];

/// The night's color at a height of the chart (0 top, 1 bottom)
fn night_at(height: f32) -> Color {
    let height = height.clamp(0.0, 1.0);
    let at = NIGHT
        .windows(2)
        .find(|pair| height <= pair[1].0)
        .unwrap_or(&NIGHT[1..]);
    let ((from, a), (to, b)) = (at[0], at[at.len() - 1]);
    let part = if to > from {
        (height - from) / (to - from)
    } else {
        0.0
    };
    rgb(
        a[0] + (b[0] - a[0]) * part,
        a[1] + (b[1] - a[1]) * part,
        a[2] + (b[2] - a[2]) * part,
    )
}

/// The night field of the wallpapers, darker at the top
fn night(frame: &mut Frame, size: Size, radius: f32) {
    let field = NIGHT.iter().fold(
        gradient::Linear::new(Point::new(0.0, 0.0), Point::new(0.0, size.height)),
        |field, (at, [r, g, b])| field.add_stop(*at, rgb(*r, *g, *b)),
    );
    frame.fill(
        &Path::rounded_rectangle(Point::ORIGIN, size, radius.into()),
        canvas::Fill::from(field),
    );
}

fn star(frame: &mut Frame, dot: &Dot) {
    let color = tint_color(dot.tint);
    if dot.r > 2.0 {
        frame.fill(
            &Path::circle(dot.at, dot.r * 2.4),
            with(color, 0.10 * dot.a),
        );
        frame.fill(
            &Path::circle(dot.at, dot.r * 1.6),
            with(color, 0.14 * dot.a),
        );
    }
    frame.fill(&Path::circle(dot.at, dot.r), with(color, dot.a));
}

fn words(frame: &mut Frame, content: &str, at: Point, color: Color, size: f32, center: bool) {
    frame.fill_text(Text {
        content: content.to_owned(),
        position: at,
        color,
        size: Pixels(size),
        align_x: if center {
            cosmic::iced::widget::text::Alignment::Center
        } else {
            cosmic::iced::widget::text::Alignment::Left
        },
        align_y: cosmic::iced::alignment::Vertical::Center,
        ..Text::default()
    });
}

fn ring(frame: &mut Frame, at: Point, label: &str) {
    frame.stroke(
        &Path::circle(at, 10.0),
        Stroke::default().with_width(1.5).with_color(WHITE),
    );
    if !label.is_empty() {
        words(
            frame,
            label,
            Point::new(at.x + 16.0, at.y),
            WHITE,
            13.0,
            false,
        );
    }
}

/// The ground under the horizon, with the card's round corners
fn ground(frame: &mut Frame, points: &[Point], size: Size, radius: f32) {
    let (w, h) = (size.width, size.height);
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return;
    };
    let shape = Path::new(|path| {
        path.move_to(Point::new(0.0, first.y));
        for point in points {
            path.line_to(*point);
        }
        path.line_to(Point::new(w, last.y));
        path.line_to(Point::new(w, h - radius));
        path.arc_to(Point::new(w, h), Point::new(w - radius, h), radius);
        path.line_to(Point::new(radius, h));
        path.arc_to(Point::new(0.0, h), Point::new(0.0, h - radius), radius);
        path.close();
    });
    frame.fill(&shape, rgb(0.020, 0.035, 0.102));
    let line = Path::new(|path| {
        path.move_to(Point::new(0.0, first.y));
        for point in points {
            path.line_to(*point);
        }
        path.line_to(Point::new(w, last.y));
    });
    frame.stroke(
        &line,
        Stroke::default()
            .with_width(1.0)
            .with_color(with(LINE, 0.35)),
    );
}

/// The chart, as a canvas
pub struct Chart<'a>(pub &'a Scene);

impl<M> canvas::Program<M, cosmic::Theme, cosmic::Renderer> for Chart<'_> {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &cosmic::Renderer,
        _theme: &cosmic::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let scene = self.0;
        let mut frame = Frame::new(renderer, bounds.size());
        let radius = 8.0;
        night(&mut frame, bounds.size(), radius);
        for (from, to, bright) in &scene.lines {
            frame.stroke(
                &Path::line(*from, *to),
                Stroke::default()
                    .with_width(if *bright { 1.6 } else { 1.0 })
                    .with_color(with(LINE, if *bright { 0.95 } else { 0.28 })),
            );
        }
        for dot in &scene.dots {
            star(&mut frame, dot);
        }
        for (name, at, color, start) in &scene.planets {
            frame.fill(&Path::circle(*at, 8.0), with(*color, 0.14));
            frame.fill(&Path::circle(*at, 3.6), *color);
            words(&mut frame, name, *start, WHITE, 13.0, false);
        }
        if let Some((at, lit, angle)) = scene.moon {
            let r = 8.0;
            frame.fill(
                &Path::circle(at, r * 2.2),
                Color {
                    a: 0.07,
                    ..rgb(1.0, 0.98, 0.9)
                },
            );
            frame.fill(&Path::circle(at, r), rgb(0.97, 0.96, 0.88));
            // The part in shadow, away from the Sun, in the sky's color
            let d = 2.0 * r * lit + 0.6;
            let shadow = Point::new(at.x - d * angle.cos(), at.y - d * angle.sin());
            frame.fill(
                &Path::circle(shadow, r + 0.4),
                night_at(at.y / bounds.height),
            );
            words(&mut frame, tr("Moon"), scene.moon_name, WHITE, 13.0, true);
        }
        if !scene.horizon.is_empty() {
            ground(&mut frame, &scene.horizon, bounds.size(), radius);
        }
        for label in &scene.labels {
            // (the others at 4.5:1 or more down to the lightest night)
            let (color, size) = if label.bright {
                (WHITE, 14.0)
            } else {
                (with(LINE, 0.8), 12.0)
            };
            words(&mut frame, &label.words, label.at, color, size, true);
        }
        for (card, at) in &scene.cards {
            words(&mut frame, card, *at, with(LINE, 0.9), 12.0, true);
        }
        if let Some((at, label)) = &scene.ring {
            ring(&mut frame, *at, label);
        }
        if let Some((at, label)) = &scene.radiant {
            // Where the shooting stars seem to come from
            for n in 0..8 {
                let angle = n as f32 * std::f32::consts::TAU / 8.0 + 0.3;
                let (dx, dy) = (angle.cos(), angle.sin());
                let reach = if n % 2 == 0 { 30.0 } else { 19.0 };
                frame.stroke(
                    &Path::line(
                        Point::new(at.x + dx * 9.0, at.y + dy * 9.0),
                        Point::new(at.x + dx * reach, at.y + dy * reach),
                    ),
                    Stroke::default()
                        .with_width(1.4)
                        .with_color(with(WHITE, 0.85)),
                );
            }
            frame.fill(&Path::circle(*at, 2.2), WHITE);
            words(
                &mut frame,
                label,
                Point::new(at.x, at.y - 42.0),
                WHITE,
                13.0,
                true,
            );
        }
        vec![frame.into_geometry()]
    }
}

/// One constellation alone, north up, with the sight ringed (a star, a
/// cluster, a shower's radiant): a picture (SVG) rather than a canvas,
/// which a dialog would draw over a stale copy of the chart
pub fn figure(sight: &Sight, width: f32, height: f32) -> Option<Vec<u8>> {
    let sky = sky();
    let figure = sky.figure(sight.figure?)?;
    let (ra, dec) = figure.middle;
    let flat = |star_ra: f64, star_dec: f64| project_sky(star_ra, star_dec, ra, dec);
    let members: Vec<usize> = figure.chains.iter().flatten().copied().collect();
    let marked = match sight.kind {
        Kind::Star(hr) => sky.star(hr).map(|star| (star.ra, star.dec)),
        Kind::Cluster(ra, dec) | Kind::Faint(ra, dec, _) | Kind::Shower(_, ra, dec) => {
            Some((ra, dec))
        }
        _ => None,
    };
    // The figure and the sight fill the picture
    let (mut left, mut right, mut top, mut bottom) = (f64::MAX, f64::MIN, f64::MIN, f64::MAX);
    let points = members
        .iter()
        .map(|&at| (sky.stars[at].ra, sky.stars[at].dec))
        .chain(marked);
    for (star_ra, star_dec) in points {
        let (x, y, _) = flat(star_ra, star_dec);
        left = left.min(x);
        right = right.max(x);
        bottom = bottom.min(y);
        top = top.max(y);
    }
    let (w, h) = (f64::from(width) - 48.0, f64::from(height) - 40.0);
    let scale = (w / (right - left).max(1e-6)).min(h / (top - bottom).max(1e-6));
    let (mid_x, mid_y) = ((left + right) / 2.0, (top + bottom) / 2.0);
    let to_point = |x: f64, y: f64| {
        (
            f64::from(width) / 2.0 + (x - mid_x) * scale,
            f64::from(height) / 2.0 - (y - mid_y) * scale,
        )
    };
    let inside = |(x, y): (f64, f64)| {
        x > 2.0 && x < f64::from(width) - 2.0 && y > 2.0 && y < f64::from(height) - 2.0
    };
    let hex = |color: Color| {
        let byte = |part: f32| (part.clamp(0.0, 1.0) * 255.0).round() as u8;
        format!(
            "#{:02x}{:02x}{:02x}",
            byte(color.r),
            byte(color.g),
            byte(color.b)
        )
    };
    let circle = |out: &mut String, (x, y): (f64, f64), dot: &Dot| {
        let color = hex(tint_color(dot.tint));
        if dot.r > 2.0 {
            out.push_str(&format!(
                r#"<circle cx="{x:.1}" cy="{y:.1}" r="{:.1}" fill="{color}" fill-opacity="{:.2}"/>"#,
                dot.r * 2.0,
                0.12 * dot.a
            ));
        }
        out.push_str(&format!(
            r#"<circle cx="{x:.1}" cy="{y:.1}" r="{:.2}" fill="{color}" fill-opacity="{:.2}"/>"#,
            dot.r, dot.a
        ));
    };
    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}">"#
    );
    svg.push_str(r#"<defs><linearGradient id="night" x1="0" y1="0" x2="0" y2="1">"#);
    for (at, [r, g, b]) in NIGHT {
        svg.push_str(&format!(
            r#"<stop offset="{at}" stop-color="{}"/>"#,
            hex(rgb(r, g, b))
        ));
    }
    svg.push_str(&format!(
        r#"</linearGradient></defs><rect width="{width}" height="{height}" rx="8" fill="url(#night)"/>"#
    ));
    // The stars around, dim, then the figure
    for (at, star) in sky.stars.iter().enumerate() {
        let (x, y, c) = flat(star.ra, star.dec);
        let point = to_point(x, y);
        if c > 0.5 && star.mag <= FAINTEST && inside(point) && !members.contains(&at) {
            let mut dim = dot(Point::ORIGIN, star.mag, 90.0, star.class);
            dim.a *= 0.55;
            circle(&mut svg, point, &dim);
        }
    }
    let line = hex(LINE);
    for chain in &figure.chains {
        let path: Vec<String> = chain
            .iter()
            .map(|&at| {
                let (x, y, _) = flat(sky.stars[at].ra, sky.stars[at].dec);
                let (x, y) = to_point(x, y);
                format!("{x:.1},{y:.1}")
            })
            .collect();
        svg.push_str(&format!(
            r#"<polyline points="{}" fill="none" stroke="{line}" stroke-opacity="0.9" stroke-width="1.4" stroke-linejoin="round"/>"#,
            path.join(" ")
        ));
    }
    for &at in &members {
        let star = &sky.stars[at];
        let (x, y, _) = flat(star.ra, star.dec);
        let mut bright = dot(Point::ORIGIN, star.mag, 90.0, star.class);
        bright.r = bright.r.max(1.6);
        bright.a = bright.a.max(0.8);
        circle(&mut svg, to_point(x, y), &bright);
    }
    if let Some((star_ra, star_dec)) = marked {
        let (x, y, _) = flat(star_ra, star_dec);
        let (x, y) = to_point(x, y);
        svg.push_str(&format!(
            r##"<circle cx="{x:.1}" cy="{y:.1}" r="9" fill="none" stroke="#ffffff" stroke-width="1.5"/>"##
        ));
    }
    svg.push_str("</svg>");
    Some(svg.into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_keep_off_the_stars_and_lines() {
        let point = Point::new;
        let room = Rectangle::new(point(100.0, 100.0), Size::new(60.0, 20.0));
        assert!(crosses(point(0.0, 110.0), point(300.0, 110.0), &room));
        assert!(crosses(point(130.0, 0.0), point(130.0, 300.0), &room));
        assert!(crosses(point(90.0, 90.0), point(120.0, 130.0), &room));
        assert!(!crosses(point(0.0, 90.0), point(300.0, 90.0), &room));
        assert!(!crosses(point(0.0, 110.0), point(90.0, 110.0), &room));
        // Nothing around: on the middle itself
        let mut scene = Scene::default();
        let middle = point(WIDTH / 2.0, HEIGHT / 2.0);
        assert_eq!(quiet_spot(&scene, &[], "Orion", middle, 12.0), Some(middle));
        // A line and a bright star there: beside them
        let along = |y: f32| (point(0.0, y), point(WIDTH, y), false);
        scene.lines.push(along(middle.y));
        scene
            .dots
            .push(dot(point(middle.x, middle.y - 14.0), 0.5, 90.0, b'K'));
        let at = quiet_spot(&scene, &[], "Orion", middle, 12.0).expect("a place");
        assert_eq!(at, point(middle.x, middle.y + 14.0));
        // Another name everywhere: none
        let whole = Rectangle::new(Point::ORIGIN, Size::new(WIDTH, HEIGHT));
        assert_eq!(quiet_spot(&scene, &[whole], "Orion", middle, 12.0), None);
    }
}
