// What moves in the tour's windows: a moment that plays once, in a picture
// drawn again at each frame (docs/interface.md, "Motion"). A picture is drawn
// from the seconds since its first frame, so a slow screen skips some and the
// moment takes the same time.

use cosmic::iced::{Subscription, window};
use std::time::Instant;

/// A moment that plays, from its first frame
#[derive(Clone, Copy, Debug)]
pub struct Moment {
    start: Option<Instant>,
    at: f32,
    lasts: f32,
}

impl Moment {
    /// None when nothing is to move: its window shows how it ends
    pub fn new(lasts: f32) -> Option<Self> {
        plays().then_some(Moment {
            start: None,
            at: 0.0,
            lasts,
        })
    }

    pub fn started(&self) -> bool {
        self.start.is_some()
    }

    /// The seconds since the first frame
    pub fn at(&self) -> f32 {
        self.at
    }

    /// A frame, drawn `now`. False once the moment is over
    pub fn goes_on(&mut self, now: Instant) -> bool {
        let start = *self.start.get_or_insert(now);
        self.at = now.duration_since(start).as_secs_f32();
        self.at < self.lasts
    }
}

/// Whether anything moves at all. COSMIC has no setting for less motion yet:
/// it will be read here
#[cfg(not(test))]
fn plays() -> bool {
    true
}

/// The tests see how each moment ends, unless they ask to see it play
#[cfg(test)]
pub static PLAYS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(test)]
fn plays() -> bool {
    PLAYS.load(std::sync::atomic::Ordering::Relaxed)
}

/// Each time the window is drawn. Asked for while a moment plays only: each
/// frame brings the next one
pub fn frames() -> Subscription<Instant> {
    window::frames().map(|(_, now)| now)
}

/// How far `at` is from `start` to `end`: 0 before, 1 after
pub fn part(at: f32, start: f32, end: f32) -> f32 {
    ((at - start) / (end - start)).clamp(0.0, 1.0)
}

/// Fast, then slower and slower
pub fn slows(part: f32) -> f32 {
    1.0 - (1.0 - part).powi(3)
}

/// Slow at both ends
pub fn glides(part: f32) -> f32 {
    if part < 0.5 {
        4.0 * part.powi(3)
    } else {
        1.0 - (2.0 - 2.0 * part).powi(3) / 2.0
    }
}

/// Goes a little too far (the more with `over`), then comes back
pub fn springs(part: f32, over: f32) -> f32 {
    let left = part - 1.0;
    1.0 + (over + 1.0) * left.powi(3) + over * left.powi(2)
}

/// Comes, and goes
pub fn swells(part: f32) -> f32 {
    (std::f32::consts::PI * part).sin().max(0.0)
}

#[cfg(test)]
impl Moment {
    /// One that lasts that long, `at` seconds after its start
    pub fn sample(lasts: f32, at: f32) -> Self {
        Moment {
            start: Some(Instant::now()),
            at,
            lasts,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_moment_is_over_on_time() {
        let mut moment = Moment::sample(2.0, 0.0);
        moment.start = None;
        // (a slow screen: few pictures, the same time)
        let first = Instant::now();
        for (at, goes_on) in [(0.0, true), (1.5, true), (1.9, true), (2.5, false)] {
            assert_eq!(
                moment.goes_on(first + Duration::from_secs_f32(at)),
                goes_on,
                "{at}"
            );
            assert!((moment.at() - at).abs() < 0.001);
            assert!(moment.started());
        }
    }

    #[test]
    fn each_curve_goes_from_start_to_end() {
        let near = |value: f32, wanted: f32| assert!((value - wanted).abs() < 0.001, "{value}");
        for (at, slow, glide, spring, swell) in [
            (0.0, 0.0, 0.0, 0.0, 0.0),
            (0.5, 0.875, 0.5, 1.125, 1.0),
            (1.0, 1.0, 1.0, 1.0, 0.0),
        ] {
            near(slows(at), slow);
            near(glides(at), glide);
            near(springs(at, 2.0), spring);
            near(swells(at), swell);
        }
        near(part(0.0, 1.0, 3.0), 0.0);
        near(part(2.0, 1.0, 3.0), 0.5);
        near(part(f32::INFINITY, 1.0, 3.0), 1.0);
    }
}
