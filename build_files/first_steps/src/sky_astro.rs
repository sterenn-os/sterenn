// Tonight's sky: where the Sun, the Moon, the planets and the stars are,
// computed here without the network. Precise to a tenth of a degree for the
// planets and half a degree for the Moon from 1800 to 2050, more than a
// chart of the whole sky needs. Angles in degrees, times in seconds since
// 1970 (UTC).
//
// The Sun and the Moon: the low-precision series of the Astronomical
// Almanac. The planets: JPL's approximate Keplerian elements (Standish).
// The stars: J2000 positions moved by the precession.

fn sin(degrees: f64) -> f64 {
    degrees.to_radians().sin()
}

fn cos(degrees: f64) -> f64 {
    degrees.to_radians().cos()
}

/// An angle between 0 and 360
pub fn wrap(degrees: f64) -> f64 {
    degrees.rem_euclid(360.0)
}

/// Julian centuries since J2000
fn centuries(unix: i64) -> f64 {
    (julian_day(unix) - 2_451_545.0) / 36_525.0
}

fn julian_day(unix: i64) -> f64 {
    unix as f64 / 86_400.0 + 2_440_587.5
}

/// The mean sidereal time at Greenwich
fn sidereal(unix: i64) -> f64 {
    let day = julian_day(unix);
    let t = (day - 2_451_545.0) / 36_525.0;
    wrap(280.460_618_37 + 360.985_647_366_29 * (day - 2_451_545.0) + 0.000_387_933 * t * t)
}

fn obliquity(t: f64) -> f64 {
    23.439_291 - 0.013_004_2 * t
}

/// How far the equinox moved along the ecliptic since J2000
fn precession(t: f64) -> f64 {
    1.396_971 * t + 0.000_308_6 * t * t
}

/// Ecliptic longitude and latitude to right ascension and declination
fn to_equator(lon: f64, lat: f64, eps: f64) -> (f64, f64) {
    let x = cos(lat) * cos(lon);
    let y = cos(lat) * sin(lon) * cos(eps) - sin(lat) * sin(eps);
    let z = cos(lat) * sin(lon) * sin(eps) + sin(lat) * cos(eps);
    (
        wrap(y.atan2(x).to_degrees()),
        z.clamp(-1.0, 1.0).asin().to_degrees(),
    )
}

fn to_ecliptic(ra: f64, dec: f64, eps: f64) -> (f64, f64) {
    let x = cos(dec) * cos(ra);
    let y = cos(dec) * sin(ra) * cos(eps) + sin(dec) * sin(eps);
    let z = -cos(dec) * sin(ra) * sin(eps) + sin(dec) * cos(eps);
    (
        wrap(y.atan2(x).to_degrees()),
        z.clamp(-1.0, 1.0).asin().to_degrees(),
    )
}

/// The Sun's ecliptic longitude
fn sun_longitude(t: f64) -> f64 {
    let n = t * 36_525.0;
    let mean = 280.460 + 0.985_647_4 * n;
    let anomaly = 357.528 + 0.985_600_3 * n;
    wrap(mean + 1.915 * sin(anomaly) + 0.020 * sin(2.0 * anomaly))
}

/// The Moon's ecliptic longitude and latitude, and its parallax
fn moon(t: f64) -> (f64, f64, f64) {
    let lon = 218.32 + 481_267.881 * t + 6.29 * sin(135.0 + 477_198.87 * t)
        - 1.27 * sin(259.3 - 413_335.36 * t)
        + 0.66 * sin(235.7 + 890_534.22 * t)
        + 0.21 * sin(269.9 + 954_397.74 * t)
        - 0.19 * sin(357.5 + 35_999.05 * t)
        - 0.11 * sin(186.5 + 966_404.03 * t);
    let lat = 5.13 * sin(93.3 + 483_202.02 * t) + 0.28 * sin(228.2 + 960_400.89 * t)
        - 0.28 * sin(318.3 + 6_003.15 * t)
        - 0.17 * sin(217.6 - 407_332.21 * t);
    let parallax = 0.9508
        + 0.0518 * cos(135.0 + 477_198.87 * t)
        + 0.0095 * cos(259.3 - 413_335.36 * t)
        + 0.0078 * cos(235.7 + 890_534.22 * t)
        + 0.0028 * cos(269.9 + 954_397.74 * t);
    (wrap(lon), lat, parallax)
}

