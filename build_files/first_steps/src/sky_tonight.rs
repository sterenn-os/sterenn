// Tonight's sky: when each sight can be seen, and the three of the
// evening. "The evening" is every ten minutes from dusk (the Sun 6 degrees
// under the horizon) for four hours; a day runs from noon to noon. The
// thresholds were tried on a year of evenings before they were written
// here.

use crate::sky_astro::{Moment, PLANETS, Place, Planet, apart};
use crate::sky_data::sky;
use crate::sky_sights::{Kind, Phase, SIGHTS, Sight};

const STEP: i64 = 600;
/// Moments of an evening: four hours
const EVENING: usize = 25;
const DAY: i64 = 86_400;

/// The sky at one moment, computed once for every sight
pub struct Snapshot {
    pub moment: Moment,
    pub sun: Place,
    pub moon: Place,
    /// The lit part of the Moon, 0 to 1
    pub lit: f64,
    pub planets: [Place; 5],
}

impl Snapshot {
    pub fn new(unix: i64, lat: f64, lon: f64) -> Snapshot {
        let moment = Moment::new(unix, lat, lon);
        Snapshot {
            moment,
            sun: moment.sun(),
            moon: moment.moon(),
            lit: moment.moon_lit(),
            planets: PLANETS.map(|planet| moment.planet(planet)),
        }
    }

    pub fn planet(&self, which: Planet) -> Place {
        let at = PLANETS
            .iter()
            .position(|planet| *planet == which)
            .unwrap_or(0);
        self.planets[at]
    }

    fn dark_moon(&self, lit: f64) -> bool {
        self.moon.alt < 0.0 || self.lit < lit
    }
}

