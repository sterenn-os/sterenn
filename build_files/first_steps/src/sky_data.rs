// Tonight's sky: the stars, our figures of the constellations and the
// towns, read from the files of ../sky (made by sky/make.py from Wikidata,
// CC0; the figures are our own), and the town of the computer's time zone.

use std::sync::OnceLock;

pub struct Star {
    /// Its Bright Star number
    pub hr: u32,
    /// J2000, in degrees
    pub ra: f64,
    pub dec: f64,
    pub mag: f64,
    /// O B A F G K M, or b'-' when unknown
    pub class: u8,
}

pub struct Figure {
    /// "UMi", as the notebook and figures.txt name it
    pub name: &'static str,
    /// Chains of stars, as indexes in Sky::stars
    pub chains: Vec<Vec<usize>>,
    /// The middle of its stars (right ascension, declination)
    pub middle: (f64, f64),
}

pub struct Sky {
    pub stars: Vec<Star>,
    pub figures: Vec<Figure>,
}

const STARS: &str = include_str!("../sky/stars.txt");
const FIGURES: &str = include_str!("../sky/figures.txt");
const TOWNS: &str = include_str!("../sky/towns.txt");

fn lines(text: &'static str) -> impl Iterator<Item = &'static str> {
    text.lines()
        .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
}

/// The stars and figures, read once
pub fn sky() -> &'static Sky {
    static SKY: OnceLock<Sky> = OnceLock::new();
    SKY.get_or_init(|| {
        let mut stars = Vec::new();
        let mut names = Vec::new();
        for line in lines(STARS) {
            let fields: Vec<&str> = line.split('\t').collect();
            let number = |at: usize| fields.get(at).and_then(|field| field.parse::<f64>().ok());
            let (Some(hr), Some(ra), Some(dec), Some(mag)) = (
                fields[0].parse::<u32>().ok(),
                number(1),
                number(2),
                number(3),
            ) else {
                continue;
            };
            let class = fields.get(4).and_then(|class| class.bytes().next());
            stars.push(Star {
                hr,
                ra,
                dec,
                mag,
                class: class.unwrap_or(b'-'),
            });
            names.push(fields.get(5).copied().unwrap_or_default());
        }
        let mut figures = Vec::new();
        for line in lines(FIGURES) {
            let Some((name, rest)) = line.split_once(' ') else {
                continue;
            };
            let chains: Vec<Vec<usize>> = rest
                .split('|')
                .map(|chain| {
                    chain
                        .split_whitespace()
                        .filter_map(|token| resolve(&stars, &names, name, token))
                        .collect()
                })
                .collect();
            let middle = crate::sky_astro::middle(
                chains
                    .iter()
                    .flatten()
                    .map(|&star| (stars[star].ra, stars[star].dec)),
            );
            figures.push(Figure {
                name,
                chains,
                middle,
            });
        }
        Sky { stars, figures }
    })
}

/// A star of a figure: "alf" (of the figure's constellation), "bet_Tau"
/// (of another), "HR6134" (by number)
fn resolve(stars: &[Star], names: &[&str], figure: &str, token: &str) -> Option<usize> {
    if let Some(number) = token.strip_prefix("HR") {
        let hr = number.parse::<u32>().ok()?;
        return stars.iter().position(|star| star.hr == hr);
    }
    let name = match token.split_once('_') {
        Some((letter, constellation)) => format!("{letter} {constellation}"),
        None => format!("{token} {figure}"),
    };
    names.iter().position(|other| *other == name)
}

impl Sky {
    pub fn star(&self, hr: u32) -> Option<&Star> {
        self.stars.iter().find(|star| star.hr == hr)
    }

    pub fn figure(&self, name: &str) -> Option<&Figure> {
        self.figures.iter().find(|figure| figure.name == name)
    }
}

/// The languages of the towns' names, in the order of towns.txt (pt: the
/// names of Brazilian Portuguese)
const NAME_LANGUAGES: [&str; 8] = ["en", "fr", "de", "es", "it", "pt", "nl", "pl"];

/// A town of the list
pub struct Town {
    pub lat: f64,
    pub lon: f64,
    pub country: &'static str,
    /// In each of NAME_LANGUAGES (empty: as in English)
    names: [&'static str; NAME_LANGUAGES.len()],
}

pub struct Towns {
    /// Most people first
    pub towns: Vec<Town>,
    countries: Vec<(&'static str, [&'static str; NAME_LANGUAGES.len()])>,
}