/// The planets the chart shows, in the order of PLANETS
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Planet {
    Mercury,
    Venus,
    Mars,
    Jupiter,
    Saturn,
}

pub const PLANETS: [Planet; 5] = [
    Planet::Mercury,
    Planet::Venus,
    Planet::Mars,
    Planet::Jupiter,
    Planet::Saturn,
];

/// a, e, I, L, longitude of perihelion, of the node, then what each gains
/// in a century (J2000 ecliptic)
const ELEMENTS: [[f64; 12]; 6] = [
    [
        0.387_099_27,
        0.205_635_93,
        7.004_979_02,
        252.250_323_5,
        77.457_796_28,
        48.330_765_93,
        0.000_000_37,
        0.000_019_06,
        -0.005_947_49,
        149_472.674_111_75,
        0.160_476_89,
        -0.125_340_81,
    ],
    [
        0.723_335_66,
        0.006_776_72,
        3.394_676_05,
        181.979_099_5,
        131.602_467_18,
        76.679_842_55,
        0.000_003_9,
        -0.000_041_07,
        -0.000_788_9,
        58_517.815_387_29,
        0.002_683_29,
        -0.277_694_18,
    ],
    [
        1.523_710_34,
        0.093_394_1,
        1.849_691_42,
        -4.553_432_05,
        -23.943_629_59,
        49.559_538_91,
        0.000_018_47,
        0.000_078_82,
        -0.008_131_31,
        19_140.302_684_99,
        0.444_410_88,
        -0.292_573_43,
    ],
    [
        5.202_887,
        0.048_386_24,
        1.304_396_95,
        34.396_440_51,
        14.728_479_83,
        100.473_909_09,
        -0.000_116_07,
        -0.000_132_53,
        -0.001_837_14,
        3_034.746_127_75,
        0.212_526_68,
        0.204_691_06,
    ],
    [
        9.536_675_94,
        0.053_861_79,
        2.485_991_87,
        49.954_244_23,
        92.598_878_31,
        113.662_424_48,
        -0.001_250_6,
        -0.000_509_91,
        0.001_936_09,
        1_222.493_622_01,
        -0.418_972_16,
        -0.288_677_94,
    ],
    // The Earth (with the Moon)
    [
        1.000_002_61,
        0.016_711_23,
        -0.000_015_31,
        100.464_571_66,
        102.937_681_93,
        0.0,
        0.000_005_62,
        -0.000_043_92,
        -0.012_946_68,
        35_999.372_449_81,
        0.323_273_64,
        0.0,
    ],
];

/// Where a planet is around the Sun (au, J2000 ecliptic)
fn heliocentric(elements: &[f64; 12], t: f64) -> [f64; 3] {
    let [a0, e0, i0, l0, p0, n0, da, de, di, dl, dp, dn] = *elements;
    let (a, e, i) = (a0 + da * t, e0 + de * t, i0 + di * t);
    let (l, perihelion, node) = (l0 + dl * t, p0 + dp * t, n0 + dn * t);
    let mean = wrap(l - perihelion).to_radians();
    // Kepler's equation, by Newton's method
    let mut eccentric = mean;
    for _ in 0..8 {
        eccentric -= (eccentric - e * eccentric.sin() - mean) / (1.0 - e * eccentric.cos());
    }
    let x = a * (eccentric.cos() - e);
    let y = a * (1.0 - e * e).sqrt() * eccentric.sin();
    let w = perihelion - node;
    let (cw, sw, cn, sn, ci, si) = (cos(w), sin(w), cos(node), sin(node), cos(i), sin(i));
    [
        (cw * cn - sw * sn * ci) * x + (-sw * cn - cw * sn * ci) * y,
        (cw * sn + sw * cn * ci) * x + (-sw * sn + cw * cn * ci) * y,
        (sw * si) * x + (cw * si) * y,
    ]
}