/// The date of a day number: (year, month, day)
pub fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let of_era = z - era * 146_097;
    let year_of_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let mp = (5 * of_year + 2) / 153;
    let day = (of_year - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// The place and the clock's offset from UTC, in seconds
#[derive(Clone, Copy, Debug)]
pub struct Here {
    pub lat: f64,
    pub lon: f64,
    pub offset: i64,
}

impl Here {
    /// The evening a moment belongs to: its day number (noon to noon, by
    /// the clock)
    pub fn evening_of(&self, unix: i64) -> i64 {
        (unix + self.offset - DAY / 2).div_euclid(DAY)
    }

    /// "20:30" by the clock
    pub fn clock(&self, unix: i64) -> String {
        let minute = (unix + self.offset).rem_euclid(DAY) / 60;
        format!("{:02}:{:02}", minute / 60, minute % 60)
    }

    /// Noon of a day, by the Sun at this longitude
    fn noon(&self, day: i64) -> i64 {
        day * DAY + DAY / 2 - (self.lon / 15.0 * 3600.0) as i64
    }

    /// The evening of a day: every ten minutes from dusk, four hours (empty
    /// when the sky stays light)
    pub fn evening(&self, day: i64) -> Vec<Snapshot> {
        let noon = self.noon(day);
        let mut moments = Vec::new();
        for step in 0..18 * 6 {
            let unix = noon + step * STEP;
            let moment = Moment::new(unix, self.lat, self.lon);
            if moment.sun().alt < -6.0 {
                moments.push(Snapshot::new(unix, self.lat, self.lon));
                if moments.len() == EVENING {
                    break;
                }
            } else if !moments.is_empty() {
                break;
            }
        }
        moments
    }

    /// The hours the chart steps through: each full hour between dusk and
    /// dawn (by the clock); the one around midnight when the sky stays
    /// light
    pub fn hours(&self, day: i64) -> Vec<i64> {
        let noon = self.noon(day);
        let dark = |unix: i64| Moment::new(unix, self.lat, self.lon).sun().alt < -6.0;
        let dusk = (0..24 * 6)
            .map(|step| noon + step * STEP)
            .find(|unix| dark(*unix));
        let Some(dusk) = dusk else {
            let midnight = (day + 1) * DAY - self.offset;
            return vec![midnight];
        };
        let dawn = (1..24 * 6)
            .map(|step| dusk + step * STEP)
            .find(|unix| !dark(*unix))
            .unwrap_or(dusk + DAY / 2);
        let first = (dusk + self.offset).div_euclid(3600) * 3600 + 3600 - self.offset;
        let hours: Vec<i64> = (0..24)
            .map(|hour| first + hour * 3600)
            .take_while(|unix| *unix <= dawn)
            .collect();
        if hours.is_empty() { vec![first] } else { hours }
    }
}

const PLANET_NEEDS: [(Planet, f64, f64); 5] = [
    (Planet::Mercury, 5.0, -5.5),
    (Planet::Venus, 6.0, -6.0),
    (Planet::Mars, 8.0, -8.0),
    (Planet::Jupiter, 6.0, -6.0),
    (Planet::Saturn, 8.0, -8.0),
];
/// The constellations too faint for a moonlit sky
const FAINT: [&str; 5] = ["Cnc", "Psc", "Aqr", "Cap", "Lib"];
/// The Summer Triangle: Vega, Deneb, Altair
const TRIANGLE: [u32; 3] = [7001, 7924, 7557];

fn phase(lit: f64) -> Phase {
    if lit < 0.35 {
        Phase::Crescent
    } else if lit < 0.65 {
        Phase::Half
    } else if lit < 0.97 {
        Phase::Gibbous
    } else {
        Phase::Full
    }
}

fn planet_seen(which: Planet, sky: &Snapshot) -> Option<Place> {
    let (_, high, sun) = PLANET_NEEDS.iter().find(|(planet, ..)| *planet == which)?;
    let place = sky.planet(which);
    (place.alt >= *high && sky.sun.alt < *sun).then_some(place)
}

/// Where a sight is when it can be seen at this moment
pub fn seen_at(kind: Kind, at: &Snapshot) -> Option<Place> {
    let sun = at.sun.alt;
    let fixed = |ra: f64, dec: f64| at.moment.fixed(ra, dec);
    match kind {
        Kind::Moon(which) => {
            (at.moon.alt >= 5.0 && sun <= -6.0 && phase(at.lit) == which).then_some(at.moon)
        }
        Kind::Earthshine => ((0.03..=0.25).contains(&at.lit) && at.moon.alt >= 8.0 && sun <= -6.0)
            .then_some(at.moon),
        Kind::Planet(which) => planet_seen(which, at),
        Kind::Star(hr) => {
            let star = sky().star(hr)?;
            let place = fixed(star.ra, star.dec);
            let dark = if star.mag < 1.5 { -8.0 } else { -10.0 };
            (place.alt >= 8.0 && sun < dark).then_some(place)
        }
        Kind::Constellation(name) => {
            let (ra, dec) = sky().figure(name)?.middle;
            let place = fixed(ra, dec);
            let moon = !FAINT.contains(&name) || at.dark_moon(0.6);
            (place.alt >= 15.0 && sun < -12.0 && moon).then_some(place)
        }
        Kind::Cluster(ra, dec) => {
            let place = fixed(ra, dec);
            (place.alt >= 15.0 && sun < -12.0).then_some(place)
        }
        Kind::Faint(ra, dec, high) => {
            let place = fixed(ra, dec);
            (place.alt >= high && sun < -15.0 && at.dark_moon(0.25)).then_some(place)
        }
        Kind::MilkyWay => {
            if sun >= -15.0 || !at.dark_moon(0.25) {
                return None;
            }
            // The Swan's part, high, or the bright middle towards the Archer
            let north = fixed(310.36, 45.28);
            let south = fixed(270.0, -27.0);
            if north.alt >= 40.0 {
                Some(north)
            } else {
                (south.alt >= 15.0).then_some(south)
            }
        }
        Kind::Triangle => {
            let places: Vec<Place> = TRIANGLE
                .iter()
                .filter_map(|hr| sky().star(*hr))
                .map(|star| fixed(star.ra, star.dec))
                .collect();
            let high = places.len() == 3 && places.iter().all(|place| place.alt >= 15.0);
            (high && sun < -10.0).then(|| places[0])
        }
        Kind::Shower(peak, ra, dec) => {
            let off = (at.moment.sun_longitude() - peak + 540.0).rem_euclid(360.0) - 180.0;
            let place = fixed(ra, dec);
            (off.abs() <= 1.0 && place.alt >= 15.0 && sun < -12.0 && at.dark_moon(0.9))
                .then_some(place)
        }
        Kind::MoonNearPlanet => {
            if at.moon.alt < 8.0 || sun > -6.0 {
                return None;
            }
            near_planet(at).map(|_| at.moon)
        }
    }
}

/// The planet seen next to the Moon (within 5 degrees), if any
pub fn near_planet(at: &Snapshot) -> Option<Planet> {
    [Planet::Venus, Planet::Jupiter, Planet::Mars, Planet::Saturn]
        .into_iter()
        .find(|planet| planet_seen(*planet, at).is_some_and(|place| apart(place, at.moon) <= 5.0))
}

/// When a sight can be seen this evening
#[derive(Clone, Copy, Debug)]
pub struct Seen {
    pub first: i64,
    pub last: i64,
    /// Its highest place, and when
    pub best: Place,
    pub best_at: i64,
    /// From dusk, and until the evening's end
    pub from_dusk: bool,
    pub to_end: bool,
}

pub fn seen(sight: &Sight, evening: &[Snapshot]) -> Option<Seen> {
    let mut found: Option<Seen> = None;
    for (at, moment) in evening.iter().enumerate() {
        let Some(place) = seen_at(sight.kind, moment) else {
            continue;
        };
        let unix = moment.moment.unix;
        let entry = found.get_or_insert(Seen {
            first: unix,
            last: unix,
            best: place,
            best_at: unix,
            from_dusk: at == 0,
            to_end: false,
        });
        entry.last = unix;
        entry.to_end = at + 1 == evening.len();
        if place.alt > entry.best.alt {
            entry.best = place;
            entry.best_at = unix;
        }
    }
    found
}

fn by_id(ids: &[&str]) -> Vec<&'static Sight> {
    ids.iter()
        .filter_map(|id| crate::sky_sights::by_id(id))
        .collect()
}