fn names(fields: &[&'static str]) -> [&'static str; NAME_LANGUAGES.len()] {
    let mut names = [""; NAME_LANGUAGES.len()];
    for (at, name) in names.iter_mut().enumerate() {
        *name = fields.get(at).copied().unwrap_or_default();
    }
    names
}

pub fn towns() -> &'static Towns {
    static TOWN_LIST: OnceLock<Towns> = OnceLock::new();
    TOWN_LIST.get_or_init(|| {
        let mut towns = Vec::new();
        let mut countries = Vec::new();
        for line in lines(TOWNS) {
            let fields: Vec<&str> = line.split('\t').collect();
            match (fields[0].parse::<f64>(), fields.get(1)) {
                (Ok(lat), Some(lon)) if fields.len() >= 4 => {
                    let Ok(lon) = lon.parse::<f64>() else {
                        continue;
                    };
                    towns.push(Town {
                        lat,
                        lon,
                        country: fields[2],
                        names: names(&fields[3..]),
                    });
                }
                _ => countries.push((fields[0], names(&fields[1..]))),
            }
        }
        Towns { towns, countries }
    })
}

/// Where the session's language is among the names (English when the
/// towns have no names in it)
fn language() -> usize {
    let code = crate::i18n::language().unwrap_or("en");
    let lang = code.split('_').next().unwrap_or(code);
    NAME_LANGUAGES
        .iter()
        .position(|name| *name == lang)
        .unwrap_or_default()
}

fn named(names: &[&'static str; NAME_LANGUAGES.len()]) -> &'static str {
    match names[language()] {
        "" => names[0],
        name => name,
    }
}

impl Town {
    /// Its name in the session's language
    pub fn name(&self) -> &'static str {
        named(&self.names)
    }

    pub fn english(&self) -> &'static str {
        self.names[0]
    }

    fn matches(&self, words: &str) -> bool {
        self.names
            .iter()
            .any(|name| !name.is_empty() && plain(name).starts_with(words))
    }
}

impl Towns {
    pub fn country(&self, code: &str) -> &'static str {
        self.countries
            .iter()
            .find(|(other, _)| *other == code)
            .map_or("", |(_, names)| named(names))
    }

    /// At most five towns whose name starts with these words, in any
    /// language, accents or not
    pub fn search(&self, words: &str) -> Vec<&Town> {
        let words = plain(words.trim());
        if words.chars().count() < 2 {
            return Vec::new();
        }
        self.towns
            .iter()
            .filter(|town| town.matches(&words))
            .take(5)
            .collect()
    }

    /// The town at this place, as kept in the settings
    pub fn at(&self, lat: f64, lon: f64) -> Option<&Town> {
        self.towns
            .iter()
            .find(|town| (town.lat - lat).abs() < 0.01 && (town.lon - lon).abs() < 0.01)
    }

    /// The town nearest to a place, one of these countries first
    fn nearest(&self, lat: f64, lon: f64, countries: &[&str]) -> Option<&Town> {
        // (degrees of longitude shrink away from the equator)
        let distance = |town: &Town| {
            (town.lat - lat).powi(2) + ((town.lon - lon) * lat.to_radians().cos()).powi(2)
        };
        let closest = |wanted: &dyn Fn(&Town) -> bool| {
            self.towns
                .iter()
                .filter(|town| wanted(town))
                .min_by(|a, b| distance(a).total_cmp(&distance(b)))
        };
        closest(&|town| countries.contains(&town.country)).or_else(|| closest(&|_| true))
    }

    /// The town of the computer's time zone: the nearest to the place
    /// tzdata gives it, in its country; London when there is none (UTC)
    pub fn of_time_zone(&self) -> &Town {
        let place = time_zone().and_then(|zone| zone_place(&zone));
        let found = match &place {
            Some((lat, lon, countries)) => {
                let countries: Vec<&str> = countries.split(',').collect();
                self.nearest(*lat, *lon, &countries)
            }
            None => None,
        };
        found
            .or_else(|| self.nearest(51.51, -0.13, &["GB"]))
            .unwrap_or(&self.towns[0])
    }
}