/// A planet's ecliptic longitude and latitude of date, seen from the Earth
fn planet(planet: Planet, t: f64) -> (f64, f64) {
    let p = heliocentric(&ELEMENTS[planet as usize], t);
    let e = heliocentric(&ELEMENTS[5], t);
    let (x, y, z) = (p[0] - e[0], p[1] - e[1], p[2] - e[2]);
    (
        wrap(y.atan2(x).to_degrees() + precession(t)),
        z.atan2(x.hypot(y)).to_degrees(),
    )
}

/// Altitude and azimuth (from the north, toward the east)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub alt: f64,
    pub az: f64,
}

/// The sky at one moment, from one place
#[derive(Clone, Copy, Debug)]
pub struct Moment {
    pub unix: i64,
    t: f64,
    eps: f64,
    /// Local sidereal time
    lst: f64,
    lat: f64,
}

impl Moment {
    pub fn new(unix: i64, lat: f64, lon: f64) -> Moment {
        let t = centuries(unix);
        Moment {
            unix,
            t,
            eps: obliquity(t),
            lst: wrap(sidereal(unix) + lon),
            lat,
        }
    }

    fn horizontal(&self, ra: f64, dec: f64) -> Place {
        let ha = self.lst - ra;
        let lat = self.lat;
        let alt = (sin(dec) * sin(lat) + cos(dec) * cos(lat) * cos(ha))
            .clamp(-1.0, 1.0)
            .asin()
            .to_degrees();
        let az = (-cos(dec) * sin(ha))
            .atan2(sin(dec) * cos(lat) - cos(dec) * sin(lat) * cos(ha))
            .to_degrees();
        Place { alt, az: wrap(az) }
    }

    /// A star or a sight, from its J2000 right ascension and declination
    pub fn fixed(&self, ra: f64, dec: f64) -> Place {
        let (lon, lat) = to_ecliptic(ra, dec, 23.439_291);
        let (ra, dec) = to_equator(lon + precession(self.t), lat, self.eps);
        self.horizontal(ra, dec)
    }

    pub fn sun(&self) -> Place {
        let (ra, dec) = to_equator(sun_longitude(self.t), 0.0, self.eps);
        self.horizontal(ra, dec)
    }

    /// The Moon as seen from the place (its parallax lowers it)
    pub fn moon(&self) -> Place {
        let (lon, lat, parallax) = moon(self.t);
        let (ra, dec) = to_equator(lon, lat, self.eps);
        let place = self.horizontal(ra, dec);
        Place {
            alt: place.alt - parallax * cos(place.alt),
            ..place
        }
    }

    pub fn planet(&self, which: Planet) -> Place {
        let (lon, lat) = planet(which, self.t);
        let (ra, dec) = to_equator(lon, lat, self.eps);
        self.horizontal(ra, dec)
    }

    /// The lit part of the Moon's disc, 0 to 1
    pub fn moon_lit(&self) -> f64 {
        let (lon, lat, _) = moon(self.t);
        let elongation = (cos(lat) * cos(lon - sun_longitude(self.t)))
            .clamp(-1.0, 1.0)
            .acos();
        (1.0 - elongation.cos()) / 2.0
    }

    /// The Sun's ecliptic longitude: where the Earth is on its orbit, for
    /// the shooting stars
    pub fn sun_longitude(&self) -> f64 {
        sun_longitude(self.t)
    }
}

/// The angle between two places of the sky
pub fn apart(a: Place, b: Place) -> f64 {
    (sin(a.alt) * sin(b.alt) + cos(a.alt) * cos(b.alt) * cos(a.az - b.az))
        .clamp(-1.0, 1.0)
        .acos()
        .to_degrees()
}

/// A place of the sky as a unit vector (east, north, up)
pub fn vector(place: Place) -> [f64; 3] {
    [
        cos(place.alt) * sin(place.az),
        cos(place.alt) * cos(place.az),
        sin(place.alt),
    ]
}

/// The place of a unit vector (east, north, up)
pub fn place_of(v: [f64; 3]) -> Place {
    let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if length == 0.0 {
        return Place { alt: 90.0, az: 0.0 };
    }
    Place {
        alt: (v[2] / length).clamp(-1.0, 1.0).asin().to_degrees(),
        az: wrap(v[0].atan2(v[1]).to_degrees()),
    }
}