const MOON: [&str; 5] = [
    "earthshine",
    "moon-crescent",
    "moon-half",
    "moon-gibbous",
    "moon-full",
];
const SPECIAL: [&str; 7] = [
    "pleiades",
    "hyades",
    "orion-nebula",
    "andromeda-galaxy",
    "milky-way",
    "summer-triangle",
    "magellanic-cloud",
];
const PLANETS_FIRST: [&str; 5] = ["mercury", "venus", "jupiter", "mars", "saturn"];

/// What happens only some evenings: a meteor shower at its peak, else the
/// Moon next to a planet
pub fn event(evening: &[Snapshot]) -> Option<&'static Sight> {
    SIGHTS
        .iter()
        .filter(|sight| matches!(sight.kind, Kind::Shower(..)))
        .chain(crate::sky_sights::by_id("moon-near-planet"))
        .find(|sight| seen(sight, evening).is_some())
}

/// The three rows of the evening. `noted`: what the notebook had before
/// tonight, so that a sight noted tonight does not change them. `edition`:
/// the constellation of this Sterenn OS release.
pub fn proposal(
    evening: &[Snapshot],
    noted: &dyn Fn(&str) -> bool,
    edition: Option<&str>,
) -> Vec<&'static Sight> {
    let up = |sights: Vec<&'static Sight>| -> Vec<(&'static Sight, Seen)> {
        sights
            .into_iter()
            .filter_map(|sight| seen(sight, evening).map(|when| (sight, when)))
            .collect()
    };
    let first_new = |sights: &[(&'static Sight, Seen)]| {
        sights
            .iter()
            .find(|(sight, _)| !noted(sight.id))
            .map(|(sight, _)| *sight)
    };
    let mut rows = Vec::new();
    let moon = up(by_id(&MOON));
    let special = up(by_id(&SPECIAL));
    let first = event(evening)
        .or_else(|| first_new(&moon))
        .or_else(|| first_new(&special))
        .or_else(|| moon.last().map(|(sight, _)| *sight))
        .or_else(|| special.first().map(|(sight, _)| *sight));
    rows.extend(first);
    let planets = up(by_id(&PLANETS_FIRST));
    let mut stars = up(SIGHTS
        .iter()
        .filter(|sight| matches!(sight.kind, Kind::Star(_)))
        .collect());
    let magnitude = |sight: &Sight| match sight.kind {
        Kind::Star(hr) => sky().star(hr).map_or(9.0, |star| star.mag),
        _ => 9.0,
    };
    stars.sort_by(|a, b| magnitude(a.0).total_cmp(&magnitude(b.0)));
    let second = first_new(&planets)
        .or_else(|| first_new(&stars))
        .or_else(|| planets.first().map(|(sight, _)| *sight))
        .or_else(|| stars.first().map(|(sight, _)| *sight));
    rows.extend(second);
    let mut figures = up(SIGHTS
        .iter()
        .filter(|sight| matches!(sight.kind, Kind::Constellation(_)))
        .collect());
    figures.sort_by(|a, b| b.1.best.alt.total_cmp(&a.1.best.alt));
    let ours = edition.and_then(|name| {
        figures
            .iter()
            .find(|(sight, _)| sight.id == name && !noted(name))
            .map(|(sight, _)| *sight)
    });
    let third = ours
        .or_else(|| first_new(&figures))
        .or_else(|| figures.first().map(|(sight, _)| *sight));
    rows.extend(third);
    rows
}

