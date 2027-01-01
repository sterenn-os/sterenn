// A constellation in a picture (SVG): where its stars go, and its lines. The
// missions' figure (missions_view.rs) and the tour's opening
// (tour_opening.rs).

/// Its place, y up, and its magnitude
pub type Star = (f32, f32, f32);

/// The place of each star in a picture, the figure in its middle, as large
/// as `room` (its width and height) lets it be
pub fn places(stars: &[Star], picture: (f32, f32), room: (f32, f32)) -> Vec<(f32, f32)> {
    let (mut left, mut right, mut bottom, mut top) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    for (x, y, _) in stars {
        left = left.min(*x);
        right = right.max(*x);
        bottom = bottom.min(*y);
        top = top.max(*y);
    }
    let scale = (room.0 / (right - left).max(1e-6)).min(room.1 / (top - bottom).max(1e-6));
    let place = |(x, y, _): &Star| {
        (
            picture.0 / 2.0 + (x - (left + right) / 2.0) * scale,
            picture.1 / 2.0 - (y - (top + bottom) / 2.0) * scale,
        )
    };
    stars.iter().map(place).collect()
}

/// The point `part` of the way from one to the other
pub fn along(from: (f32, f32), to: (f32, f32), part: f32) -> (f32, f32) {
    (
        from.0 + (to.0 - from.0) * part,
        from.1 + (to.1 - from.1) * part,
    )
}

pub fn line(
    svg: &mut String,
    (x1, y1): (f32, f32),
    (x2, y2): (f32, f32),
    color: &str,
    width: f32,
    opacity: f32,
) {
    svg.push_str(&format!(
        r#"<line x1="{x1:.1}" y1="{y1:.1}" x2="{x2:.1}" y2="{y2:.1}" stroke="{color}" stroke-opacity="{opacity:.2}" stroke-width="{width:.2}" stroke-linecap="round"/>"#
    ));
}

/// For the tests of what is drawn: no number that is not one, no size below
/// 0, no opacity out of 0 to 1
#[cfg(test)]
pub fn sound(svg: &str) {
    assert!(svg.starts_with("<svg ") && svg.ends_with("</svg>"));
    assert!(!svg.contains("NaN") && !svg.contains("inf"), "{svg}");
    for (name, most) in [
        ("r", f32::MAX),
        ("stroke-width", f32::MAX),
        ("opacity", 1.0),
        ("fill-opacity", 1.0),
        ("stroke-opacity", 1.0),
    ] {
        for after in svg.split(&format!(r#" {name}=""#)).skip(1) {
            let value = after.split('"').next().unwrap_or_default();
            let number: f32 = value.parse().expect("a number");
            assert!((0.0..=most).contains(&number), "{name}={value}: {svg}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_figure_is_in_the_middle_of_its_picture() {
        let wide = [(-1.0, 0.0, 1.0), (1.0, 0.0, 2.0), (0.0, 1.0, 3.0)];
        let (picture, room) = ((300.0, 200.0), (200.0, 150.0));
        let places_wide = places(&wide, picture, room);
        assert_eq!(places_wide, [(50.0, 150.0), (250.0, 150.0), (150.0, 50.0)]);
        // As high as its room, no more
        let high = wide.map(|(x, y, magnitude)| (x, 3.0 * y, magnitude));
        let places_high = places(&high, picture, room);
        assert_eq!(places_high, [(100.0, 175.0), (200.0, 175.0), (150.0, 25.0)]);
        // One star alone
        assert_eq!(places(&wide[..1], picture, room), [(150.0, 100.0)]);
        assert_eq!(along((0.0, 10.0), (100.0, 30.0), 0.5), (50.0, 20.0));
    }
}