/// Lower case, without accents: "Évora" and "evora" match
pub fn plain(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' => 'a',
            'ç' | 'ć' | 'č' => 'c',
            'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ě' => 'e',
            'ì' | 'í' | 'î' | 'ï' | 'ī' => 'i',
            'ñ' | 'ń' | 'ň' => 'n',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' => 'o',
            'ù' | 'ú' | 'û' | 'ü' | 'ū' | 'ů' => 'u',
            'ý' | 'ÿ' => 'y',
            'ś' | 'š' | 'ş' => 's',
            'ź' | 'ż' | 'ž' => 'z',
            'ł' => 'l',
            'ř' => 'r',
            'ğ' => 'g',
            other => other,
        })
        .collect()
}

/// The computer's time zone ("Europe/Luxembourg")
fn time_zone() -> Option<String> {
    if let Ok(zone) = std::env::var("TZ") {
        let zone = zone.trim_start_matches(':');
        if zone.contains('/') {
            return Some(zone.to_owned());
        }
    }
    let target = std::fs::read_link("/etc/localtime").ok()?;
    let target = target.to_string_lossy();
    let (_, zone) = target.split_once("zoneinfo/")?;
    Some(zone.to_owned())
}

/// Where tzdata places a time zone, and its countries
fn zone_place(zone: &str) -> Option<(f64, f64, String)> {
    for table in ["zone.tab", "zone1970.tab"] {
        let Ok(text) = std::fs::read_to_string(format!("/usr/share/zoneinfo/{table}")) else {
            continue;
        };
        if let Some(found) = text.lines().find_map(|line| zone_line(line, zone)) {
            return Some(found);
        }
    }
    None
}

/// A line of zone.tab ("LU", "+4936+00609", "Europe/Luxembourg", by
/// tabs): its place and countries
fn zone_line(line: &str, zone: &str) -> Option<(f64, f64, String)> {
    let mut fields = line.split('\t');
    let (countries, place, name) = (fields.next()?, fields.next()?, fields.next()?);
    if name != zone {
        return None;
    }
    // ±DDMM±DDDMM or ±DDMMSS±DDDMMSS
    let split = place[1..].find(['+', '-'])? + 1;
    let angle = |text: &str, degrees: usize| -> Option<f64> {
        let sign = if text.starts_with('-') { -1.0 } else { 1.0 };
        let digits = &text[1..];
        let whole: f64 = digits.get(..degrees)?.parse().ok()?;
        let minutes: f64 = digits.get(degrees..degrees + 2)?.parse().ok()?;
        let seconds: f64 = digits
            .get(degrees + 2..)
            .filter(|s| !s.is_empty())
            .map_or(Some(0.0), |s| s.parse().ok())?;
        Some(sign * (whole + minutes / 60.0 + seconds / 3600.0))
    };
    Some((
        angle(&place[..split], 2)?,
        angle(&place[split..], 3)?,
        countries.to_owned(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_figure_star_is_found() {
        let figures = FIGURES;
        for line in lines(figures) {
            let (name, rest) = line.split_once(' ').unwrap();
            let wanted = rest
                .split_whitespace()
                .filter(|token| *token != "|")
                .count();
            let figure = sky().figure(name).unwrap();
            let found: usize = figure.chains.iter().map(Vec::len).sum();
            assert_eq!(found, wanted, "a star of {name} is not in stars.txt");
        }
        assert_eq!(sky().figures.len(), 41);
        assert!(sky().stars.len() > 1500);
        let polaris = sky().star(424).unwrap();
        assert!((polaris.dec - 89.26).abs() < 0.01);
    }

    #[test]
    fn towns_and_zones() {
        let towns = towns();
        assert!(towns.towns.len() > 2000);
        assert_eq!(towns.country("LU"), "Luxembourg");
        let found = towns.search("valenc");
        assert!(found.iter().any(|town| town.country == "ES"));
        let seville = towns.search("séville");
        assert_eq!(seville.len(), towns.search("SEVILLE").len());
        assert!(seville.iter().any(|town| town.country == "ES"));
        let (lat, lon, countries) =
            zone_line("LU\t+4936+00609\tEurope/Luxembourg", "Europe/Luxembourg").unwrap();
        assert!((lat - 49.6).abs() < 0.01 && (lon - 6.15).abs() < 0.01);
        assert_eq!(countries, "LU");
        let (lat, lon, _) =
            zone_line("AQ\t-720041+0023206\tAntarctica/Troll", "Antarctica/Troll").unwrap();
        assert!((lat + 72.01).abs() < 0.01 && (lon - 2.535).abs() < 0.01);
        let town = towns.nearest(49.6, 6.15, &["LU"]).unwrap();
        assert_eq!(town.english(), "Luxembourg");
    }
}