/// The sights the notebook lists for a place: those it can see on at
/// least one evening of the year (every fifth evening, and the showers'
/// peaks)
pub fn reachable(here: &Here, from_day: i64) -> Vec<&'static Sight> {
    let mut found: Vec<bool> = vec![false; SIGHTS.len()];
    let mut look = |evening: &[Snapshot], showers: bool| {
        for (at, sight) in SIGHTS.iter().enumerate() {
            let shower = matches!(sight.kind, Kind::Shower(..));
            if !found[at] && shower == showers {
                // (the Moon of one year must not hide a shower for good)
                found[at] = if shower {
                    let Kind::Shower(peak, ra, dec) = sight.kind else {
                        continue;
                    };
                    evening.iter().any(|at| {
                        let off =
                            (at.moment.sun_longitude() - peak + 540.0).rem_euclid(360.0) - 180.0;
                        off.abs() <= 1.0
                            && at.sun.alt < -12.0
                            && at.moment.fixed(ra, dec).alt >= 15.0
                    })
                } else {
                    seen(sight, evening).is_some()
                };
            }
        }
    };
    for step in 0..73 {
        look(&here.evening(from_day + step * 5), false);
    }
    for sight in SIGHTS {
        if let Kind::Shower(peak, ..) = sight.kind
            && let Some(day) = peak_day(here, from_day, peak)
        {
            for day in day - 1..=day + 1 {
                look(&here.evening(day), true);
            }
        }
    }
    SIGHTS
        .iter()
        .zip(found)
        .filter(|(_, found)| *found)
        .map(|(sight, _)| sight)
        .collect()
}

/// The evening when the Sun reaches a longitude, within the coming year
fn peak_day(here: &Here, from_day: i64, longitude: f64) -> Option<i64> {
    let at = |day: i64| Moment::new(here.noon(day), here.lat, here.lon).sun_longitude();
    let ahead = (longitude - at(from_day)).rem_euclid(360.0) / 0.9856;
    let guess = from_day + ahead.round() as i64;
    (guess - 3..=guess + 3).min_by(|a, b| {
        let off = |day: i64| ((at(day) - longitude + 540.0).rem_euclid(360.0) - 180.0).abs();
        off(*a).total_cmp(&off(*b))
    })
}

/// When a sight is next in the evening sky: days from now (None: not in
/// the coming year)
pub fn next_evening(sight: &Sight, here: &Here, from_day: i64) -> Option<i64> {
    if let Kind::Shower(peak, ..) = sight.kind {
        // Each year at the same date, whatever the Moon does that year
        let day = peak_day(here, from_day + 1, peak)?;
        return Some(day - from_day);
    }
    let days = (1..=10).chain((15..=365).step_by(5));
    days.into_iter()
        .find(|ahead| seen(sight, &here.evening(from_day + ahead)).is_some())
}

/// The eight points of the compass, and overhead, for a place in the sky
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Towards {
    North,
    NorthEast,
    East,
    SouthEast,
    South,
    SouthWest,
    West,
    NorthWest,
    Overhead,
}