/// The middle of places of the sky given by right ascension and declination
pub fn middle(points: impl Iterator<Item = (f64, f64)>) -> (f64, f64) {
    let (mut x, mut y, mut z) = (0.0, 0.0, 0.0);
    for (ra, dec) in points {
        x += cos(dec) * cos(ra);
        y += cos(dec) * sin(ra);
        z += sin(dec);
    }
    (
        wrap(y.atan2(x).to_degrees()),
        z.atan2(x.hypot(y)).to_degrees(),
    )
}

/// Stereographic projection centered on a place of the sky: (x, y) with y
/// up, None when the place is too far behind (more than about 107 degrees)
pub fn project(place: Place, centre: Place) -> Option<(f64, f64)> {
    let d = place.az - centre.az;
    let c = sin(centre.alt) * sin(place.alt) + cos(centre.alt) * cos(place.alt) * cos(d);
    if c < -0.3 {
        return None;
    }
    let k = 2.0 / (1.0 + c);
    let x = k * cos(place.alt) * sin(d);
    let y = k * (cos(centre.alt) * sin(place.alt) - sin(centre.alt) * cos(place.alt) * cos(d));
    Some((x, y))
}

/// The same around a point given by right ascension and declination, north
/// up and east on the left as the sky is seen: for one constellation drawn
/// alone
pub fn project_sky(ra: f64, dec: f64, centre_ra: f64, centre_dec: f64) -> (f64, f64, f64) {
    let c = sin(centre_dec) * sin(dec) + cos(centre_dec) * cos(dec) * cos(ra - centre_ra);
    let k = 2.0 / (1.0 + c.max(-0.9));
    let x = -k * cos(dec) * sin(ra - centre_ra);
    let y = k * (cos(centre_dec) * sin(dec) - sin(centre_dec) * cos(dec) * cos(ra - centre_ra));
    (x, y, c)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Values printed by PyEphem 4.2 (pressure 0, so without refraction)
    // for Luxembourg, 49.6117 N 6.1319 E, 2026-12-14 20:00 UTC
    const AT: i64 = 1_797_278_400;
    const LAT: f64 = 49.6117;
    const LON: f64 = 6.1319;

    fn near(place: Place, alt: f64, az: f64, within: f64) {
        let other = Place { alt, az };
        assert!(
            apart(place, other) < within,
            "{place:?} is {} degrees from {other:?}",
            apart(place, other)
        );
    }

    #[test]
    fn the_sky_of_an_evening() {
        let moment = Moment::new(AT, LAT, LON);
        near(moment.sun(), -41.49, 283.09, 0.05);
        near(moment.moon(), 6.67, 240.16, 0.6);
        near(moment.planet(Planet::Saturn), 37.91, 207.47, 0.15);
        near(moment.planet(Planet::Jupiter), -7.99, 58.42, 0.15);
        near(moment.planet(Planet::Mars), -14.5, 51.22, 0.15);
        near(moment.planet(Planet::Venus), -51.42, 349.53, 0.15);
        near(moment.planet(Planet::Mercury), -47.45, 294.14, 0.15);
        // Vega and Polaris
        near(moment.fixed(279.2347, 38.7837), 17.65, 309.87, 0.05);
        near(moment.fixed(37.9546, 89.2641), 50.2, 0.29, 0.05);
        assert!((moment.moon_lit() - 0.2728).abs() < 0.01);
    }

    type Row = (i64, f64, f64, [(f64, f64); 7], f64);

    /// The same elsewhere and at other times: south of the equator, by the
    /// date line, in 1900 and 2049, the Moon near its perigee, Mercury far
    /// from the Sun (PyEphem 4.2, pressure 0). Each row: the time, the
    /// place, then the Sun, the Moon, Saturn, Jupiter, Mars, Venus and
    /// Mercury (altitude, azimuth), the Moon's lit part
    const MOMENTS: [Row; 6] = [
        // Sydney, a winter evening, 2026-06-21 09:00 UTC
        (
            1_782_032_400,
            -33.8688,
            151.2093,
            [
                (-25.38, 282.23),
                (48.81, 324.11),
                (-59.31, 175.56),
                (-0.27, 295.31),
                (-54.0, 254.19),
                (9.07, 301.45),
                (-4.15, 292.95),
            ],
            0.4452,
        ),
        // Suva, by the date line, 2026-03-20 08:30 UTC
        (
            1_773_995_400,
            -18.1416,
            178.4419,
            [
                (-32.13, 257.99),
                (-22.41, 273.38),
                (-27.54, 259.78),
                (45.6, 337.0),
                (-41.52, 242.06),
                (-18.54, 270.31),
                (-46.36, 237.38),
            ],
            0.0228,
        ),
        // Reykjavik, 1900-01-01 18:00 UTC
        (
            -2_208_924_000,
            64.1466,
            -21.9426,
            [
                (-11.28, 239.85),
                (-9.34, 238.8),
                (-16.43, 252.32),
                (-26.13, 278.88),
                (-10.37, 236.25),
                (0.57, 216.07),
                (-19.67, 259.83),
            ],
            0.0007,
        ),
        // Luxembourg, 2049-12-31 20:00 UTC
        (
            2_524_593_600,
            49.6117,
            6.1319,
            [
                (-39.98, 281.44),
                (40.87, 225.97),
                (-26.71, 268.67),
                (23.42, 85.86),
                (-56.7, 2.52),
                (-40.03, 280.45),
                (-44.89, 294.52),
            ],
            0.552,
        ),
        // Quito, the Moon near its perigee, 2027-01-21 22:00 UTC
        (
            1_800_568_800,
            -0.1807,
            -78.4678,
            [
                (20.05, 248.94),
                (-12.85, 65.65),
                (86.59, 300.97),
                (-42.98, 70.48),
                (-58.18, 67.76),
                (-25.97, 247.87),
                (33.1, 248.36),
            ],
            0.9942,
        ),
        // Cape Town, Mercury 27.6 degrees from the Sun, 2027-03-17 07:00 UTC
        (
            1_805_266_800,
            -33.9249,
            18.4241,
            [
                (26.41, 72.48),
                (-78.62, 137.93),
                (8.88, 79.24),
                (-63.04, 235.18),
                (-60.15, 244.04),
                (61.75, 54.53),
                (53.12, 63.03),
            ],
            0.6816,
        ),
    ];

    #[test]
    fn the_sky_elsewhere_and_at_other_times() {
        let planets = [
            Planet::Saturn,
            Planet::Jupiter,
            Planet::Mars,
            Planet::Venus,
            Planet::Mercury,
        ];
        for (at, lat, lon, places, lit) in MOMENTS {
            let moment = Moment::new(at, lat, lon);
            near(moment.sun(), places[0].0, places[0].1, 0.05);
            near(moment.moon(), places[1].0, places[1].1, 0.6);
            for (planet, (alt, az)) in planets.into_iter().zip(&places[2..]) {
                near(moment.planet(planet), *alt, *az, 0.15);
            }
            assert!(
                (moment.moon_lit() - lit).abs() < 0.01,
                "{at}: the Moon's lit part"
            );
        }
    }

    #[test]
    fn projection() {
        let centre = Place {
            alt: 26.0,
            az: 90.0,
        };
        assert_eq!(project(centre, centre), Some((0.0, 0.0)));
        // East is on the right of north, the zenith above the horizon
        let (x, _) = project(
            Place {
                alt: 26.0,
                az: 120.0,
            },
            centre,
        )
        .unwrap();
        assert!(x > 0.0);
        let (_, y) = project(
            Place {
                alt: 60.0,
                az: 90.0,
            },
            centre,
        )
        .unwrap();
        assert!(y > 0.0);
        assert_eq!(
            project(
                Place {
                    alt: -26.0,
                    az: 270.0
                },
                centre
            ),
            None
        );
        // The middle of two points of the equator
        let (ra, dec) = middle([(350.0, 0.0), (10.0, 0.0)].into_iter());
        assert!((ra - 0.0).abs() < 1e-9 || (ra - 360.0).abs() < 1e-9);
        assert!(dec.abs() < 1e-9);
    }
}