pub fn towards(place: Place) -> Towards {
    if place.alt >= 70.0 {
        return Towards::Overhead;
    }
    const POINTS: [Towards; 8] = [
        Towards::North,
        Towards::NorthEast,
        Towards::East,
        Towards::SouthEast,
        Towards::South,
        Towards::SouthWest,
        Towards::West,
        Towards::NorthWest,
    ];
    let at = ((place.az + 22.5).rem_euclid(360.0) / 45.0) as usize;
    POINTS[at % 8]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Days since 1970-01-01 of a date
    fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
        let year = if month <= 2 { year - 1 } else { year };
        let era = year.div_euclid(400);
        let of_era = year - era * 400;
        let month = i64::from(month);
        let of_year =
            (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + i64::from(day) - 1;
        let of_era_days = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
        era * 146_097 + of_era_days - 719_468
    }

    const LUXEMBOURG: Here = Here {
        lat: 49.6117,
        lon: 6.1319,
        offset: 3600,
    };
    /// 2026-12-14
    const DAY_OF: i64 = 20_801;

    #[test]
    fn dates() {
        assert_eq!(days_from_civil(2026, 12, 14), DAY_OF);
        assert_eq!(civil(DAY_OF), (2026, 12, 14));
        assert_eq!(civil(days_from_civil(2024, 2, 29)), (2024, 2, 29));
        assert_eq!(civil(0), (1970, 1, 1));
        // 22:00 and 03:00 the next night belong to the same evening
        let ten = 1_797_282_000;
        assert_eq!(LUXEMBOURG.clock(ten), "22:00");
        assert_eq!(LUXEMBOURG.evening_of(ten), DAY_OF);
        assert_eq!(LUXEMBOURG.evening_of(ten + 5 * 3600), DAY_OF);
    }

    #[test]
    fn an_evening_in_luxembourg() {
        let evening = LUXEMBOURG.evening(DAY_OF);
        assert_eq!(evening.len(), EVENING);
        // Dusk (the Sun 6 degrees under) at about 17:10
        assert_eq!(LUXEMBOURG.clock(evening[0].moment.unix), "17:15");
        let rows = proposal(&evening, &|_| false, Some("UMi"));
        let ids: Vec<&str> = rows.iter().map(|sight| sight.id).collect();
        assert_eq!(ids, ["geminids", "saturn", "UMi"]);
        // Once those are noted, the next ones
        let noted = |id: &str| ids.contains(&id);
        let rows = proposal(&evening, &noted, Some("UMi"));
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].id, "geminids");
        assert_ne!(rows[1].id, "saturn");
        assert_ne!(rows[2].id, "UMi");
        let hours = LUXEMBOURG.hours(DAY_OF);
        assert_eq!(LUXEMBOURG.clock(hours[0]), "18:00");
        assert_eq!(LUXEMBOURG.clock(*hours.last().unwrap()), "07:00");
    }

    #[test]
    fn a_year_from_luxembourg() {
        let sights = reachable(&LUXEMBOURG, DAY_OF);
        let ids: Vec<&str> = sights.iter().map(|sight| sight.id).collect();
        for never in [
            "Cru",
            "Cen",
            "canopus",
            "alpha-centauri",
            "magellanic-cloud",
            "acrux",
        ] {
            assert!(!ids.contains(&never), "{never} from Luxembourg");
        }
        for seen in [
            "geminids",
            "perseids",
            "UMi",
            "Ori",
            "milky-way",
            "andromeda-galaxy",
        ] {
            assert!(ids.contains(&seen), "{seen} not from Luxembourg");
        }
        assert!((58..=66).contains(&ids.len()), "{} sights", ids.len());
        let orion = crate::sky_sights::by_id("Ori").unwrap();
        assert!(next_evening(orion, &LUXEMBOURG, DAY_OF).is_some_and(|days| days <= 10));
        let perseids = crate::sky_sights::by_id("perseids").unwrap();
        let days = next_evening(perseids, &LUXEMBOURG, DAY_OF).unwrap();
        assert_eq!(civil(DAY_OF + days).1, 8);
    }

    #[test]
    fn points_of_the_compass() {
        assert_eq!(
            towards(Place {
                alt: 20.0,
                az: 350.0
            }),
            Towards::North
        );
        assert_eq!(
            towards(Place {
                alt: 20.0,
                az: 225.0
            }),
            Towards::SouthWest
        );
        assert_eq!(
            towards(Place {
                alt: 75.0,
                az: 90.0
            }),
            Towards::Overhead
        );
    }
}
